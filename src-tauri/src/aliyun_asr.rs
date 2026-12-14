//! Alibaba Cloud FunASR realtime WebSocket provider.
//!
//! Intermediate `result-generated` messages are only surfaced as captions.
//! Final text is released to the main pipeline after `task-finished`, matching
//! VoxType's rule that interim ASR text must never trigger LLM, paste, stats,
//! recent context, or auto-hotword history.

use crate::config::effective_hotwords;
use crate::screen_context::PendingScreenContext;
use crate::session::{SessionController, SessionPhase};
use crate::{
    app_log, asr,
    asr_activity::AsrActivityReporter,
    asr_ws::{
        self, abort_if_stale_generation, close_websocket_quietly, send_pace_for_queue,
        send_ws_message_with_timeout, websocket_response_poll_timeout, AudioSendPacer,
        LiveCaptionBuffer, PartialTextLimiter, WS_SEND_TIMEOUT,
    },
    audio,
    config::AppConfig,
};
use futures_util::{Sink, Stream, StreamExt};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::future::Future;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::AppHandle;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue, Request};
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use uuid::Uuid;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const TASK_STARTED_TIMEOUT: Duration = Duration::from_secs(8);
const TEST_FINISHED_TIMEOUT: Duration = Duration::from_secs(8);
const RESPONSE_POLL_TIMEOUT: Duration = Duration::from_millis(20);
const CONTEXT_MESSAGE_LIMIT: usize = 5;
const CONTEXT_MESSAGE_MAX_CHARS: usize = 400;
const CONTEXT_HOTWORD_LIMIT: usize = 80;
pub(crate) const ALIYUN_CONNECT_TIMEOUT_MESSAGE: &str =
    "连接阿里云 ASR 超时，请检查网络或代理后重试。";
const ALIYUN_FINAL_TIMEOUT_MESSAGE: &str = "等待阿里云 ASR 最终结果超时，请检查网络后重试。";
const ALIYUN_CONNECTION_CLOSED_MESSAGE: &str =
    "阿里云 ASR 连接已结束，但未返回完整最终结果。请重试，或检查网络稳定性。";

#[derive(Debug, Clone, PartialEq, Eq)]
enum AliyunServerEvent {
    TaskStarted,
    ResultGenerated {
        text: String,
        sentence_end: bool,
    },
    TaskFinished,
    TaskFailed {
        error_code: String,
        error_message: String,
    },
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ProviderSurfaceEvent {
    Started,
    PartialText(String),
    StableText(String),
    Finished,
    Failed(String),
}

#[derive(Debug, Default)]
struct AliyunFinalGate {
    task_started: bool,
    task_finished: bool,
    final_sentences: Vec<String>,
    failed: Option<String>,
}

impl AliyunFinalGate {
    /// Converts provider events into UI-safe updates while holding back final text.
    fn apply(&mut self, event: AliyunServerEvent) -> Option<ProviderSurfaceEvent> {
        match event {
            AliyunServerEvent::TaskStarted => {
                self.task_started = true;
                Some(ProviderSurfaceEvent::Started)
            }
            AliyunServerEvent::ResultGenerated { text, sentence_end } => {
                let text = normalize_live_text(&text);
                if text.trim().is_empty() {
                    return None;
                }
                if sentence_end {
                    self.final_sentences.push(text);
                    Some(ProviderSurfaceEvent::StableText(
                        self.accumulated_text(None),
                    ))
                } else {
                    Some(ProviderSurfaceEvent::PartialText(
                        self.accumulated_text(Some(&text)),
                    ))
                }
            }
            AliyunServerEvent::TaskFinished => {
                self.task_finished = true;
                Some(ProviderSurfaceEvent::Finished)
            }
            AliyunServerEvent::TaskFailed {
                error_code,
                error_message,
            } => {
                let error = friendly_task_failed_error(&error_code, &error_message);
                self.failed = Some(error.clone());
                Some(ProviderSurfaceEvent::Failed(error))
            }
            AliyunServerEvent::Unknown(_) => None,
        }
    }

    fn final_text(&self) -> Result<Option<String>, String> {
        if let Some(error) = &self.failed {
            return Err(error.clone());
        }
        if !self.task_finished {
            return Ok(None);
        }
        Ok(Some(self.accumulated_text(None)))
    }

    fn accumulated_text(&self, current: Option<&str>) -> String {
        let mut text = self.final_sentences.concat();
        if let Some(current) = current {
            text.push_str(current);
        }
        text.trim().to_string()
    }

    fn has_final_text(&self) -> bool {
        self.final_sentences
            .iter()
            .any(|text| !text.trim().is_empty())
    }
}

pub(crate) async fn test_connection(config: &AppConfig) -> Result<(), String> {
    validate_configured(config)?;

    let mut test_config = config.clone();
    test_config.context.hotwords.clear();
    test_config.context.prompt_context.clear();
    test_config.context.recent_context.clear();

    let request = build_client_request(&test_config)?;
    let (mut websocket, _) = await_connect(
        connect_async(request),
        CONNECT_TIMEOUT,
        ALIYUN_CONNECT_TIMEOUT_MESSAGE,
    )
    .await?;
    let task_id = Uuid::new_v4().to_string();
    send_run_task(&mut websocket, &task_id, &test_config, Vec::new()).await?;
    wait_for_task_started(&mut websocket, TASK_STARTED_TIMEOUT, || true).await?;
    send_ws_message_with_timeout(
        &mut websocket,
        Message::Binary(silent_test_audio(&test_config).into()),
        WS_SEND_TIMEOUT,
        "发送阿里云 ASR 测试音频",
    )
    .await?;
    send_finish_task(&mut websocket, &task_id).await?;
    wait_for_task_finished(&mut websocket, TEST_FINISHED_TIMEOUT).await?;
    close_websocket_quietly(&mut websocket).await;
    Ok(())
}

pub(crate) async fn recognize_stream(
    config: AppConfig,
    audio_rx: Receiver<Vec<u8>>,
    app: AppHandle,
    session: SessionController,
    generation: u64,
    screen_context: Arc<PendingScreenContext>,
    activity: AsrActivityReporter,
) -> Result<String, String> {
    validate_configured(&config)?;

    let request = build_client_request(&config)?;
    // 握手与屏幕 OCR 等待并行，在握手完成当下即记录纯建连耗时。
    let connect_started = Instant::now();
    let connect_future = async {
        let result = await_connect(
            connect_async(request),
            CONNECT_TIMEOUT,
            ALIYUN_CONNECT_TIMEOUT_MESSAGE,
        )
        .await;
        if result.is_ok() {
            app_log::info(format!(
                "阿里云 ASR WebSocket 已连接: elapsed_ms={}",
                connect_started.elapsed().as_millis()
            ));
        }
        result
    };
    let (connect_result, screen_context_text) =
        futures_util::future::join(connect_future, screen_context.resolve()).await;
    let (mut websocket, _) = connect_result?;
    abort_if_stale_generation(&session, generation, &mut websocket, "阿里云").await?;

    let task_id = Uuid::new_v4().to_string();
    let context = build_context_payload(&config, screen_context_text.as_deref());
    send_run_task(&mut websocket, &task_id, &config, context).await?;
    if let Err(err) = wait_for_task_started(&mut websocket, TASK_STARTED_TIMEOUT, || {
        session.is_current_generation(generation)
    })
    .await
    {
        if !session.is_current_generation(generation) {
            close_websocket_quietly(&mut websocket).await;
        }
        return Err(err);
    }
    app_log::info("阿里云 ASR 任务已启动");

    let mut pending_audio: VecDeque<Vec<u8>> = VecDeque::new();
    let mut audio_pacer = AudioSendPacer::new();
    let mut audio_input_closed = false;
    let mut audio_packets_sent = 0_u64;
    let mut finish_task_sent = false;
    let mut final_wait_started: Option<Instant> = None;
    let final_timeout =
        Duration::from_secs_f64(config.request.final_result_timeout_seconds.max(0.5));
    let mut partial_limiter = PartialTextLimiter::new();
    let mut live_caption = LiveCaptionBuffer::new();
    let mut last_feedback_text = String::new();
    let mut gate = AliyunFinalGate {
        task_started: true,
        ..AliyunFinalGate::default()
    };

    loop {
        abort_if_stale_generation(&session, generation, &mut websocket, "阿里云").await?;

        if !audio_input_closed {
            loop {
                match audio_rx.try_recv() {
                    Ok(chunk) => {
                        if !chunk.is_empty() {
                            pending_audio.push_back(chunk);
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        audio_input_closed = true;
                        audio_pacer.clamp_for_tail_flush();
                        break;
                    }
                }
            }
        }

        if !finish_task_sent && audio_pacer.ready_to_send() {
            let mut send_finish_now = false;
            if let Some(chunk) = pending_audio.pop_front() {
                let chunk_len = chunk.len();
                send_ws_message_with_timeout(
                    &mut websocket,
                    Message::Binary(chunk.into()),
                    WS_SEND_TIMEOUT,
                    "发送阿里云 ASR 音频",
                )
                .await?;
                audio_packets_sent += 1;
                if should_send_finish_task_after_chunk(audio_input_closed, pending_audio.is_empty())
                {
                    send_finish_now = true;
                } else {
                    audio_pacer.mark_sent_bytes(
                        chunk_len,
                        send_pace_for_queue(audio_input_closed, pending_audio.len()),
                    );
                }
            } else if audio_input_closed {
                if audio_packets_sent == 0 {
                    close_websocket_quietly(&mut websocket).await;
                    return Err(asr_ws::ASR_NO_AUDIO_MESSAGE.to_owned());
                }
                send_finish_now = true;
            }
            if send_finish_now {
                send_finish_task(&mut websocket, &task_id).await?;
                finish_task_sent = true;
                final_wait_started = Some(Instant::now());
                if session
                    .set_phase_for_generation(
                        generation,
                        Some(&app),
                        SessionPhase::WaitingFinalResult,
                        "Waiting for final ASR result.",
                        None,
                    )
                    .is_none()
                {
                    close_websocket_quietly(&mut websocket).await;
                    return Err("ASR session expired.".to_string());
                }
                app_log::info(format!(
                    "阿里云 ASR finish-task 已发送: packets={audio_packets_sent}"
                ));
            }
        }

        let poll_timeout =
            websocket_response_poll_timeout(finish_task_sent, &audio_pacer, RESPONSE_POLL_TIMEOUT);
        if let Some(event) = poll_server_event(&mut websocket, poll_timeout).await? {
            abort_if_stale_generation(&session, generation, &mut websocket, "阿里云").await?;
            if let Some(surface_event) = gate.apply(event) {
                if provider_surface_event_has_activity(
                    &surface_event,
                    &gate,
                    &mut last_feedback_text,
                ) {
                    activity.mark_feedback();
                }
                match surface_event {
                    ProviderSurfaceEvent::PartialText(text)
                    | ProviderSurfaceEvent::StableText(text) => {
                        if let Some(caption) = live_caption.update(&text) {
                            if let Some(text) = partial_limiter.emit_or_defer(&caption) {
                                asr_ws::emit_partial_text(&app, &text);
                            }
                        }
                    }
                    ProviderSurfaceEvent::Finished => {
                        close_websocket_quietly(&mut websocket).await;
                        break;
                    }
                    ProviderSurfaceEvent::Failed(error) => {
                        app_log::warn(format!("阿里云 ASR 服务端返回 task-failed: {}", error));
                        close_websocket_quietly(&mut websocket).await;
                        return Err(error);
                    }
                    ProviderSurfaceEvent::Started => {}
                }
            }
        }
        abort_if_stale_generation(&session, generation, &mut websocket, "阿里云").await?;
        if let Some(text) = partial_limiter.emit_pending_if_ready() {
            asr_ws::emit_partial_text(&app, &text);
        }

        if finish_task_sent
            && final_wait_started
                .map(|started| started.elapsed() >= final_timeout)
                .unwrap_or(false)
        {
            close_websocket_quietly(&mut websocket).await;
            return Err(ALIYUN_FINAL_TIMEOUT_MESSAGE.to_string());
        }
    }

    Ok(asr::normalize_final_text(
        &gate.final_text()?.unwrap_or_default(),
        config.typing.remove_trailing_period,
    ))
}

fn validate_configured(config: &AppConfig) -> Result<(), String> {
    if config.aliyun_asr.api_key.trim().is_empty() {
        return Err("请先填写阿里云 ASR API Key。".to_string());
    }
    if config.aliyun_asr.model.trim().is_empty() {
        return Err("请先填写阿里云 ASR 模型名。".to_string());
    }
    if config.aliyun_asr.workspace_id.trim().is_empty()
        && config.aliyun_asr.websocket_url.trim().is_empty()
    {
        return Err("请先填写阿里云 ASR Workspace ID，或填写自定义 WebSocket 地址。".to_string());
    }
    Ok(())
}

fn build_client_request(config: &AppConfig) -> Result<Request<()>, String> {
    let websocket_url = build_websocket_url(config);
    let mut request = websocket_url
        .as_str()
        .into_client_request()
        .map_err(|err| format!("创建阿里云 ASR WebSocket 请求失败: {}", err))?;
    request.headers_mut().insert(
        HeaderName::from_static("authorization"),
        HeaderValue::from_str(&format!("Bearer {}", config.aliyun_asr.api_key.trim()))
            .map_err(|err| format!("阿里云 ASR Authorization header 无效: {}", err))?,
    );
    let workspace_id = config.aliyun_asr.workspace_id.trim();
    if !workspace_id.is_empty() {
        request.headers_mut().insert(
            HeaderName::from_static("x-dashscope-workspace"),
            HeaderValue::from_str(workspace_id)
                .map_err(|err| format!("阿里云 ASR Workspace header 无效: {}", err))?,
        );
    }
    Ok(request)
}

fn build_websocket_url(config: &AppConfig) -> String {
    let custom = config.aliyun_asr.websocket_url.trim();
    if !custom.is_empty() {
        return custom.to_string();
    }
    format!(
        "wss://{}.{}.maas.aliyuncs.com/api-ws/v1/inference",
        config.aliyun_asr.workspace_id.trim(),
        config.aliyun_asr.region.trim()
    )
}

fn build_run_task_payload(task_id: &str, config: &AppConfig, context: Vec<Value>) -> Value {
    let mut parameters = json!({
        "format": "pcm",
        "sample_rate": audio::ASR_OUTPUT_SAMPLE_RATE,
        "semantic_punctuation_enabled": config.aliyun_asr.semantic_punctuation_enabled,
        "max_sentence_silence": config.aliyun_asr.max_sentence_silence,
    });
    if !config.aliyun_asr.language_hint.trim().is_empty() {
        parameters["language_hints"] = json!([config.aliyun_asr.language_hint.trim()]);
    }
    if !config.aliyun_asr.vocabulary_id.trim().is_empty() {
        parameters["vocabulary_id"] = json!(config.aliyun_asr.vocabulary_id.trim());
    }
    let input = if context.is_empty() {
        json!({})
    } else {
        json!({ "context": context })
    };

    json!({
        "header": {
            "action": "run-task",
            "task_id": task_id,
            "streaming": "duplex",
        },
        "payload": {
            "task_group": "audio",
            "task": "asr",
            "function": "recognition",
            "model": config.aliyun_asr.model,
            "parameters": parameters,
            "input": input,
        }
    })
}

fn build_finish_task_payload(task_id: &str) -> Value {
    json!({
        "header": {
            "action": "finish-task",
            "task_id": task_id,
            "streaming": "duplex",
        },
        "payload": {
            "input": {}
        }
    })
}

fn build_context_payload(config: &AppConfig, screen_context: Option<&str>) -> Vec<Value> {
    let hotwords = effective_hotwords(config)
        .into_iter()
        .filter_map(|word| non_empty(&word))
        .take(CONTEXT_HOTWORD_LIMIT)
        .collect::<Vec<_>>();
    let hotword_block = if hotwords.is_empty() {
        None
    } else {
        Some(format!("Recognition terms:\n{}", hotwords.join("\n")))
    };
    let screen_block = screen_context
        .map(asr::dedupe_screen_context_lines)
        .filter(|text| !text.is_empty())
        .map(|text| {
            format!(
                "Screen OCR context. Use only to correct names, file names, code identifiers and UI terms:\n{}",
                text
            )
        });

    let mut blocks = Vec::new();
    if let Some(block) = hotword_block {
        blocks.push(block);
    }

    let reserved_for_screen = usize::from(screen_block.is_some());
    let middle_limit = CONTEXT_MESSAGE_LIMIT.saturating_sub(blocks.len() + reserved_for_screen);
    for block in recent_and_prompt_context_blocks(config)
        .into_iter()
        .take(middle_limit)
    {
        blocks.push(block);
    }
    if let Some(block) = screen_block {
        blocks.push(block);
    }

    blocks
        .into_iter()
        .take(CONTEXT_MESSAGE_LIMIT)
        .map(|text| {
            json!({
                "role": "user",
                "content": [{
                    "type": "input_text",
                    "text": cap_chars(&text, CONTEXT_MESSAGE_MAX_CHARS),
                }]
            })
        })
        .collect()
}

fn recent_and_prompt_context_blocks(config: &AppConfig) -> Vec<String> {
    let mut blocks = Vec::new();
    if config.context.enable_recent_context {
        let mut recent = config
            .context
            .recent_context
            .iter()
            .rev()
            .filter_map(|item| non_empty(&item.text))
            .take(2)
            .collect::<Vec<_>>();
        recent.reverse();
        for item in recent {
            blocks.push(format!("Recent voice input:\n{}", item));
        }
    }
    for item in config
        .context
        .prompt_context
        .iter()
        .filter_map(|item| non_empty(&item.text))
        .take(2)
    {
        blocks.push(format!("Writing context:\n{}", item));
    }
    blocks
}

async fn send_run_task<S>(
    websocket: &mut S,
    task_id: &str,
    config: &AppConfig,
    context: Vec<Value>,
) -> Result<(), String>
where
    S: Sink<Message, Error = WsError> + Unpin,
{
    send_ws_message_with_timeout(
        websocket,
        Message::Text(
            build_run_task_payload(task_id, config, context)
                .to_string()
                .into(),
        ),
        WS_SEND_TIMEOUT,
        "发送阿里云 ASR run-task",
    )
    .await
}

async fn send_finish_task<S>(websocket: &mut S, task_id: &str) -> Result<(), String>
where
    S: Sink<Message, Error = WsError> + Unpin,
{
    send_ws_message_with_timeout(
        websocket,
        Message::Text(build_finish_task_payload(task_id).to_string().into()),
        WS_SEND_TIMEOUT,
        "发送阿里云 ASR finish-task",
    )
    .await
}

async fn wait_for_task_started<S>(
    websocket: &mut S,
    timeout: Duration,
    is_still_active: impl Fn() -> bool,
) -> Result<(), String>
where
    S: Stream<Item = Result<Message, WsError>> + Unpin,
{
    let started_at = Instant::now();
    loop {
        if !is_still_active() {
            return Err("ASR session expired.".to_string());
        }
        if started_at.elapsed() >= timeout {
            return Err("阿里云 ASR 已连接，但未收到 task-started。".to_string());
        }
        let poll_timeout = (timeout - started_at.elapsed()).min(Duration::from_millis(250));
        if let Some(event) = poll_server_event(websocket, poll_timeout).await? {
            match event {
                AliyunServerEvent::TaskStarted => return Ok(()),
                AliyunServerEvent::TaskFailed {
                    error_code,
                    error_message,
                } => return Err(friendly_task_failed_error(&error_code, &error_message)),
                _ => {}
            }
        }
    }
}

fn should_send_finish_task_after_chunk(audio_input_closed: bool, pending_is_empty: bool) -> bool {
    audio_input_closed && pending_is_empty
}

fn provider_surface_event_has_activity(
    event: &ProviderSurfaceEvent,
    gate: &AliyunFinalGate,
    last_feedback_text: &mut String,
) -> bool {
    match event {
        ProviderSurfaceEvent::PartialText(text) => {
            if text.trim().is_empty() || text == last_feedback_text {
                return false;
            }
            *last_feedback_text = text.clone();
            true
        }
        ProviderSurfaceEvent::StableText(text) => {
            if text.trim().is_empty() {
                return false;
            }
            *last_feedback_text = text.clone();
            true
        }
        ProviderSurfaceEvent::Finished => gate.has_final_text(),
        ProviderSurfaceEvent::Started | ProviderSurfaceEvent::Failed(_) => false,
    }
}

async fn wait_for_task_finished<S>(websocket: &mut S, timeout: Duration) -> Result<(), String>
where
    S: Stream<Item = Result<Message, WsError>> + Unpin,
{
    let started_at = Instant::now();
    loop {
        if started_at.elapsed() >= timeout {
            return Err("阿里云 ASR 已连接，但测试未收到 task-finished。".to_string());
        }
        let poll_timeout = (timeout - started_at.elapsed()).min(Duration::from_millis(250));
        if let Some(event) = poll_server_event(websocket, poll_timeout).await? {
            match event {
                AliyunServerEvent::TaskFinished => return Ok(()),
                AliyunServerEvent::TaskFailed {
                    error_code,
                    error_message,
                } => return Err(friendly_task_failed_error(&error_code, &error_message)),
                _ => {}
            }
        }
    }
}

async fn poll_server_event<S>(
    websocket: &mut S,
    timeout_duration: Duration,
) -> Result<Option<AliyunServerEvent>, String>
where
    S: Stream<Item = Result<Message, WsError>> + Unpin,
{
    let message = match tokio::time::timeout(timeout_duration, websocket.next()).await {
        Ok(Some(Ok(message))) => message,
        Ok(Some(Err(err))) => return Err(format!("阿里云 ASR 连接已中断: {}", err)),
        Ok(None) => return Err(ALIYUN_CONNECTION_CLOSED_MESSAGE.to_string()),
        Err(_) => return Ok(None),
    };
    match message {
        Message::Text(text) => parse_server_event(text.as_ref()).map(Some),
        Message::Ping(_) | Message::Pong(_) | Message::Frame(_) | Message::Binary(_) => Ok(None),
        Message::Close(_) => Err(ALIYUN_CONNECTION_CLOSED_MESSAGE.to_string()),
    }
}

async fn await_connect<F, T, E>(
    connect_future: F,
    timeout: Duration,
    timeout_message: &str,
) -> Result<T, String>
where
    F: Future<Output = Result<T, E>>,
    E: std::fmt::Display,
{
    tokio::time::timeout(timeout, connect_future)
        .await
        .map_err(|_| timeout_message.to_string())?
        .map_err(|err| friendly_connection_error(&err.to_string()))
}

fn parse_server_event(raw: &str) -> Result<AliyunServerEvent, String> {
    let value: Value =
        serde_json::from_str(raw).map_err(|err| format!("解析阿里云 ASR 响应失败: {}", err))?;
    let event = value
        .pointer("/header/event")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match event {
        "task-started" => Ok(AliyunServerEvent::TaskStarted),
        "result-generated" => {
            let sentence = value
                .pointer("/payload/output/sentence")
                .ok_or_else(|| "阿里云 ASR 响应缺少 sentence。".to_string())?;
            let text = sentence
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            let sentence_end = sentence
                .get("sentence_end")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            Ok(AliyunServerEvent::ResultGenerated { text, sentence_end })
        }
        "task-finished" => Ok(AliyunServerEvent::TaskFinished),
        "task-failed" => Ok(AliyunServerEvent::TaskFailed {
            error_code: value
                .pointer("/header/error_code")
                .and_then(Value::as_str)
                .unwrap_or("UNKNOWN")
                .to_string(),
            error_message: value
                .pointer("/header/error_message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        }),
        _ => Ok(AliyunServerEvent::Unknown(event.to_string())),
    }
}

fn friendly_connection_error(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    if lower.contains("401")
        || lower.contains("403")
        || lower.contains("unauthorized")
        || lower.contains("forbidden")
    {
        "阿里云 ASR 认证失败，请检查 API Key、Workspace ID、模型和服务权限。".to_string()
    } else if lower.contains("dns")
        || lower.contains("resolve")
        || lower.contains("timeout")
        || lower.contains("timed out")
        || lower.contains("connection")
        || lower.contains("connect")
        || lower.contains("proxy")
        || lower.contains("tls")
    {
        "无法连接阿里云 ASR 服务，请检查网络、代理或防火墙设置。".to_string()
    } else {
        "连接阿里云 ASR 失败，请检查网络、代理或服务状态后重试。".to_string()
    }
}

fn friendly_task_failed_error(error_code: &str, error_message: &str) -> String {
    let lower_code = error_code.to_ascii_lowercase();
    let lower_message = error_message.to_ascii_lowercase();
    if lower_code.contains("auth")
        || lower_code.contains("permission")
        || lower_message.contains("unauthorized")
        || lower_message.contains("forbidden")
        || lower_message.contains("api key")
        || lower_message.contains("workspace")
    {
        return "阿里云 ASR 认证失败，请检查 API Key、Workspace ID、模型和服务权限。".to_string();
    }
    // 自由格式的服务端错误可能包含请求内容，只允许已知错误类别进入日志和提示。
    match error_code {
        "CLIENT_ERROR" | "SERVER_ERROR" | "InvalidParameter" | "Throttling" | "RequestTimeout" => {
            format!("阿里云 ASR 服务返回错误 {error_code}。请稍后重试，或检查阿里云控制台配置。")
        }
        _ => "阿里云 ASR 请求失败，请稍后重试，或检查阿里云控制台配置。".to_string(),
    }
}

fn normalize_live_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn cap_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

fn silent_test_audio(config: &AppConfig) -> Vec<u8> {
    let bytes_per_second =
        audio::ASR_OUTPUT_SAMPLE_RATE as usize * audio::ASR_OUTPUT_CHANNELS as usize * 2;
    let requested = bytes_per_second
        .saturating_mul(audio::effective_asr_segment_ms(config.audio.segment_ms) as usize)
        / 1000;
    vec![0; requested.clamp(3_200, 32_000)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppConfig, ASR_PROVIDER_ALIYUN_FUN};

    fn configured_aliyun() -> AppConfig {
        let mut config = AppConfig::default();
        config.asr.provider = ASR_PROVIDER_ALIYUN_FUN.to_string();
        config.aliyun_asr.api_key = "sk-test-secret".to_string();
        config.aliyun_asr.workspace_id = "workspace-a".to_string();
        config
    }

    #[test]
    fn websocket_url_uses_workspace_and_region_or_custom_url() {
        let mut config = configured_aliyun();
        assert_eq!(
            build_websocket_url(&config),
            "wss://workspace-a.cn-beijing.maas.aliyuncs.com/api-ws/v1/inference"
        );

        config.aliyun_asr.region = "ap-southeast-1".to_string();
        assert_eq!(
            build_websocket_url(&config),
            "wss://workspace-a.ap-southeast-1.maas.aliyuncs.com/api-ws/v1/inference"
        );

        config.aliyun_asr.websocket_url = "wss://custom.example/asr".to_string();
        assert_eq!(build_websocket_url(&config), "wss://custom.example/asr");
    }

    #[test]
    fn run_task_payload_has_required_shape_and_no_secret() {
        let mut config = configured_aliyun();
        config.aliyun_asr.language_hint = "zh".to_string();
        config.aliyun_asr.vocabulary_id = "vocab-1".to_string();
        config.context.hotwords = vec!["VoxType".to_string()];
        let context = build_context_payload(&config, Some("settings panel"));
        let payload = build_run_task_payload("task-id", &config, context);
        let serialized = serde_json::to_string(&payload).unwrap();

        assert_eq!(payload["header"]["action"], "run-task");
        assert_eq!(payload["header"]["streaming"], "duplex");
        assert_eq!(payload["payload"]["task_group"], "audio");
        assert_eq!(payload["payload"]["task"], "asr");
        assert_eq!(payload["payload"]["function"], "recognition");
        assert_eq!(payload["payload"]["model"], "fun-asr-realtime");
        assert_eq!(payload["payload"]["parameters"]["format"], "pcm");
        assert_eq!(
            payload["payload"]["parameters"]["sample_rate"],
            audio::ASR_OUTPUT_SAMPLE_RATE
        );
        assert_eq!(payload["payload"]["parameters"]["language_hints"][0], "zh");
        assert_eq!(payload["payload"]["parameters"]["vocabulary_id"], "vocab-1");
        assert!(!serialized.contains("sk-test-secret"));
    }

    #[test]
    fn context_payload_is_capped_to_documented_limits() {
        let mut config = configured_aliyun();
        config.context.hotwords = (0..100).map(|index| format!("term-{index}")).collect();
        config.context.enable_recent_context = true;
        config.context.recent_context = vec![
            crate::config::TextContext {
                text: "recent one".repeat(80),
            },
            crate::config::TextContext {
                text: "recent two".repeat(80),
            },
        ];
        config.context.prompt_context = vec![
            crate::config::TextContext {
                text: "prompt one".repeat(80),
            },
            crate::config::TextContext {
                text: "prompt two".repeat(80),
            },
        ];
        let screen = "screen ocr ".repeat(80);

        let context = build_context_payload(&config, Some(&screen));

        assert!(context.len() <= CONTEXT_MESSAGE_LIMIT);
        for item in context {
            let text = item["content"][0]["text"].as_str().unwrap();
            assert!(text.chars().count() <= CONTEXT_MESSAGE_MAX_CHARS);
            assert_eq!(item["role"], "user");
            assert_eq!(item["content"][0]["type"], "input_text");
        }
    }

    #[test]
    fn intermediate_text_is_display_only_until_task_finished() {
        let mut gate = AliyunFinalGate::default();
        assert_eq!(
            gate.apply(parse_server_event(r#"{"header":{"event":"task-started"}}"#).unwrap()),
            Some(ProviderSurfaceEvent::Started)
        );

        let partial = r#"{
            "header": {"event": "result-generated"},
            "payload": {"output": {"sentence": {"text": "中间字幕", "sentence_end": false}}}
        }"#;
        assert_eq!(
            gate.apply(parse_server_event(partial).unwrap()),
            Some(ProviderSurfaceEvent::PartialText("中间字幕".to_string()))
        );
        assert_eq!(gate.final_text().unwrap(), None);

        let stable = r#"{
            "header": {"event": "result-generated"},
            "payload": {"output": {"sentence": {"text": "最终文本", "sentence_end": true}}}
        }"#;
        assert_eq!(
            gate.apply(parse_server_event(stable).unwrap()),
            Some(ProviderSurfaceEvent::StableText("最终文本".to_string()))
        );
        assert_eq!(gate.final_text().unwrap(), None);

        assert_eq!(
            gate.apply(parse_server_event(r#"{"header":{"event":"task-finished"}}"#).unwrap()),
            Some(ProviderSurfaceEvent::Finished)
        );
        assert_eq!(gate.final_text().unwrap(), Some("最终文本".to_string()));
    }

    #[test]
    fn live_caption_accumulates_confirmed_sentences_with_current_partial() {
        let mut gate = AliyunFinalGate::default();

        assert_eq!(
            gate.apply(AliyunServerEvent::ResultGenerated {
                text: "第一句已经确认。".to_string(),
                sentence_end: true,
            }),
            Some(ProviderSurfaceEvent::StableText(
                "第一句已经确认。".to_string()
            ))
        );
        assert_eq!(
            gate.apply(AliyunServerEvent::ResultGenerated {
                text: "第二句正在识别".to_string(),
                sentence_end: false,
            }),
            Some(ProviderSurfaceEvent::PartialText(
                "第一句已经确认。第二句正在识别".to_string()
            ))
        );
        assert_eq!(gate.final_text().unwrap(), None);

        assert_eq!(
            gate.apply(AliyunServerEvent::ResultGenerated {
                text: "第二句已经完成。".to_string(),
                sentence_end: true,
            }),
            Some(ProviderSurfaceEvent::StableText(
                "第一句已经确认。第二句已经完成。".to_string()
            ))
        );
        assert_eq!(gate.final_text().unwrap(), None);

        assert_eq!(
            gate.apply(AliyunServerEvent::TaskFinished),
            Some(ProviderSurfaceEvent::Finished)
        );
        assert_eq!(
            gate.final_text().unwrap(),
            Some("第一句已经确认。第二句已经完成。".to_string())
        );
    }

    #[test]
    fn activity_detection_only_counts_effective_text_events() {
        let mut gate = AliyunFinalGate::default();
        let mut last_feedback_text = String::new();
        let started = gate
            .apply(parse_server_event(r#"{"header":{"event":"task-started"}}"#).unwrap())
            .unwrap();
        assert!(!provider_surface_event_has_activity(
            &started,
            &gate,
            &mut last_feedback_text
        ));

        let empty = r#"{
            "header": {"event": "result-generated"},
            "payload": {"output": {"sentence": {"text": "   ", "sentence_end": false}}}
        }"#;
        assert_eq!(gate.apply(parse_server_event(empty).unwrap()), None);

        let partial = r#"{
            "header": {"event": "result-generated"},
            "payload": {"output": {"sentence": {"text": "中间字幕", "sentence_end": false}}}
        }"#;
        let partial_event = gate.apply(parse_server_event(partial).unwrap()).unwrap();
        assert!(provider_surface_event_has_activity(
            &partial_event,
            &gate,
            &mut last_feedback_text
        ));
        // 静音期间重复回传相同中间文本不应重置 30s 无反馈计时器。
        assert!(!provider_surface_event_has_activity(
            &partial_event,
            &gate,
            &mut last_feedback_text
        ));

        let finished_without_final = ProviderSurfaceEvent::Finished;
        let empty_gate = AliyunFinalGate::default();
        assert!(!provider_surface_event_has_activity(
            &finished_without_final,
            &empty_gate,
            &mut last_feedback_text
        ));

        // 即使稳定分句文本与前一条中间文本相同，sentence_end=true 仍属于有效进展。
        let stable_same_text = r#"{
            "header": {"event": "result-generated"},
            "payload": {"output": {"sentence": {"text": "中间字幕", "sentence_end": true}}}
        }"#;
        let stable_event = gate
            .apply(parse_server_event(stable_same_text).unwrap())
            .unwrap();
        assert!(provider_surface_event_has_activity(
            &stable_event,
            &gate,
            &mut last_feedback_text
        ));
        let finished = gate
            .apply(parse_server_event(r#"{"header":{"event":"task-finished"}}"#).unwrap())
            .unwrap();
        assert!(provider_surface_event_has_activity(
            &finished,
            &gate,
            &mut last_feedback_text
        ));
    }

    #[test]
    fn task_failed_maps_to_error_without_raw_payload_or_secret() {
        let mut gate = AliyunFinalGate::default();
        let failed = r#"{
            "header": {
                "event": "task-failed",
                "error_code": "CLIENT_ERROR",
                "error_message": "request timeout for sk-test-secret after 23 seconds with verbose diagnostic body that should be shortened"
            },
            "payload": {"debug": "large internal body"}
        }"#;
        let surface = gate.apply(parse_server_event(failed).unwrap());
        let Some(ProviderSurfaceEvent::Failed(surface_error)) = surface else {
            panic!("task-failed should immediately surface an error event");
        };
        let error = gate.final_text().unwrap_err();
        assert_eq!(surface_error, error);
        assert!(error.contains("CLIENT_ERROR"));
        assert!(!error.contains("large internal body"));
        assert!(!error.contains("debug"));
        assert!(!error.contains("sk-test-secret"));
        assert!(!error.contains("verbose diagnostic body"));
    }

    #[test]
    fn task_failed_does_not_echo_unknown_codes_or_free_text() {
        let error = friendly_task_failed_error("custom_code_private", "模拟语音内容");
        assert!(!error.contains("custom_code_private"));
        assert!(!error.contains("模拟语音内容"));
        let auth = friendly_task_failed_error("CLIENT_ERROR", "forbidden: 模拟敏感信息");
        assert!(auth.contains("认证失败"));
        assert!(!auth.contains("模拟敏感信息"));
    }

    #[test]
    fn finish_task_follows_immediately_after_last_audio_chunk() {
        assert!(should_send_finish_task_after_chunk(true, true));
        assert!(!should_send_finish_task_after_chunk(true, false));
        assert!(!should_send_finish_task_after_chunk(false, true));
        assert!(!should_send_finish_task_after_chunk(false, false));
    }

    #[test]
    fn generic_aliyun_connection_error_avoids_auth_false_positive() {
        let err = friendly_connection_error("HTTP error: 503 Service Unavailable");
        assert!(err.contains("连接阿里云 ASR 失败"));
        assert!(!err.contains("认证"));
    }

    #[test]
    fn audio_pacer_uses_documented_packet_bounds_and_shared_pacing() {
        assert_eq!(
            AudioSendPacer::interval_for_audio_bytes(3_200),
            Duration::from_millis(audio::ASR_MIN_SEGMENT_MS)
        );
        assert_eq!(
            AudioSendPacer::interval_for_audio_bytes(6_400),
            Duration::from_millis(audio::ASR_MAX_SEGMENT_MS)
        );
        assert_eq!(send_pace_for_queue(false, 1), asr_ws::SendPace::Realtime);
        assert_eq!(send_pace_for_queue(false, 2), asr_ws::SendPace::CatchUp);
        assert_eq!(send_pace_for_queue(true, 0), asr_ws::SendPace::TailFlush);
    }

    #[test]
    fn wait_for_task_started_exits_early_when_generation_becomes_stale() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let mut pending_stream = futures_util::stream::pending::<Result<Message, WsError>>();

        let err = runtime
            .block_on(wait_for_task_started(
                &mut pending_stream,
                Duration::from_secs(5),
                || false,
            ))
            .unwrap_err();

        assert_eq!(err, "ASR session expired.");
    }

    #[test]
    fn aliyun_context_payload_dedupes_repeated_screen_ocr_lines() {
        let config = AppConfig::default();
        let ocr = "VoxType\n  VoxType  \n\nCargo.toml\nVoxType\nmain.rs";
        let context = build_context_payload(&config, Some(ocr));
        assert_eq!(context.len(), 1);
        let text = context[0]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("VoxType\nCargo.toml\nmain.rs"));
        assert_eq!(text.matches("VoxType").count(), 1);
    }
}
