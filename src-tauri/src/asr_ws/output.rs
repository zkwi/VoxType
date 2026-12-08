use crate::config::AppConfig;
use crate::session::{SessionController, SessionPhase};
use crate::{app_log, config, hotword_history, overlay, stats, text_output};
use serde::Serialize;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub(super) const ATTENTION_OVERLAY_HOLD: Duration = Duration::from_millis(1_800);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PostPasteSideEffectsConfig {
    pub(super) remember_recent_context: bool,
    pub(super) append_hotword_history: bool,
}

impl PostPasteSideEffectsConfig {
    pub(super) fn from_app_config(config: &AppConfig) -> Self {
        Self {
            remember_recent_context: config.context.enable_recent_context,
            append_hotword_history: config.auto_hotwords.enabled,
        }
    }
}

#[derive(Clone, Serialize)]
pub struct AsrFinalText {
    pub generation: u64,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery_text: Option<String>,
    pub error: Option<String>,
    pub error_code: Option<String>,
    pub warning: Option<String>,
    pub warning_code: Option<String>,
}

impl std::fmt::Debug for AsrFinalText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AsrFinalText")
            .field("generation", &self.generation)
            .field("text_chars", &self.text.chars().count())
            .field("raw_text", &self.raw_text.as_ref().map(|_| "<redacted>"))
            .field(
                "recovery_text",
                &self.recovery_text.as_ref().map(|_| "<redacted>"),
            )
            .field("error", &self.error)
            .field("error_code", &self.error_code)
            .field("warning", &self.warning)
            .field("warning_code", &self.warning_code)
            .finish()
    }
}

fn run_optional_transcript_hooks(
    side_effects: PostPasteSideEffectsConfig,
    remember_recent: impl FnOnce() -> Result<(), String>,
    append_hotwords: impl FnOnce() -> Result<(), String>,
) {
    if side_effects.remember_recent_context {
        if let Err(err) = remember_recent() {
            app_log::warn(format!("写入 recent context 失败: {}", err));
        }
    }
    if side_effects.append_hotword_history {
        if let Err(err) = append_hotwords() {
            app_log::warn(format!("写入自动热词历史失败: {}", err));
        }
    }
}

pub(super) fn record_successful_transcript_side_effects(
    app: &AppHandle,
    side_effects: PostPasteSideEffectsConfig,
    text: &str,
    duration: f64,
) {
    run_optional_transcript_hooks(
        side_effects,
        || config::remember_recent_context(text),
        || hotword_history::append_transcript(text),
    );
    if let Err(err) = stats::append_event(text, duration) {
        app_log::warn(err);
    } else if let Err(err) =
        app.emit_to("main", "usage-stats-updated", stats::load_stats_snapshot())
    {
        app_log::warn(format!("刷新统计事件发送失败: {}", err));
    }
}

pub(super) fn finish_output_sent_session(
    session: &SessionController,
    generation: u64,
    app: Option<&AppHandle>,
) -> bool {
    session
        .finish_generation(
            generation,
            app,
            SessionPhase::Succeeded,
            "Transcript output completed.",
            None,
        )
        .is_some()
}

pub(super) fn emit_successful_final_text(
    app: &AppHandle,
    session: &SessionController,
    preview_revision: u64,
    payload: AsrFinalText,
) {
    let event_app = app.clone();
    let session = session.clone();
    let _ = app.run_on_main_thread(move || {
        if preview_revision == crate::main_window::preview_revision() {
            session.with_current_generation(payload.generation, || {
                let _ = event_app.emit_to("main", "asr-final-text", payload);
            });
        }
    });
}

pub(super) fn should_hold_overlay_for_output_warning(
    warning: Option<&str>,
    warning_code: Option<&str>,
) -> bool {
    warning.is_some() && !text_output::is_quiet_output_warning_code(warning_code)
}

pub(super) fn emit_output_warning(
    app: &AppHandle,
    session: &SessionController,
    generation: u64,
    warning: &str,
    warning_code: Option<&str>,
) {
    session.with_current_generation(generation, || {
        let _ = app.emit_to(
            "main",
            "asr-output-warning",
            serde_json::json!({ "generation": generation, "warning": warning, "warning_code": warning_code }),
        );
    });
}

pub(super) fn handle_empty_transcript(
    app: &AppHandle,
    session: &SessionController,
    generation: u64,
) {
    app_log::info("ASR session finished: empty transcript");
    if session
        .finish_generation(
            generation,
            Some(app),
            SessionPhase::Failed,
            overlay::EMPTY_TRANSCRIPT_TEXT,
            Some("EMPTY_TRANSCRIPT"),
        )
        .is_none()
    {
        return;
    }
    if session.with_current_generation(generation, || {
        overlay::update_status(app, "empty", overlay::EMPTY_TRANSCRIPT_TEXT);
        let _ = app.emit_to(
            "main",
            "asr-final-text",
            AsrFinalText {
                generation,
                text: String::new(),
                raw_text: None,
                recovery_text: None,
                error: Some(overlay::EMPTY_TRANSCRIPT_TEXT.to_string()),
                error_code: Some("EMPTY_TRANSCRIPT".to_string()),
                warning: None,
                warning_code: None,
            },
        );
    }) {
        thread::sleep(ATTENTION_OVERLAY_HOLD);
        overlay::run_for_generation(app, session, generation, overlay::hide);
    }
}

fn overlay_error_payload<'a>(error_code: &'a str, error: &str) -> (&'a str, String) {
    let code = error_code.trim();
    if code == "PASTE_FAILED" {
        ("paste_failed", overlay::PASTE_FAILED_TEXT.to_string())
    } else {
        (code, format!("识别失败: {}", error))
    }
}

pub(super) fn emit_error(
    app: &AppHandle,
    session: &SessionController,
    generation: u64,
    error_code: &str,
    error: String,
) {
    emit_error_with_recovery(app, session, generation, error_code, error, None);
}

pub(super) fn emit_error_with_recovery(
    app: &AppHandle,
    session: &SessionController,
    generation: u64,
    error_code: &str,
    error: String,
    recovery_text: Option<String>,
) {
    app_log::warn(&error);
    let (status_code, message) = overlay_error_payload(error_code, &error);
    if session.with_current_generation(generation, || {
        if status_code.is_empty() {
            overlay::update_text(app, message);
        } else {
            overlay::update_status(app, status_code, &message);
        }
        let _ = app.emit_to(
            "main",
            "asr-final-text",
            AsrFinalText {
                generation,
                text: String::new(),
                raw_text: None,
                recovery_text: recovery_text.filter(|text| !text.trim().is_empty()),
                error: Some(error),
                error_code: Some(error_code.to_string()),
                warning: None,
                warning_code: None,
            },
        );
    }) {
        thread::sleep(ATTENTION_OVERLAY_HOLD);
        overlay::run_for_generation(app, session, generation, overlay::hide);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        finish_output_sent_session, overlay_error_payload, run_optional_transcript_hooks,
        should_hold_overlay_for_output_warning, PostPasteSideEffectsConfig,
    };
    use crate::config::AppConfig;
    use crate::overlay;
    use crate::text_output::WARNING_CLIPBOARD_PARTIAL_RESTORE;

    #[test]
    fn holds_overlay_only_for_visible_output_warnings() {
        assert!(!should_hold_overlay_for_output_warning(None, None));
        assert!(!should_hold_overlay_for_output_warning(
            Some("quiet"),
            Some(WARNING_CLIPBOARD_PARTIAL_RESTORE),
        ));
        assert!(should_hold_overlay_for_output_warning(
            Some("visible"),
            Some("CLIPBOARD_RESTORE_FAILED"),
        ));
    }

    #[test]
    fn output_sent_finishes_pasting_before_clipboard_cleanup() {
        let session = crate::session::SessionController::default();
        assert!(session
            .set_phase_for_generation(
                0,
                None,
                crate::session::SessionPhase::Pasting,
                "Pasting.",
                None
            )
            .is_some());

        assert!(finish_output_sent_session(&session, 0, None));

        let state = session.current_state();
        assert!(!state.recording);
        assert_eq!(state.phase, crate::session::SessionPhase::Succeeded);
    }

    #[test]
    fn post_paste_hooks_short_circuit_when_features_are_disabled() {
        let default_config = AppConfig::default();
        let flags = PostPasteSideEffectsConfig::from_app_config(&default_config);
        assert!(!flags.remember_recent_context);
        assert!(!flags.append_hotword_history);

        let mut recent_called = false;
        let mut hotword_called = false;
        run_optional_transcript_hooks(
            flags,
            || {
                recent_called = true;
                Ok(())
            },
            || {
                hotword_called = true;
                Ok(())
            },
        );
        assert!(!recent_called);
        assert!(!hotword_called);

        let mut enabled_config = AppConfig::default();
        enabled_config.context.enable_recent_context = true;
        enabled_config.auto_hotwords.enabled = true;
        let enabled_flags = PostPasteSideEffectsConfig::from_app_config(&enabled_config);
        run_optional_transcript_hooks(
            enabled_flags,
            || {
                recent_called = true;
                Ok(())
            },
            || {
                hotword_called = true;
                Ok(())
            },
        );
        assert!(recent_called);
        assert!(hotword_called);
    }

    #[test]
    fn overlay_error_payload_preserves_error_code_for_localization() {
        let (code, fallback) = overlay_error_payload("PASTE_FAILED", "ignored");
        assert_eq!(code, "paste_failed");
        assert_eq!(fallback, overlay::PASTE_FAILED_TEXT);

        let (code, fallback) = overlay_error_payload("ASR_CONNECT_TIMEOUT", "连接语音服务超时。");
        assert_eq!(code, "ASR_CONNECT_TIMEOUT");
        assert_eq!(fallback, "识别失败: 连接语音服务超时。");

        let (code, fallback) = overlay_error_payload("  ", "未知错误");
        assert_eq!(code, "");
        assert_eq!(fallback, "识别失败: 未知错误");
    }

    #[test]
    fn asr_final_text_skips_absent_recovery_text_and_redacts_debug() {
        let without_recovery = super::AsrFinalText {
            generation: 1,
            text: "完成文本".to_string(),
            raw_text: None,
            recovery_text: None,
            error: None,
            error_code: None,
            warning: None,
            warning_code: None,
        };
        let json_without = serde_json::to_value(&without_recovery).unwrap();
        assert!(json_without.get("recovery_text").is_none());

        let with_recovery = super::AsrFinalText {
            generation: 2,
            text: String::new(),
            raw_text: None,
            recovery_text: Some("剪贴板失败时的待恢复文本".to_string()),
            error: Some("打开剪贴板失败".to_string()),
            error_code: Some("CLIPBOARD_WRITE_FAILED".to_string()),
            warning: None,
            warning_code: None,
        };
        let json_with = serde_json::to_value(&with_recovery).unwrap();
        assert_eq!(json_with["recovery_text"], "剪贴板失败时的待恢复文本");
        let debug_text = format!("{with_recovery:?}");
        assert!(!debug_text.contains("剪贴板失败时的待恢复文本"));
        assert!(debug_text.contains("<redacted>"));
    }
}
