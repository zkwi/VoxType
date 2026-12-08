use serde::{Deserialize, Serialize};
use std::sync::{
    mpsc::{Receiver, RecvTimeoutError},
    Arc, Mutex,
};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::sync::watch;

use crate::app_log;
use crate::asr_activity::AsrActivityReporter;
use crate::asr_provider;
use crate::asr_ws;
use crate::audio::{self, AudioCapture, AudioQualityAccumulator};
use crate::config;
use crate::overlay;
use crate::screen_context;
use crate::system_audio::{self, VolumeState};
use crate::tray;

// 尾字偶发截断时优先收更完整的真实尾音，不用中间 ASR 文本或尾部静音兜底。
// 维护依据见 docs/asr-quality-latency-guardrails.md。
const STOP_TAIL_MIN_CAPTURE_MS: u64 = 250;
// 停录刚进入收尾阶段（Stopping / WaitingFinalResult）的前 700ms 防误触保护窗口，
// 避免误双击或以为未停录补按快捷键直接销毁刚录完的语音。
const STOP_FINALIZING_GUARD_WINDOW: Duration = Duration::from_millis(700);
// 最长录音时长看门狗检查会话是否已结束的间隔；只决定线程多快退出，不影响时长上限本身。
const MAX_DURATION_WATCHDOG_POLL: Duration = Duration::from_millis(500);
const AUDIO_ERROR_OVERLAY_DURATION: Duration = Duration::from_millis(1_800);

#[derive(Clone, Serialize)]
pub struct SessionState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation: Option<u64>,
    pub recording: bool,
    pub phase: SessionPhase,
    pub message: String,
    pub error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery_text: Option<String>,
}

impl std::fmt::Debug for SessionState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionState")
            .field("generation", &self.generation)
            .field("recording", &self.recording)
            .field("phase", &self.phase)
            .field("message", &self.message)
            .field("error_code", &self.error_code)
            .field(
                "recovery_text",
                &self.recovery_text.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartingOverlayAction {
    Skip,
    ShowStarting,
    ShowPreserveCurrentPayload,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SessionPhase {
    #[default]
    Idle,
    Starting,
    Recording,
    Stopping,
    WaitingFinalResult,
    PostEditing,
    Pasting,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToggleAction {
    Ignore,
    Stop,
    InterruptAndStart,
    SkipPostEditing,
    Start,
}

fn toggle_action_for_phase(phase: SessionPhase) -> ToggleAction {
    match phase {
        SessionPhase::Starting | SessionPhase::Stopping => ToggleAction::Ignore,
        SessionPhase::Recording => ToggleAction::Stop,
        SessionPhase::WaitingFinalResult => ToggleAction::InterruptAndStart,
        SessionPhase::PostEditing => ToggleAction::SkipPostEditing,
        SessionPhase::Pasting => ToggleAction::Ignore,
        SessionPhase::Idle | SessionPhase::Succeeded | SessionPhase::Failed => ToggleAction::Start,
    }
}

fn is_within_stop_finalizing_guard(started_at: Option<Instant>, now: Instant) -> bool {
    started_at.is_some_and(|at| now.saturating_duration_since(at) < STOP_FINALIZING_GUARD_WINDOW)
}

fn release_recording_resources(
    audio_capture: Option<AudioCapture>,
    volume_state: Option<VolumeState>,
) {
    // 必须在释放 SessionController.inner 锁之后再停流/join WASAPI 线程和调用 COM 恢复音量，
    // 避免麦克风断连或音频驱动卡顿时连带阻塞状态机与主线程。
    drop(audio_capture);
    system_audio::safe_restore(volume_state);
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioLevel {
    pub level: f32,
}

#[derive(Default)]
struct InnerSession {
    recording: bool,
    phase: SessionPhase,
    message: String,
    error_code: Option<String>,
    /// 仅在进程内存中保留剪贴板/粘贴失败后的待恢复文本；绝不写入日志、统计、诊断或磁盘。
    recovery_text: Option<String>,
    generation: u64,
    stop_grace_ms: u64,
    stop_finalizing_started_at: Option<Instant>,
    skip_post_editing: Option<watch::Sender<bool>>,
    audio_capture: Option<AudioCapture>,
    volume_state: Option<VolumeState>,
}

#[derive(Clone, Default)]
pub struct SessionController {
    inner: Arc<Mutex<InnerSession>>,
}

impl SessionController {
    pub fn current_state(&self) -> SessionState {
        let Ok(inner) = self.inner.lock() else {
            app_log::warn("读取会话状态失败：session mutex poisoned");
            return SessionState {
                generation: None,
                recording: false,
                phase: SessionPhase::Failed,
                message: "Session state is unavailable.".to_string(),
                error_code: Some("SESSION_STATE_UNAVAILABLE".to_string()),
                recovery_text: None,
            };
        };
        state_from_inner(&inner)
    }

    pub fn recovery_text(&self) -> Option<String> {
        self.inner
            .lock()
            .ok()
            .and_then(|inner| inner.recovery_text.clone())
    }

    pub fn clear_recovery_text(&self, app: Option<&AppHandle>) -> bool {
        let (cleared, state) = {
            let Ok(mut inner) = self.inner.lock() else {
                app_log::warn("清空临时恢复文本失败：session mutex poisoned");
                return false;
            };
            let cleared = inner.recovery_text.take().is_some();
            let state = cleared.then(|| state_from_inner(&inner));
            (cleared, state)
        };
        if let Some(state) = state.as_ref() {
            emit_state(app, state);
        }
        cleared
    }

    pub(crate) fn starting_overlay_action(&self, generation: u64) -> StartingOverlayAction {
        let Ok(inner) = self.inner.lock() else {
            return StartingOverlayAction::Skip;
        };
        if inner.generation != generation {
            return StartingOverlayAction::Skip;
        }
        match inner.phase {
            SessionPhase::Starting => StartingOverlayAction::ShowStarting,
            SessionPhase::Recording
            | SessionPhase::Stopping
            | SessionPhase::WaitingFinalResult
            | SessionPhase::PostEditing
            | SessionPhase::Pasting => StartingOverlayAction::ShowPreserveCurrentPayload,
            SessionPhase::Idle | SessionPhase::Succeeded | SessionPhase::Failed => {
                StartingOverlayAction::Skip
            }
        }
    }

    /// 启动一轮录音会话，并把后续 ASR worker 绑定到当前 generation。
    ///
    /// 已进入等待最终结果、润色或粘贴阶段时不会重新启动录音，调用方会拿到当前状态。
    /// 这是全局热键、备用触发键和主窗口共用的保护边界。
    pub fn start(&self, app: Option<AppHandle>) -> Result<SessionState, String> {
        let current = self.current_state();
        if is_processing_phase(current.phase) {
            emit_state(app.as_ref(), &current);
            return Ok(current);
        }
        let loaded = config::load_config()?;
        let max_seconds = loaded.data.audio.max_record_seconds;
        if let Some(config_error) =
            asr_provider::start_configuration_error(&loaded.data, loaded.exists)
        {
            let message = config_error.message;
            let error_code = config_error.code;
            app_log::warn(format!(
                "录音启动被拦截: config_exists={}, auth_ready=false",
                loaded.exists
            ));
            let state =
                self.set_state_values(false, SessionPhase::Failed, &message, Some(error_code));
            if let Some(app) = app.as_ref() {
                emit_state(Some(app), &state);
                // 所有 ASR 接入方式共用此入口，前端按错误码定位到 API 配置。
                crate::main_window::show_existing(app, "ASR 配置错误");
                if error_code == "CONFIG_MISSING" {
                    crate::setup_guide::open_if_config_missing(app);
                }
            }
            return Err(message);
        }
        let (generation, prev_audio, prev_volume) = {
            let mut inner = self
                .inner
                .lock()
                .map_err(|_| "session mutex poisoned".to_string())?;
            if inner.recording || is_processing_phase(inner.phase) {
                let state = state_from_inner(&inner);
                drop(inner);
                emit_state(app.as_ref(), &state);
                return Ok(state);
            }
            inner.recording = true;
            inner.phase = SessionPhase::Starting;
            inner.message = "Recording is starting.".to_string();
            inner.error_code = None;
            inner.recovery_text = None;
            inner.generation = inner.generation.wrapping_add(1);
            inner.stop_grace_ms = loaded.data.audio.stop_grace_ms;
            inner.stop_finalizing_started_at = None;
            inner.skip_post_editing = None;
            let prev_audio = inner.audio_capture.take();
            let prev_volume = inner.volume_state.take();
            (inner.generation, prev_audio, prev_volume)
        };
        release_recording_resources(prev_audio, prev_volume);

        let (audio_tx, audio_rx) = std::sync::mpsc::channel();
        let (level_tx, level_rx) = if app.is_some() {
            let (tx, rx) = std::sync::mpsc::channel();
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        let no_feedback_auto_stop_seconds = loaded.data.asr.no_feedback_auto_stop_seconds;
        let (asr_activity_reporter, asr_activity_rx) = if no_feedback_auto_stop_seconds > 0 {
            let (tx, rx) = std::sync::mpsc::channel();
            (AsrActivityReporter::new(tx), Some(rx))
        } else {
            (AsrActivityReporter::disabled(), None)
        };
        let (audio_error_tx, audio_error_rx) = std::sync::mpsc::channel();
        app_log::info(format!(
            "录音启动请求: max_seconds={}, stop_grace_ms={}, asr_no_feedback_auto_stop_seconds={}, mute_system_volume={}",
            max_seconds,
            loaded.data.audio.stop_grace_ms,
            no_feedback_auto_stop_seconds,
            loaded.data.audio.mute_system_volume_while_recording
        ));
        // 先发起屏幕截图采集再弹出悬浮窗，减少自身悬浮提示进入截图与 OCR 的概率，
        // 同时先于麦克风启动和系统静音抢出 OCR 窗口；仅在 LLM 配置完整且未被判定为纯文本模型时编码截图。
        let capture_image_for_llm = should_capture_screen_image_for_llm(&loaded.data);
        let screen_context_rx =
            screen_context::spawn_capture(&loaded.data.screen_context, capture_image_for_llm);
        if let Some(app) = app.as_ref() {
            // 合并悬浮窗显示为单次主线程异步派发，避免在开麦前同步阻塞多次 Win32 跨线程往返；
            // 阶段守卫保证若开麦先完成不会把 `recording` 状态回退覆盖为 `starting`。
            overlay::show_starting_for_generation(app, self, generation, &loaded.data.ui);
            let starting = SessionState {
                generation: Some(generation),
                recording: true,
                phase: SessionPhase::Starting,
                message: "Recording is starting.".to_string(),
                error_code: None,
                recovery_text: None,
            };
            emit_state(Some(app), &starting);
        }
        let audio_capture = match audio::start_capture(
            &loaded.data.audio,
            Some(audio_tx),
            level_tx,
            Some(audio_error_tx),
        ) {
            Ok(capture) => capture,
            Err(err) => {
                let error_code =
                    if err.contains("未找到") || err.contains("找不到") || err.contains("没有可用")
                    {
                        "MIC_DEVICE_NOT_FOUND"
                    } else {
                        "MIC_START_FAILED"
                    };
                let state = self.force_stop_generation(
                    generation,
                    SessionPhase::Failed,
                    "Recording failed to start.",
                    Some(error_code),
                );
                if let (Some(app), Some(state)) = (app, state) {
                    let ui = loaded.data.ui.clone();
                    overlay::run_for_generation(&app, self, generation, move |app| {
                        overlay::show_status(
                            app,
                            &ui,
                            error_code,
                            "无法启动麦克风，请检查输入设备和麦克风权限。",
                        );
                    });
                    emit_state(Some(&app), &state);
                    let controller = self.clone();
                    thread::spawn(move || {
                        hide_audio_error_overlay(&controller, &app, generation);
                    });
                }
                app_log::warn(format!("启动麦克风失败: {}", err));
                return Err(err);
            }
        };
        let started_at = Instant::now();
        let volume_state = if loaded.data.audio.mute_system_volume_while_recording {
            system_audio::safe_mute_and_save()
        } else {
            None
        };
        let audio_info = audio_capture.info();
        app_log::info(format!(
            "麦克风采集已启动: device=\"{}\", rate={}Hz, channels={}",
            audio_info.device_name, audio_info.sample_rate, audio_info.channels
        ));
        if let (Some(app), Some(fallback)) = (app.as_ref(), audio_info.device_fallback.clone()) {
            let _ = app.emit_to("main", "audio-device-fallback", fallback);
        }
        if let (Some(app_for_level), Some(level_rx)) = (app.clone(), level_rx) {
            spawn_audio_level_emitter(app_for_level, level_rx);
        }
        if let Some(asr_activity_rx) = asr_activity_rx {
            spawn_asr_no_feedback_auto_stop_listener(
                self.clone(),
                app.clone(),
                generation,
                asr_activity_rx,
                no_feedback_auto_stop_seconds,
                loaded.data.audio.stop_grace_ms,
            );
        }
        spawn_audio_error_listener(self.clone(), app.clone(), generation, audio_error_rx);
        let mut runtime_config = loaded.data.clone();
        runtime_config.audio.sample_rate = audio_info.sample_rate;
        runtime_config.audio.channels = audio_info.channels;
        let mut audio_capture = Some(audio_capture);
        let mut volume_state = volume_state;
        let started_state = {
            let mut inner = match self.inner.lock() {
                Ok(inner) => inner,
                Err(_) => {
                    release_recording_resources(audio_capture, volume_state);
                    return Err("session mutex poisoned".to_string());
                }
            };
            if !inner.recording || inner.generation != generation {
                Err(state_from_inner(&inner))
            } else {
                inner.audio_capture = audio_capture.take();
                inner.volume_state = volume_state.take();
                inner.phase = SessionPhase::Recording;
                inner.message = "Recording started.".to_string();
                inner.error_code = None;
                Ok(SessionState {
                    generation: Some(generation),
                    recording: true,
                    phase: SessionPhase::Recording,
                    message: "Recording started.".to_string(),
                    error_code: None,
                    recovery_text: None,
                })
            }
        };
        let state = match started_state {
            Ok(state) => state,
            Err(current) => {
                release_recording_resources(audio_capture, volume_state);
                return Ok(current);
            }
        };
        app_log::info("录音会话已开始");
        if let Some(app) = app.as_ref() {
            overlay::update_status(app, "recording", overlay::RECORDING_TEXT);
        }
        emit_state(app.as_ref(), &state);
        if let Some(app) = app.clone() {
            asr_ws::spawn_asr_worker(asr_ws::AsrWorkerInput {
                config: runtime_config,
                audio_rx,
                started_at,
                app,
                session: self.clone(),
                generation,
                screen_context_rx,
                activity: asr_activity_reporter,
            });
        }

        let controller = self.clone();
        thread::spawn(move || {
            if !wait_for_max_record_duration(
                &controller,
                generation,
                Duration::from_secs(max_seconds.max(1)),
                MAX_DURATION_WATCHDOG_POLL,
            ) {
                return;
            }
            let stopped = controller.force_stop_generation(
                generation,
                SessionPhase::WaitingFinalResult,
                "Recording reached the configured maximum duration.",
                None,
            );
            if let (Some(app), Some(state)) = (app, stopped) {
                emit_state(Some(&app), &state);
            }
        });

        Ok(state)
    }

    /// 停止当前录音会话。
    ///
    /// 若配置了尾音保留，会先进入 `Stopping`，短暂等待后再切到等待最终结果；
    /// generation 必须保持不变，避免旧 ASR worker 覆盖新会话状态。
    pub fn stop(&self, app: Option<AppHandle>) -> Result<SessionState, String> {
        let (generation, grace_ms) = {
            let inner = self
                .inner
                .lock()
                .map_err(|_| "session mutex poisoned".to_string())?;
            if !inner.recording {
                return Ok(SessionState {
                    generation: Some(inner.generation),
                    recording: false,
                    phase: inner.phase,
                    message: "Recording is already idle.".to_string(),
                    error_code: inner.error_code.clone(),
                    recovery_text: inner.recovery_text.clone(),
                });
            }
            if inner.phase != SessionPhase::Recording {
                return Ok(state_from_inner(&inner));
            }
            (inner.generation, inner.stop_grace_ms)
        };
        let Some(state) = self.stop_generation_with_grace(
            app,
            generation,
            grace_ms,
            "Recording stopped.",
            "Recording stopped after grace period.",
            "收到停止录音请求",
        ) else {
            return Ok(self.current_state());
        };

        Ok(state)
    }

    pub fn toggle(&self, app: Option<AppHandle>) -> Result<SessionState, String> {
        let (current, generation, within_stop_guard) = self
            .inner
            .lock()
            .map(|inner| {
                (
                    state_from_inner(&inner),
                    inner.generation,
                    is_within_stop_finalizing_guard(
                        inner.stop_finalizing_started_at,
                        Instant::now(),
                    ),
                )
            })
            .map_err(|_| "session mutex poisoned".to_string())?;
        match toggle_action_for_phase(current.phase) {
            ToggleAction::Ignore => {
                emit_state(app.as_ref(), &current);
                Ok(current)
            }
            ToggleAction::Stop => self.stop(app),
            ToggleAction::SkipPostEditing => {
                if self.request_skip_post_editing(generation) {
                    app_log::info("用户跳过大模型润色，使用最终识别原文");
                }
                Ok(self.current_state())
            }
            ToggleAction::InterruptAndStart => {
                if within_stop_guard {
                    app_log::info("停录收尾防误触窗口内忽略快捷键，继续等待最终识别结果");
                    emit_state(app.as_ref(), &current);
                    return Ok(current);
                }
                if !self.prepare_waiting_final_restart() {
                    let current = self.current_state();
                    emit_state(app.as_ref(), &current);
                    return Ok(current);
                }
                app_log::info("用户通过输入快捷键中断等待最终识别结果，开始新一轮录音");
                self.start(app)
            }
            ToggleAction::Start => self.start(app),
        }
    }

    fn request_skip_post_editing(&self, generation: u64) -> bool {
        let Ok(inner) = self.inner.lock() else {
            return false;
        };
        inner.generation == generation
            && inner.phase == SessionPhase::PostEditing
            && inner
                .skip_post_editing
                .as_ref()
                .is_some_and(|skip| !skip.send_replace(true))
    }

    pub(crate) fn begin_post_editing(
        &self,
        generation: u64,
        app: Option<&AppHandle>,
    ) -> Option<watch::Receiver<bool>> {
        let mut inner = self.inner.lock().ok()?;
        if inner.generation != generation {
            return None;
        }
        let (sender, receiver) = watch::channel(false);
        inner.skip_post_editing = Some(sender);
        inner.stop_finalizing_started_at = None;
        inner.recording = false;
        inner.phase = SessionPhase::PostEditing;
        inner.message = "Post-editing transcript.".to_string();
        inner.error_code = None;
        let state = state_from_inner(&inner);
        drop(inner);
        emit_state(app, &state);
        Some(receiver)
    }

    pub(crate) fn begin_pasting(&self, generation: u64, app: Option<&AppHandle>) -> Option<bool> {
        let mut inner = self.inner.lock().ok()?;
        if inner.generation != generation || inner.phase == SessionPhase::Pasting {
            return None;
        }
        // 与热键共用一把锁。即使 HTTP 结果先返回，也尊重切换到粘贴之前的跳过请求。
        let skipped = inner
            .skip_post_editing
            .take()
            .is_some_and(|skip| *skip.borrow());
        inner.stop_finalizing_started_at = None;
        inner.recording = false;
        inner.phase = SessionPhase::Pasting;
        inner.message = "Pasting transcript.".to_string();
        inner.error_code = None;
        let state = state_from_inner(&inner);
        drop(inner);
        emit_state(app, &state);
        Some(skipped)
    }

    pub(crate) fn with_current_generation(&self, generation: u64, action: impl FnOnce()) -> bool {
        if let Ok(inner) = self.inner.lock() {
            if inner.generation == generation {
                action();
                return true;
            }
        }
        false
    }

    fn prepare_waiting_final_restart(&self) -> bool {
        let Ok(mut inner) = self.inner.lock() else {
            app_log::warn("中断等待最终识别结果失败：session mutex poisoned");
            return false;
        };
        if inner.phase != SessionPhase::WaitingFinalResult {
            return false;
        }
        if is_within_stop_finalizing_guard(inner.stop_finalizing_started_at, Instant::now()) {
            return false;
        }
        inner.recording = false;
        inner.phase = SessionPhase::Idle;
        inner.message = "Recognition interrupted by a new recording request.".to_string();
        inner.error_code = None;
        inner.recovery_text = None;
        inner.generation = inner.generation.wrapping_add(1);
        inner.stop_finalizing_started_at = None;
        inner.skip_post_editing = None;
        true
    }

    fn force_stop(
        &self,
        phase: SessionPhase,
        message: &str,
        error_code: Option<&str>,
    ) -> SessionState {
        let (state, audio_capture, volume_state) = {
            let Ok(mut inner) = self.inner.lock() else {
                app_log::warn("停止会话失败：session mutex poisoned");
                return SessionState {
                    generation: None,
                    recording: false,
                    phase: SessionPhase::Failed,
                    message: message.to_string(),
                    error_code: Some("SESSION_STOP_FAILED".to_string()),
                    recovery_text: None,
                };
            };
            inner.recording = false;
            inner.phase = phase;
            inner.message = message.to_string();
            inner.error_code = error_code.map(str::to_string);
            inner.recovery_text = None;
            inner.stop_finalizing_started_at = None;
            inner.skip_post_editing = None;
            let volume_state = inner.volume_state.take();
            let audio_capture = inner.audio_capture.take();
            let state = SessionState {
                generation: Some(inner.generation),
                recording: false,
                phase,
                message: message.to_string(),
                error_code: error_code.map(str::to_string),
                recovery_text: None,
            };
            (state, audio_capture, volume_state)
        };
        release_recording_resources(audio_capture, volume_state);
        app_log::info(message);
        state
    }

    fn force_stop_generation(
        &self,
        generation: u64,
        phase: SessionPhase,
        message: &str,
        error_code: Option<&str>,
    ) -> Option<SessionState> {
        let (state, audio_capture, volume_state) = {
            let Ok(mut inner) = self.inner.lock() else {
                app_log::warn("停止指定会话失败：session mutex poisoned");
                return None;
            };
            if !inner.recording || inner.generation != generation {
                return None;
            }
            inner.recording = false;
            inner.phase = phase;
            inner.message = message.to_string();
            inner.error_code = error_code.map(str::to_string);
            if phase == SessionPhase::WaitingFinalResult {
                inner
                    .stop_finalizing_started_at
                    .get_or_insert_with(Instant::now);
            } else {
                inner.stop_finalizing_started_at = None;
            }
            let volume_state = inner.volume_state.take();
            let audio_capture = inner.audio_capture.take();
            let state = SessionState {
                generation: Some(inner.generation),
                recording: false,
                phase,
                message: message.to_string(),
                error_code: error_code.map(str::to_string),
                recovery_text: inner.recovery_text.clone(),
            };
            (state, audio_capture, volume_state)
        };
        release_recording_resources(audio_capture, volume_state);
        app_log::info(message);
        Some(state)
    }

    fn fail_recording_generation_and_invalidate(
        &self,
        generation: u64,
        message: &str,
        error_code: &str,
    ) -> Option<(SessionState, u64)> {
        let Ok(inner) = self.inner.lock() else {
            app_log::warn("重置异常识别失败：session mutex poisoned");
            return None;
        };
        if !inner.recording || inner.generation != generation {
            return None;
        }
        drop(inner);
        self.reset_generation_to_failed_and_invalidate(generation, message, error_code)
    }

    fn reset_generation_to_failed_and_invalidate(
        &self,
        generation: u64,
        message: &str,
        error_code: &str,
    ) -> Option<(SessionState, u64)> {
        self.reset_generation_to_failed_with_recovery(generation, message, error_code, None)
    }

    fn reset_generation_to_failed_with_recovery(
        &self,
        generation: u64,
        message: &str,
        error_code: &str,
        recovery_text: Option<String>,
    ) -> Option<(SessionState, u64)> {
        let eligible_recovery = if is_recovery_eligible_error_code(error_code) {
            recovery_text.filter(|text| !text.trim().is_empty())
        } else {
            None
        };
        let (state, guard_generation, audio_capture, volume_state) = {
            let Ok(mut inner) = self.inner.lock() else {
                app_log::warn("重置异常识别失败：session mutex poisoned");
                return None;
            };
            if inner.generation != generation
                || matches!(inner.phase, SessionPhase::Idle | SessionPhase::Succeeded)
            {
                return None;
            }
            inner.recording = false;
            inner.phase = SessionPhase::Failed;
            inner.message = message.to_string();
            inner.error_code = Some(error_code.to_string());
            inner.recovery_text = eligible_recovery;
            inner.stop_finalizing_started_at = None;
            let volume_state = inner.volume_state.take();
            let audio_capture = inner.audio_capture.take();
            inner.generation = inner.generation.wrapping_add(1);
            let guard_generation = inner.generation;
            inner.skip_post_editing = None;
            let state = state_from_inner(&inner);
            (state, guard_generation, audio_capture, volume_state)
        };
        release_recording_resources(audio_capture, volume_state);
        app_log::warn(message);
        Some((state, guard_generation))
    }

    fn force_stop_recording_generation(
        &self,
        generation: u64,
        phase: SessionPhase,
        message: &str,
        error_code: Option<&str>,
    ) -> Option<SessionState> {
        let (state, audio_capture, volume_state) = {
            let Ok(mut inner) = self.inner.lock() else {
                app_log::warn("停止指定会话失败：session mutex poisoned");
                return None;
            };
            if !inner.recording
                || inner.generation != generation
                || inner.phase != SessionPhase::Recording
            {
                return None;
            }
            inner.recording = false;
            inner.phase = phase;
            inner.message = message.to_string();
            inner.error_code = error_code.map(str::to_string);
            if phase == SessionPhase::WaitingFinalResult {
                inner
                    .stop_finalizing_started_at
                    .get_or_insert_with(Instant::now);
            } else {
                inner.stop_finalizing_started_at = None;
            }
            let volume_state = inner.volume_state.take();
            let audio_capture = inner.audio_capture.take();
            let state = SessionState {
                generation: Some(inner.generation),
                recording: false,
                phase,
                message: message.to_string(),
                error_code: error_code.map(str::to_string),
                recovery_text: inner.recovery_text.clone(),
            };
            (state, audio_capture, volume_state)
        };
        release_recording_resources(audio_capture, volume_state);
        app_log::info(message);
        Some(state)
    }

    fn begin_stopping_generation(&self, generation: u64, message: &str) -> Option<SessionState> {
        let Ok(mut inner) = self.inner.lock() else {
            app_log::warn("停止指定会话失败：session mutex poisoned");
            return None;
        };
        if !inner.recording
            || inner.generation != generation
            || inner.phase != SessionPhase::Recording
        {
            return None;
        }
        inner.phase = SessionPhase::Stopping;
        inner.message = message.to_string();
        inner.error_code = None;
        inner.stop_finalizing_started_at = Some(Instant::now());
        Some(state_from_inner(&inner))
    }

    fn stop_generation_with_grace(
        &self,
        app: Option<AppHandle>,
        generation: u64,
        grace_ms: u64,
        immediate_message: &'static str,
        grace_message: &'static str,
        log_source: &'static str,
    ) -> Option<SessionState> {
        if grace_ms == 0 {
            let state = self.force_stop_recording_generation(
                generation,
                SessionPhase::WaitingFinalResult,
                immediate_message,
                None,
            );
            if let (Some(app), Some(state)) = (app, state.as_ref()) {
                emit_state(Some(&app), state);
            }
            return state;
        }

        let effective_grace_ms = effective_stop_tail_min_wait(grace_ms).as_millis();
        let state = self.begin_stopping_generation(generation, "Recording is stopping.")?;
        emit_state(app.as_ref(), &state);
        if effective_grace_ms != u128::from(grace_ms) {
            app_log::info(format!(
                "{}，等待 {} ms 收尾（配置 {} ms，已按最小尾音窗口生效）",
                log_source, effective_grace_ms, grace_ms
            ));
        } else {
            app_log::info(format!(
                "{}，等待 {} ms 收尾",
                log_source, effective_grace_ms
            ));
        }

        let controller = self.clone();
        thread::spawn(move || {
            wait_for_stop_tail(grace_ms);
            let stopped = controller.force_stop_generation(
                generation,
                SessionPhase::WaitingFinalResult,
                grace_message,
                None,
            );
            if let (Some(app), Some(state)) = (app, stopped) {
                emit_state(Some(&app), &state);
            }
        });

        Some(state)
    }

    pub fn abort_from_worker(&self, app: &AppHandle, message: &str) {
        self.abort_from_worker_with_code(app, message, "SESSION_FAILED");
    }

    pub fn abort_from_worker_with_code(&self, app: &AppHandle, message: &str, error_code: &str) {
        let state = self.force_stop(SessionPhase::Failed, message, Some(error_code));
        emit_state(Some(app), &state);
    }

    pub fn abort_generation_from_worker_with_code(
        &self,
        app: &AppHandle,
        generation: u64,
        message: &str,
        error_code: &str,
    ) -> bool {
        match self.finish_generation(
            generation,
            Some(app),
            SessionPhase::Failed,
            message,
            Some(error_code),
        ) {
            Some(_) => true,
            None => {
                app_log::info(format!(
                    "忽略过期 ASR worker 失败状态: generation={}, error_code={}",
                    generation, error_code
                ));
                false
            }
        }
    }

    pub fn reset_generation_from_worker_with_code(
        &self,
        app: &AppHandle,
        generation: u64,
        message: &str,
        error_code: &str,
    ) -> Option<u64> {
        self.reset_generation_from_worker_with_recovery(app, generation, message, error_code, None)
    }

    pub fn reset_generation_from_worker_with_recovery(
        &self,
        app: &AppHandle,
        generation: u64,
        message: &str,
        error_code: &str,
        recovery_text: Option<String>,
    ) -> Option<u64> {
        match self.reset_generation_to_failed_with_recovery(
            generation,
            message,
            error_code,
            recovery_text,
        ) {
            Some((state, guard_generation)) => {
                emit_state(Some(app), &state);
                Some(guard_generation)
            }
            None => {
                app_log::info(format!(
                    "忽略过期 ASR worker 重置请求: generation={}, error_code={}",
                    generation, error_code
                ));
                None
            }
        }
    }

    pub fn is_current_generation(&self, generation: u64) -> bool {
        let Ok(inner) = self.inner.lock() else {
            app_log::warn("检查会话 generation 失败：session mutex poisoned");
            return false;
        };
        inner.generation == generation
    }

    fn is_recording_generation(&self, generation: u64) -> bool {
        self.inner
            .lock()
            .map(|inner| inner.recording && inner.generation == generation)
            .unwrap_or(false)
    }

    pub fn set_phase_for_generation(
        &self,
        generation: u64,
        app: Option<&AppHandle>,
        phase: SessionPhase,
        message: &str,
        error_code: Option<&str>,
    ) -> Option<SessionState> {
        let state = self.set_state_values_for_generation(generation, phase, message, error_code);
        if let Some(state) = state.as_ref() {
            emit_state(app, state);
        } else {
            app_log::info(format!(
                "忽略过期会话状态更新: generation={}, phase={:?}",
                generation, phase
            ));
        }
        state
    }

    pub fn finish_generation(
        &self,
        generation: u64,
        app: Option<&AppHandle>,
        phase: SessionPhase,
        message: &str,
        error_code: Option<&str>,
    ) -> Option<SessionState> {
        let (state, audio_capture, volume_state) = {
            let Ok(mut inner) = self.inner.lock() else {
                app_log::warn("结束指定会话失败：session mutex poisoned");
                return None;
            };
            if inner.generation != generation {
                return None;
            }
            inner.recording = false;
            inner.phase = phase;
            inner.message = message.to_string();
            inner.error_code = error_code.map(str::to_string);
            // 输出失败保留恢复文本仅走 reset_generation_to_failed_with_recovery，
            // finish_generation（含空识别、成功输出、运行时初始化失败）一律清空旧内存正文。
            inner.recovery_text = None;
            inner.stop_finalizing_started_at = None;
            inner.skip_post_editing = None;
            let volume_state = inner.volume_state.take();
            let audio_capture = inner.audio_capture.take();
            let state = state_from_inner(&inner);
            (state, audio_capture, volume_state)
        };
        release_recording_resources(audio_capture, volume_state);
        app_log::info(message);
        emit_state(app, &state);
        Some(state)
    }

    fn set_state_values(
        &self,
        recording: bool,
        phase: SessionPhase,
        message: &str,
        error_code: Option<&str>,
    ) -> SessionState {
        let Ok(mut inner) = self.inner.lock() else {
            app_log::warn("更新会话状态失败：session mutex poisoned");
            return SessionState {
                generation: None,
                recording,
                phase,
                message: message.to_string(),
                error_code: error_code.map(str::to_string),
                recovery_text: None,
            };
        };
        inner.recording = recording;
        inner.phase = phase;
        inner.message = message.to_string();
        inner.error_code = error_code.map(str::to_string);
        inner.recovery_text = None;
        state_from_inner(&inner)
    }

    fn set_state_values_for_generation(
        &self,
        generation: u64,
        phase: SessionPhase,
        message: &str,
        error_code: Option<&str>,
    ) -> Option<SessionState> {
        let Ok(mut inner) = self.inner.lock() else {
            app_log::warn("更新指定会话状态失败：session mutex poisoned");
            return None;
        };
        if inner.generation != generation {
            return None;
        }
        inner.recording = matches!(
            phase,
            SessionPhase::Starting | SessionPhase::Recording | SessionPhase::Stopping
        );
        inner.phase = phase;
        inner.message = message.to_string();
        inner.error_code = error_code.map(str::to_string);
        if phase == SessionPhase::WaitingFinalResult {
            inner
                .stop_finalizing_started_at
                .get_or_insert_with(Instant::now);
        } else if phase != SessionPhase::Stopping {
            inner.stop_finalizing_started_at = None;
        }
        Some(state_from_inner(&inner))
    }
}

pub fn emit_state(app: Option<&AppHandle>, state: &SessionState) {
    if let Some(app) = app {
        tray::set_input_active(app, is_tray_input_active_phase(state.phase));
        let _ = app.emit("session-state-changed", state);
    }
}

fn spawn_audio_level_emitter(app: AppHandle, level_rx: std::sync::mpsc::Receiver<f32>) {
    thread::spawn(move || {
        let mut last_emit = Instant::now()
            .checked_sub(Duration::from_millis(100))
            .unwrap_or_else(Instant::now);
        let mut quality = AudioQualityAccumulator::new();
        while let Ok(level) = level_rx.recv() {
            let level = level.clamp(0.0, 1.0);
            quality.observe(level);
            if last_emit.elapsed() < Duration::from_millis(80) {
                continue;
            }
            let _ = app.emit("audio-level", AudioLevel { level });
            last_emit = Instant::now();
        }
        let _ = app.emit("audio-level", AudioLevel { level: 0.0 });
        let diagnostic = quality.finish();
        if diagnostic.level_count > 0 {
            let _ = app.emit_to("main", "audio-quality-diagnostic", diagnostic);
        }
    });
}

fn spawn_asr_no_feedback_auto_stop_listener(
    controller: SessionController,
    app: Option<AppHandle>,
    generation: u64,
    activity_rx: Receiver<()>,
    seconds: u64,
    stop_grace_ms: u64,
) {
    if seconds == 0 {
        return;
    }
    thread::spawn(move || {
        let timeout = Duration::from_secs(seconds);
        loop {
            match activity_rx.recv_timeout(timeout) {
                Ok(()) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => break,
            }
        }
        if stop_generation_after_asr_no_feedback_timeout(
            &controller,
            app,
            generation,
            stop_grace_ms,
        )
        .is_some()
        {
            app_log::info(format!(
                "ASR {} 秒无有效反馈，已按手动停止流程结束录音。",
                seconds
            ));
        }
    });
}

fn stop_generation_after_asr_no_feedback_timeout(
    controller: &SessionController,
    app: Option<AppHandle>,
    generation: u64,
    stop_grace_ms: u64,
) -> Option<SessionState> {
    // Treat no ASR feedback like a user stop: keep tail capture and final-result gates intact.
    controller.stop_generation_with_grace(
        app,
        generation,
        stop_grace_ms,
        "Recording stopped after ASR no-feedback timeout.",
        "Recording stopped after ASR no-feedback timeout.",
        "ASR 无有效反馈超时触发停止录音",
    )
}

fn spawn_audio_error_listener(
    controller: SessionController,
    app: Option<AppHandle>,
    generation: u64,
    audio_error_rx: Receiver<String>,
) {
    thread::spawn(move || {
        let Ok(detail) = audio_error_rx.recv() else {
            return;
        };
        let message = format!(
            "麦克风采集异常，已停止本次识别，避免使用不完整音频。{}",
            detail
        );
        let Some((state, guard_generation)) = controller.fail_recording_generation_and_invalidate(
            generation,
            &message,
            "MIC_STREAM_FAILED",
        ) else {
            return;
        };
        if let Some(app) = app.as_ref() {
            emit_state(Some(app), &state);
            let emitted = controller.with_current_generation(guard_generation, || {
                overlay::update_status(
                    app,
                    "MIC_STREAM_FAILED",
                    "麦克风连接中断，请检查设备后重试。",
                );
                let _ = app.emit_to(
                    "main",
                    "asr-final-text",
                    asr_ws::AsrFinalText {
                        generation: guard_generation,
                        raw_text: None,
                        recovery_text: None,
                        text: String::new(),
                        error: Some(message),
                        error_code: Some("MIC_STREAM_FAILED".to_string()),
                        warning: None,
                        warning_code: None,
                    },
                );
            });
            if emitted {
                hide_audio_error_overlay(&controller, app, guard_generation);
            }
        }
    });
}

fn hide_audio_error_overlay(controller: &SessionController, app: &AppHandle, generation: u64) {
    thread::sleep(AUDIO_ERROR_OVERLAY_DURATION);
    overlay::run_for_generation(app, controller, generation, overlay::hide);
}

/// 等到本轮录音达到最长时长时返回 `true`；录音提前结束则返回 `false`。
///
/// 绝大多数录音只有几秒。此前看门狗线程每轮都睡满最长时长（默认 5 分钟），
/// 连续输入时会堆出几十个只是在睡觉的线程。
fn wait_for_max_record_duration(
    controller: &SessionController,
    generation: u64,
    max_duration: Duration,
    poll_interval: Duration,
) -> bool {
    let deadline = Instant::now() + max_duration;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return true;
        }
        thread::sleep(remaining.min(poll_interval));
        if !controller.is_recording_generation(generation) {
            return false;
        }
    }
}

fn wait_for_stop_tail(grace_ms: u64) {
    thread::sleep(effective_stop_tail_min_wait(grace_ms));
}

fn effective_stop_tail_min_wait(grace_ms: u64) -> Duration {
    Duration::from_millis(grace_ms.max(STOP_TAIL_MIN_CAPTURE_MS))
}

#[cfg(test)]
fn should_finish_stop_tail_wait(elapsed: Duration, min_wait: Duration) -> bool {
    elapsed >= min_wait
}

fn should_capture_screen_image_for_llm(config: &config::AppConfig) -> bool {
    let llm = &config.llm_post_edit;
    if !config.screen_context.enabled
        || !config.screen_context.uses_screenshot_for_llm()
        || !llm.enabled
    {
        return false;
    }
    let base_url = llm.base_url.trim();
    let api_key = llm.api_key.trim();
    let model = llm.model.trim();
    if base_url.is_empty() || api_key.is_empty() || model.is_empty() {
        return false;
    }
    crate::llm_request_adapter::get_cached_model_vision_support(base_url, model) != Some(false)
}

fn is_processing_phase(phase: SessionPhase) -> bool {
    matches!(
        phase,
        SessionPhase::WaitingFinalResult | SessionPhase::PostEditing | SessionPhase::Pasting
    )
}

fn is_tray_input_active_phase(phase: SessionPhase) -> bool {
    matches!(
        phase,
        SessionPhase::Starting
            | SessionPhase::Recording
            | SessionPhase::Stopping
            | SessionPhase::WaitingFinalResult
            | SessionPhase::PostEditing
            | SessionPhase::Pasting
    )
}

fn is_recovery_eligible_error_code(error_code: &str) -> bool {
    matches!(error_code, "CLIPBOARD_WRITE_FAILED" | "PASTE_FAILED")
}

fn state_from_inner(inner: &InnerSession) -> SessionState {
    SessionState {
        generation: Some(inner.generation),
        recording: inner.recording,
        phase: inner.phase,
        message: if matches!(inner.phase, SessionPhase::Recording) {
            if let Some(audio) = &inner.audio_capture {
                let info = audio.info();
                format!(
                    "Recording from {} at {} Hz / {} channel(s), {} PCM bytes captured.",
                    info.device_name, info.sample_rate, info.channels, info.pcm_bytes
                )
            } else {
                "Recording is active, waiting for audio stream.".to_string()
            }
        } else {
            inner.message.clone()
        },
        error_code: inner.error_code.clone(),
        recovery_text: inner.recovery_text.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        effective_stop_tail_min_wait, is_within_stop_finalizing_guard,
        should_finish_stop_tail_wait, SessionController, SessionPhase,
        STOP_FINALIZING_GUARD_WINDOW,
    };
    use std::time::{Duration, Instant};

    #[test]
    fn stop_keeps_generation_valid_for_post_processing() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.generation = 7;
        }

        let stopped = controller.force_stop_generation(
            7,
            SessionPhase::WaitingFinalResult,
            "Recording stopped.",
            None,
        );

        assert!(stopped.is_some());
        assert!(controller.is_current_generation(7));
        assert!(controller
            .set_phase_for_generation(7, None, SessionPhase::PostEditing, "Post-editing.", None)
            .is_some());
        assert!(controller
            .finish_generation(7, None, SessionPhase::Succeeded, "Done.", None)
            .is_some());
    }

    #[test]
    fn stale_worker_cannot_mutate_new_session() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.message = "Recording started.".to_string();
            inner.generation = 2;
        }

        assert!(controller
            .set_phase_for_generation(1, None, SessionPhase::PostEditing, "Stale update.", None)
            .is_none());
        assert!(controller
            .finish_generation(
                1,
                None,
                SessionPhase::Failed,
                "Stale failure.",
                Some("STALE")
            )
            .is_none());

        let state = controller.current_state();
        assert!(state.recording);
        assert_eq!(state.phase, SessionPhase::Recording);
        assert_eq!(state.error_code, None);
    }

    #[test]
    fn audio_error_failure_invalidates_current_asr_worker() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.message = "Recording started.".to_string();
            inner.generation = 9;
        }

        let (state, guard_generation) = controller
            .fail_recording_generation_and_invalidate(
                9,
                "Microphone stream failed.",
                "MIC_STREAM_FAILED",
            )
            .unwrap();

        assert!(!state.recording);
        assert_eq!(state.phase, SessionPhase::Failed);
        assert_eq!(state.error_code.as_deref(), Some("MIC_STREAM_FAILED"));
        assert!(!controller.is_current_generation(9));
        assert!(controller.is_current_generation(guard_generation));
        assert!(controller
            .set_phase_for_generation(9, None, SessionPhase::Pasting, "Stale output.", None)
            .is_none());
    }

    #[test]
    fn reset_recognition_failure_invalidates_processing_generation() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = false;
            inner.phase = SessionPhase::WaitingFinalResult;
            inner.message = "Waiting for final ASR result.".to_string();
            inner.generation = 11;
        }

        let (state, guard_generation) = controller
            .reset_generation_to_failed_and_invalidate(
                11,
                "ASR final timed out.",
                "ASR_FINAL_TIMEOUT",
            )
            .unwrap();

        assert!(!state.recording);
        assert_eq!(state.phase, SessionPhase::Failed);
        assert_eq!(state.error_code.as_deref(), Some("ASR_FINAL_TIMEOUT"));
        assert!(!super::is_processing_phase(state.phase));
        assert!(!controller.is_current_generation(11));
        assert!(controller.is_current_generation(guard_generation));
        assert!(controller
            .set_phase_for_generation(
                11,
                None,
                SessionPhase::PostEditing,
                "Stale post-editing.",
                None,
            )
            .is_none());
        assert!(controller
            .set_phase_for_generation(11, None, SessionPhase::Pasting, "Stale pasting.", None,)
            .is_none());
    }

    #[test]
    fn processing_phases_block_new_start_attempts() {
        assert!(super::is_processing_phase(SessionPhase::WaitingFinalResult));
        assert!(super::is_processing_phase(SessionPhase::PostEditing));
        assert!(super::is_processing_phase(SessionPhase::Pasting));
        assert!(!super::is_processing_phase(SessionPhase::Idle));
        assert!(!super::is_processing_phase(SessionPhase::Recording));
    }

    #[test]
    fn skip_polishing_is_scoped_and_pasting_consumes_the_request() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.generation = 4;
            inner.phase = SessionPhase::WaitingFinalResult;
        }
        assert!(!controller.request_skip_post_editing(4));
        assert!(controller.begin_post_editing(3, None).is_none());
        let skip = controller.begin_post_editing(4, None).unwrap();
        assert!(!controller.request_skip_post_editing(3));
        assert_eq!(
            controller.toggle(None).unwrap().phase,
            SessionPhase::PostEditing
        );
        assert!(*skip.borrow());
        assert!(!controller.request_skip_post_editing(4));
        assert_eq!(controller.begin_pasting(3, None), None);
        assert_eq!(controller.begin_pasting(4, None), Some(true));
        assert_eq!(controller.begin_pasting(4, None), None);
        assert!(!controller.request_skip_post_editing(4));
    }

    #[test]
    fn tray_icon_marks_input_and_processing_phases_active() {
        for phase in [
            SessionPhase::Starting,
            SessionPhase::Recording,
            SessionPhase::Stopping,
            SessionPhase::WaitingFinalResult,
            SessionPhase::PostEditing,
            SessionPhase::Pasting,
        ] {
            assert!(super::is_tray_input_active_phase(phase));
        }

        for phase in [
            SessionPhase::Idle,
            SessionPhase::Succeeded,
            SessionPhase::Failed,
        ] {
            assert!(!super::is_tray_input_active_phase(phase));
        }
    }

    #[test]
    fn toggle_ignores_starting_phase() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Starting;
            inner.message = "Recording is starting.".to_string();
            inner.generation = 3;
        }

        let state = controller.toggle(None).unwrap();

        assert!(state.recording);
        assert_eq!(state.phase, SessionPhase::Starting);
        assert!(controller.is_current_generation(3));
    }

    #[test]
    fn toggle_ignores_stopping_phase() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Stopping;
            inner.message = "Recording is stopping.".to_string();
            inner.generation = 5;
        }

        let state = controller.toggle(None).unwrap();

        assert!(state.recording);
        assert_eq!(state.phase, SessionPhase::Stopping);
        assert!(controller.is_current_generation(5));
    }

    #[test]
    fn waiting_final_shortcut_routes_to_interrupt_and_restart() {
        assert_eq!(
            super::toggle_action_for_phase(SessionPhase::WaitingFinalResult),
            super::ToggleAction::InterruptAndStart
        );
    }

    #[test]
    fn waiting_final_restart_invalidates_current_worker() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = false;
            inner.phase = SessionPhase::WaitingFinalResult;
            inner.message = "Waiting for final ASR result.".to_string();
            inner.generation = 6;
        }

        assert!(controller.prepare_waiting_final_restart());

        let state = controller.current_state();
        assert!(!state.recording);
        assert_eq!(state.phase, SessionPhase::Idle);
        assert_eq!(state.error_code, None);
        assert!(!controller.is_current_generation(6));
        assert!(controller
            .set_phase_for_generation(6, None, SessionPhase::Pasting, "Stale output.", None)
            .is_none());
    }

    #[test]
    fn toggle_recording_phase_still_allows_stop() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.message = "Recording started.".to_string();
            inner.generation = 8;
        }

        let state = controller.toggle(None).unwrap();

        assert!(matches!(
            state.phase,
            SessionPhase::Stopping | SessionPhase::WaitingFinalResult
        ));
    }

    #[test]
    fn generation_stop_with_grace_uses_stopping_phase_before_final_stop() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.message = "Recording started.".to_string();
            inner.generation = 12;
        }

        let state = controller
            .stop_generation_with_grace(
                None,
                12,
                1,
                "Recording stopped.",
                "Recording stopped after grace period.",
                "测试停止录音",
            )
            .unwrap();

        assert!(state.recording);
        assert_eq!(state.phase, SessionPhase::Stopping);
        assert!(controller.is_current_generation(12));

        std::thread::sleep(std::time::Duration::from_millis(10));
        let state = controller.current_state();
        assert!(state.recording);
        assert_eq!(state.phase, SessionPhase::Stopping);

        std::thread::sleep(std::time::Duration::from_millis(280));
        let state = controller.current_state();
        assert!(!state.recording);
        assert_eq!(state.phase, SessionPhase::WaitingFinalResult);
    }

    #[test]
    fn asr_no_feedback_timeout_uses_grace_stop_flow() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.message = "Recording started.".to_string();
            inner.generation = 14;
        }

        let state =
            super::stop_generation_after_asr_no_feedback_timeout(&controller, None, 14, 1).unwrap();

        assert!(state.recording);
        assert_eq!(state.phase, SessionPhase::Stopping);

        std::thread::sleep(std::time::Duration::from_millis(280));
        let state = controller.current_state();
        assert!(!state.recording);
        assert_eq!(state.phase, SessionPhase::WaitingFinalResult);
    }

    #[test]
    fn asr_no_feedback_timeout_ignores_stale_or_already_stopped_generation() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.message = "Recording started.".to_string();
            inner.generation = 21;
        }

        assert!(
            super::stop_generation_after_asr_no_feedback_timeout(&controller, None, 20, 0)
                .is_none()
        );
        assert_eq!(controller.current_state().phase, SessionPhase::Recording);

        controller
            .force_stop_generation(21, SessionPhase::WaitingFinalResult, "Stopped.", None)
            .unwrap();
        assert!(
            super::stop_generation_after_asr_no_feedback_timeout(&controller, None, 21, 0)
                .is_none()
        );
    }

    #[test]
    fn zero_asr_no_feedback_seconds_disables_watchdog() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.message = "Recording started.".to_string();
            inner.generation = 30;
        }
        let (_tx, rx) = std::sync::mpsc::channel();

        super::spawn_asr_no_feedback_auto_stop_listener(controller.clone(), None, 30, rx, 0, 0);
        std::thread::sleep(std::time::Duration::from_millis(20));

        let state = controller.current_state();
        assert!(state.recording);
        assert_eq!(state.phase, SessionPhase::Recording);
    }

    #[test]
    fn max_duration_watchdog_exits_as_soon_as_recording_ends() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.generation = 40;
        }
        let watchdog_controller = controller.clone();
        let watchdog = std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let reached = super::wait_for_max_record_duration(
                &watchdog_controller,
                40,
                Duration::from_secs(300),
                Duration::from_millis(5),
            );
            (reached, started.elapsed())
        });

        std::thread::sleep(Duration::from_millis(20));
        controller
            .force_stop_generation(40, SessionPhase::WaitingFinalResult, "Stopped.", None)
            .unwrap();
        let (reached, waited) = watchdog.join().unwrap();

        assert!(!reached);
        // 不再睡满 5 分钟上限；留足余量避免在高负载机器上误报。
        assert!(waited < Duration::from_secs(5));
    }

    #[test]
    fn max_duration_watchdog_fires_when_recording_outlasts_the_limit() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.generation = 41;
        }

        assert!(super::wait_for_max_record_duration(
            &controller,
            41,
            Duration::from_millis(30),
            Duration::from_millis(5),
        ));
    }

    #[test]
    fn max_duration_watchdog_ignores_a_newer_recording_generation() {
        // 旧会话的看门狗不能把后来开始的新一轮录音当成自己的。
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.generation = 43;
        }

        assert!(!super::wait_for_max_record_duration(
            &controller,
            42,
            Duration::from_secs(300),
            Duration::from_millis(5),
        ));
    }

    #[test]
    fn stop_tail_wait_does_not_finish_before_min_wait() {
        assert!(!should_finish_stop_tail_wait(
            Duration::from_millis(220),
            Duration::from_millis(250),
        ));
    }

    #[test]
    fn effective_stop_tail_min_wait_has_internal_floor() {
        assert_eq!(effective_stop_tail_min_wait(50), Duration::from_millis(250));
        assert_eq!(
            effective_stop_tail_min_wait(800),
            Duration::from_millis(800)
        );
        assert_eq!(
            effective_stop_tail_min_wait(2_500),
            Duration::from_millis(2_500)
        );
    }

    #[test]
    fn stop_tail_wait_finishes_after_fixed_wait() {
        assert!(should_finish_stop_tail_wait(
            Duration::from_millis(250),
            Duration::from_millis(250),
        ));
    }

    #[test]
    fn stop_tail_wait_does_not_extend_for_recent_voice() {
        assert!(should_finish_stop_tail_wait(
            Duration::from_millis(250),
            Duration::from_millis(250),
        ));
    }

    #[test]
    fn begin_stopping_generation_rejects_starting_and_stopping_reentry() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Starting;
            inner.message = "Recording is starting.".to_string();
            inner.generation = 50;
            inner.stop_grace_ms = 250;
        }

        // Starting 阶段不得进入 Stopping，也不得被 stop() 覆盖。
        assert!(controller
            .begin_stopping_generation(50, "Recording is stopping.")
            .is_none());
        let state = controller.stop(None).unwrap();
        assert_eq!(state.phase, SessionPhase::Starting);
        assert!(state.recording);

        {
            let mut inner = controller.inner.lock().unwrap();
            inner.phase = SessionPhase::Recording;
            inner.message = "Recording started.".to_string();
        }
        let stopping = controller
            .begin_stopping_generation(50, "Recording is stopping.")
            .unwrap();
        assert_eq!(stopping.phase, SessionPhase::Stopping);

        // 已经在 Stopping 阶段时禁止重复进入或再次触发 stop_generation_with_grace。
        assert!(controller
            .begin_stopping_generation(50, "Duplicate stop.")
            .is_none());
        assert!(controller
            .stop_generation_with_grace(None, 50, 0, "Immediate.", "Grace.", "duplicate")
            .is_none());
        let state = controller.stop(None).unwrap();
        assert_eq!(state.phase, SessionPhase::Stopping);
        assert!(state.recording);
    }

    #[test]
    fn stop_uses_cached_stop_grace_ms_without_reloading_config() {
        let immediate = SessionController::default();
        {
            let mut inner = immediate.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.generation = 60;
            inner.stop_grace_ms = 0;
        }
        let state = immediate.stop(None).unwrap();
        assert!(!state.recording);
        assert_eq!(state.phase, SessionPhase::WaitingFinalResult);

        let graced = SessionController::default();
        {
            let mut inner = graced.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.generation = 61;
            inner.stop_grace_ms = 1;
        }
        let state = graced.stop(None).unwrap();
        assert!(state.recording);
        assert_eq!(state.phase, SessionPhase::Stopping);
        std::thread::sleep(Duration::from_millis(280));
        let final_state = graced.current_state();
        assert!(!final_state.recording);
        assert_eq!(final_state.phase, SessionPhase::WaitingFinalResult);
    }

    #[test]
    fn capture_image_for_llm_requires_complete_config_and_non_text_only_model() {
        let mut config = crate::config::AppConfig::default();
        config.screen_context.enabled = true;
        config.screen_context.llm_mode =
            crate::config::SCREEN_CONTEXT_LLM_MODE_SCREENSHOT.to_string();
        config.llm_post_edit.enabled = true;
        config.llm_post_edit.base_url = "https://session-vision-gate.invalid/v1".to_string();
        config.llm_post_edit.api_key = "test-key".to_string();
        config.llm_post_edit.model = "vision-capable-or-unknown".to_string();

        // 配置完整且尚未判定不支持图片时应启用截图编码。
        assert!(super::should_capture_screen_image_for_llm(&config));

        // 任一必填项缺失（未配置完整）应跳过截图编码。
        let mut missing_key = config.clone();
        missing_key.llm_post_edit.api_key = "   ".to_string();
        assert!(!super::should_capture_screen_image_for_llm(&missing_key));

        let mut missing_model = config.clone();
        missing_model.llm_post_edit.model.clear();
        assert!(!super::should_capture_screen_image_for_llm(&missing_model));

        // 切到仅 OCR 模式或关闭润色时应跳过。
        let mut ocr_only = config.clone();
        ocr_only.screen_context.llm_mode = crate::config::SCREEN_CONTEXT_LLM_MODE_OCR.to_string();
        assert!(!super::should_capture_screen_image_for_llm(&ocr_only));

        // 已缓存为不支持图片的纯文本模型应直接跳过截图编码。
        let mut text_only = config.clone();
        text_only.llm_post_edit.model = "cached-text-only-model".to_string();
        crate::llm_request_adapter::store_cached_model_vision_support(
            &text_only.llm_post_edit.base_url,
            &text_only.llm_post_edit.model,
            false,
        );
        assert!(!super::should_capture_screen_image_for_llm(&text_only));
    }

    #[test]
    fn stop_guard_window_blocks_only_within_700ms_after_stop() {
        let now = Instant::now();
        assert!(!is_within_stop_finalizing_guard(None, now));
        assert!(is_within_stop_finalizing_guard(Some(now), now));
        assert!(is_within_stop_finalizing_guard(
            Some(now),
            now + Duration::from_millis(699)
        ));
        assert!(!is_within_stop_finalizing_guard(
            Some(now),
            now + STOP_FINALIZING_GUARD_WINDOW
        ));
        assert!(!is_within_stop_finalizing_guard(
            Some(now),
            now + Duration::from_millis(800)
        ));
    }

    #[test]
    fn toggle_ignores_waiting_final_within_stop_guard_window_and_allows_after() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
            inner.message = "Recording started.".to_string();
            inner.generation = 70;
            inner.stop_grace_ms = 0;
        }

        // 停录立即进入 WaitingFinalResult 并记录 stop_finalizing_started_at。
        let stopped = controller.stop(None).unwrap();
        assert_eq!(stopped.phase, SessionPhase::WaitingFinalResult);

        // 700ms 保护窗口内误连按热键应被忽略，不中断当前 generation。
        let ignored = controller.toggle(None).unwrap();
        assert_eq!(ignored.phase, SessionPhase::WaitingFinalResult);
        assert!(controller.is_current_generation(70));
        assert!(!controller.prepare_waiting_final_restart());
        assert!(controller.is_current_generation(70));

        // 超过 700ms 后应恢复正常响应，允许中断等待最终结果。
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.stop_finalizing_started_at =
                Instant::now().checked_sub(Duration::from_millis(750));
        }
        assert!(controller.prepare_waiting_final_restart());
        assert_eq!(controller.current_state().phase, SessionPhase::Idle);
        assert!(!controller.is_current_generation(70));
    }

    #[test]
    fn starting_overlay_action_guards_phase_and_generation_transitions() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.generation = 80;
            inner.phase = SessionPhase::Starting;
        }
        assert_eq!(
            controller.starting_overlay_action(80),
            super::StartingOverlayAction::ShowStarting
        );
        assert_eq!(
            controller.starting_overlay_action(79),
            super::StartingOverlayAction::Skip
        );

        // 开麦先于主线程显示完成进入 Recording 时，仍应显示悬浮窗但不回退覆盖为 starting。
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.phase = SessionPhase::Recording;
        }
        assert_eq!(
            controller.starting_overlay_action(80),
            super::StartingOverlayAction::ShowPreserveCurrentPayload
        );

        {
            let mut inner = controller.inner.lock().unwrap();
            inner.phase = SessionPhase::Failed;
        }
        assert_eq!(
            controller.starting_overlay_action(80),
            super::StartingOverlayAction::Skip
        );
    }

    #[test]
    fn recovery_text_is_kept_only_for_output_failures_and_redacted_in_debug() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.generation = 90;
            inner.phase = SessionPhase::Pasting;
        }

        // 非输出错误不得写入 recovery_text。
        let (asr_fail_state, next_gen) = controller
            .reset_generation_to_failed_with_recovery(
                90,
                "ASR failed",
                "ASR_NETWORK_FAILED",
                Some("不该保存的正文".to_string()),
            )
            .unwrap();
        assert_eq!(asr_fail_state.recovery_text, None);
        assert_eq!(controller.recovery_text(), None);

        // 剪贴板写入失败时，应在内存中保留待恢复文本，且 Debug 输出不泄露正文。
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.phase = SessionPhase::Pasting;
        }
        let (clip_fail_state, after_clip_gen) = controller
            .reset_generation_to_failed_with_recovery(
                next_gen,
                "打开剪贴板失败",
                "CLIPBOARD_WRITE_FAILED",
                Some("珍贵的 60 秒口述正文".to_string()),
            )
            .unwrap();
        assert_eq!(
            clip_fail_state.recovery_text.as_deref(),
            Some("珍贵的 60 秒口述正文")
        );
        assert_eq!(
            controller.recovery_text().as_deref(),
            Some("珍贵的 60 秒口述正文")
        );
        let debug_str = format!("{clip_fail_state:?}");
        assert!(!debug_str.contains("珍贵的 60 秒口述正文"));
        assert!(debug_str.contains("<redacted>"));

        // 手动清除立即清空内存中的恢复文本。
        assert!(controller.clear_recovery_text(None));
        assert_eq!(controller.recovery_text(), None);
        assert!(!controller.clear_recovery_text(None));

        // 再次触发粘贴失败后，成功完成新输出也必须清空恢复文本。
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.phase = SessionPhase::Pasting;
        }
        let (_, after_paste_gen) = controller
            .reset_generation_to_failed_with_recovery(
                after_clip_gen,
                "粘贴失败",
                "PASTE_FAILED",
                Some("待恢复文本".to_string()),
            )
            .unwrap();
        assert_eq!(controller.recovery_text().as_deref(), Some("待恢复文本"));
        controller
            .finish_generation(after_paste_gen, None, SessionPhase::Succeeded, "Done", None)
            .unwrap();
        assert_eq!(controller.recovery_text(), None);
        let serialized = serde_json::to_value(controller.current_state()).unwrap();
        assert!(serialized.get("recovery_text").is_none());
    }

    #[test]
    fn non_output_finish_and_set_state_values_clear_stale_recovery_text() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.generation = 95;
            inner.phase = SessionPhase::Pasting;
        }
        let (_, next_gen) = controller
            .reset_generation_to_failed_with_recovery(
                95,
                "打开剪贴板失败",
                "CLIPBOARD_WRITE_FAILED",
                Some("旧会话恢复正文".to_string()),
            )
            .unwrap();
        assert_eq!(
            controller.recovery_text().as_deref(),
            Some("旧会话恢复正文")
        );

        // 空识别/运行时失败等通过 finish_generation 进入 Failed 时必须清空旧 recovery_text。
        let failed_state = controller
            .finish_generation(
                next_gen,
                None,
                SessionPhase::Failed,
                "没有识别到文字",
                Some("EMPTY_TRANSCRIPT"),
            )
            .unwrap();
        assert_eq!(failed_state.recovery_text, None);
        assert_eq!(controller.recovery_text(), None);

        // 配置缺失等通过 set_state_values 更新状态时也必须清空旧 recovery_text。
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.recovery_text = Some("另一段残留恢复正文".to_string());
        }
        controller.set_state_values(
            false,
            SessionPhase::Failed,
            "缺少配置",
            Some("CONFIG_MISSING"),
        );
        assert_eq!(controller.recovery_text(), None);
        assert_eq!(controller.current_state().recovery_text, None);
    }

    #[test]
    fn with_current_generation_runs_only_for_matching_generation_and_reports_status() {
        let controller = SessionController::default();
        {
            let mut inner = controller.inner.lock().unwrap();
            inner.generation = 42;
        }
        let mut stale_ran = false;
        assert!(!controller.with_current_generation(41, || {
            stale_ran = true;
        }));
        assert!(!stale_ran);

        let mut current_ran = false;
        assert!(controller.with_current_generation(42, || {
            current_ran = true;
        }));
        assert!(current_ran);
    }

    #[test]
    fn session_state_carries_current_generation_across_transitions() {
        let controller = SessionController::default();
        assert_eq!(controller.current_state().generation, Some(0));

        {
            let mut inner = controller.inner.lock().unwrap();
            inner.generation = 7;
            inner.recording = true;
            inner.phase = SessionPhase::Recording;
        }
        assert_eq!(controller.current_state().generation, Some(7));

        let finished = controller
            .finish_generation(7, None, SessionPhase::Succeeded, "done", None)
            .expect("finish generation 7");
        assert_eq!(finished.generation, Some(7));

        let config_err = controller.set_state_values(
            false,
            SessionPhase::Failed,
            "missing auth",
            Some("ASR_AUTH_MISSING"),
        );
        assert_eq!(config_err.generation, Some(7));

        {
            let mut inner = controller.inner.lock().unwrap();
            inner.generation = 8;
            inner.recording = false;
            inner.phase = SessionPhase::Pasting;
        }
        let (failed, guard_generation) = controller
            .reset_generation_to_failed_with_recovery(
                8,
                "paste failed",
                "PASTE_FAILED",
                Some("恢复正文".to_string()),
            )
            .expect("reset generation 8 with recovery");
        assert_eq!(guard_generation, 9);
        assert_eq!(failed.generation, Some(9));
    }
}
