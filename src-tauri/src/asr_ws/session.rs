use super::audio_stream::{websocket_response_poll_timeout, AsrAudioQueue, AudioSendPacer};
use super::connection::await_asr_connect;
use super::errors::{friendly_asr_service_error, is_success_code, ASR_FINAL_TIMEOUT_MESSAGE};
use super::final_text::{
    missing_final_result_error, select_final_output_text, should_finish_final_packet_settle,
    should_timeout_waiting_final, upsert_definite_segment,
};
use super::partial_text::{
    emit_partial_text, normalize_live_text, LiveCaptionBuffer, PartialTextLimiter,
};
use crate::screen_context::PendingScreenContext;
use crate::session::{SessionController, SessionPhase};
use crate::{app_log, asr, asr_activity::AsrActivityReporter, config::AppConfig, protocol};
use futures_util::{Sink, SinkExt, StreamExt};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::AppHandle;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue};
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

const RESPONSE_POLL_TIMEOUT: Duration = Duration::from_millis(20);
const ASR_CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
pub(crate) const WS_SEND_TIMEOUT: Duration = Duration::from_secs(8);
const WS_CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

pub(crate) async fn send_ws_message_with_timeout<S>(
    websocket: &mut S,
    message: Message,
    timeout: Duration,
    action: &str,
) -> Result<(), String>
where
    S: Sink<Message, Error = WsError> + Unpin,
{
    tokio::time::timeout(timeout, websocket.send(message))
        .await
        .map_err(|_| format!("{}超时，请检查网络连接后重试。", action))?
        .map_err(|err| format!("{}失败: {}", action, err))
}

pub(crate) async fn close_websocket_quietly<S>(websocket: &mut S)
where
    S: Sink<Message, Error = WsError> + Unpin,
{
    let _ = tokio::time::timeout(WS_CLOSE_TIMEOUT, websocket.close()).await;
}

pub(crate) async fn abort_if_stale_generation<S>(
    session: &SessionController,
    generation: u64,
    websocket: &mut S,
    provider_label: &str,
) -> Result<(), String>
where
    S: Sink<Message, Error = WsError> + Unpin,
{
    if session.is_current_generation(generation) {
        return Ok(());
    }
    close_websocket_quietly(websocket).await;
    app_log::info(format!(
        "ASR 会话已过期，提前关闭 {} WebSocket: generation={}",
        provider_label, generation
    ));
    Err("ASR session expired.".to_string())
}

pub(crate) async fn run_doubao_websocket_session(
    config: AppConfig,
    audio_rx: Receiver<Vec<u8>>,
    app: AppHandle,
    session: SessionController,
    generation: u64,
    screen_context: Arc<PendingScreenContext>,
    activity: AsrActivityReporter,
) -> Result<String, String> {
    let remove_trailing_period = config.typing.remove_trailing_period;
    let mut request = asr::effective_ws_url(&config)
        .as_str()
        .into_client_request()
        .map_err(|err| format!("创建 ASR WebSocket 请求失败: {}", err))?;
    for (name, value) in asr::build_headers(&config) {
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|err| format!("ASR header 名称无效: {}", err))?;
        let value =
            HeaderValue::from_str(&value).map_err(|err| format!("ASR header 值无效: {}", err))?;
        request.headers_mut().insert(name, value);
    }

    // 握手不依赖屏幕 OCR，只有首包 payload 依赖；两者并行可省掉一次串行等待。
    // 在握手完成当下即记录纯建连耗时，便于与 OCR 等待耗时区分观察。
    let connect_started = Instant::now();
    let connect_future = async {
        let result = await_asr_connect(connect_async(request), ASR_CONNECT_TIMEOUT).await;
        if let Ok((_, ref handshake)) = result {
            let elapsed_ms = connect_started.elapsed().as_millis();
            if let Some(log_id) = handshake
                .headers()
                .get("x-tt-logid")
                .and_then(|value| value.to_str().ok())
            {
                app_log::info(format!(
                    "ASR WebSocket 已连接: elapsed_ms={}, logid={}",
                    elapsed_ms, log_id
                ));
            } else {
                app_log::info(format!("ASR WebSocket 已连接: elapsed_ms={}", elapsed_ms));
            }
        }
        result
    };
    let (connect_result, screen_context_text) =
        futures_util::future::join(connect_future, screen_context.resolve()).await;
    let (mut websocket, _handshake) = connect_result?;
    abort_if_stale_generation(&session, generation, &mut websocket, "豆包").await?;
    let payload = asr::build_request_payload(
        &config,
        asr::build_context_payload(&config, screen_context_text.as_deref()),
    );
    send_ws_message_with_timeout(
        &mut websocket,
        Message::Binary(protocol::build_full_request(&payload, 1)?.into()),
        WS_SEND_TIMEOUT,
        "发送 ASR 首包",
    )
    .await?;
    app_log::info("ASR 首包已发送");

    let mut seq = 2;
    let mut audio_pacer = AudioSendPacer::new();
    // 只在开头补很短静音；结束依赖停录尾音等待和 flush，不再额外补静音。
    let mut pending_audio = AsrAudioQueue::new(&config);
    let mut audio_input_closed = false;
    let mut end_packet_pending = false;
    let mut audio_finished = false;
    let mut final_wait_started: Option<Instant> = None;
    let final_timeout =
        Duration::from_secs_f64(config.request.final_result_timeout_seconds.max(0.5));
    let mut display_text = String::new();
    let mut last_final_candidate = String::new();
    let mut final_packet_text: Option<String> = None;
    let mut definitive_segments = Vec::new();
    let mut partial_limiter = PartialTextLimiter::new();
    let mut live_caption = LiveCaptionBuffer::new();
    let mut connection_closed_before_final = false;
    let mut final_packet_settle_started: Option<Instant> = None;

    loop {
        abort_if_stale_generation(&session, generation, &mut websocket, "豆包").await?;

        if !audio_finished {
            if !audio_input_closed {
                loop {
                    match audio_rx.try_recv() {
                        Ok(chunk) => pending_audio.push_real_audio(chunk),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            audio_input_closed = true;
                            pending_audio.close_input();
                            audio_pacer.clamp_for_tail_flush();
                            end_packet_pending = true;
                            break;
                        }
                    }
                }
            }

            if audio_pacer.ready_to_send() {
                if let Some(chunk) = pending_audio.pop_front() {
                    let is_last_audio_chunk = end_packet_pending && pending_audio.is_empty();
                    send_ws_message_with_timeout(
                        &mut websocket,
                        Message::Binary(
                            protocol::build_audio_request(seq, &chunk, is_last_audio_chunk)?.into(),
                        ),
                        WS_SEND_TIMEOUT,
                        "发送 ASR 音频包",
                    )
                    .await?;
                    if is_last_audio_chunk {
                        audio_finished = true;
                        end_packet_pending = false;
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
                        app_log::info("ASR 最后一包音频已发送");
                    } else {
                        audio_pacer.mark_sent_bytes(chunk.len(), pending_audio.send_pace());
                    }
                    seq += 1;
                } else if end_packet_pending {
                    send_ws_message_with_timeout(
                        &mut websocket,
                        Message::Binary(protocol::build_audio_request(seq, &[], true)?.into()),
                        WS_SEND_TIMEOUT,
                        "发送 ASR 结束包",
                    )
                    .await?;
                    audio_finished = true;
                    end_packet_pending = false;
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
                    app_log::info("ASR 音频结束包已发送");
                }
            }
        }

        let response_poll_timeout =
            websocket_response_poll_timeout(audio_finished, &audio_pacer, RESPONSE_POLL_TIMEOUT);
        match tokio::time::timeout(response_poll_timeout, websocket.next()).await {
            Ok(Some(Ok(Message::Binary(data)))) => {
                abort_if_stale_generation(&session, generation, &mut websocket, "豆包").await?;
                let parsed = protocol::parse_response(&data)?;
                if !is_success_code(parsed.code) {
                    app_log::warn(format!(
                        "豆包 ASR 服务端返回错误: code={}, summary={}",
                        parsed.code,
                        summarize_service_error_payload(parsed.payload_msg.as_ref())
                    ));
                    return Err(friendly_asr_service_error(parsed.code));
                }
                let packet_text =
                    normalize_live_text(&asr::extract_display_text(parsed.payload_msg.as_ref()));
                let final_packet_candidate =
                    normalize_live_text(&asr::extract_final_text(parsed.payload_msg.as_ref()));
                let settling_after_final = final_packet_settle_started.is_some();
                let live_packet_text_seen = !packet_text.is_empty();
                let display_changed = has_changed_non_empty_text(&packet_text, &display_text);
                let mut definite_feedback_seen = false;
                if display_changed {
                    display_text = packet_text.clone();
                    if let Some(caption) = live_caption.update(&display_text) {
                        if let Some(text) = partial_limiter.emit_or_defer(&caption) {
                            emit_partial_text(&app, &text);
                        }
                    }
                }
                let final_changed =
                    has_changed_non_empty_text(&final_packet_candidate, &last_final_candidate);
                if final_changed {
                    last_final_candidate = final_packet_candidate.clone();
                }
                let mut final_update_seen = false;
                for segment in asr::extract_definite_segments(parsed.payload_msg.as_ref()) {
                    let segment_has_text = !segment.text.trim().is_empty();
                    if upsert_definite_segment(&mut definitive_segments, segment) {
                        if segment_has_text {
                            definite_feedback_seen = true;
                        }
                        final_update_seen = true;
                        definitive_segments.sort_by_key(|item| (item.start_time, item.end_time));
                        let text = definitive_segments
                            .iter()
                            .map(|item| item.text.as_str())
                            .collect::<Vec<_>>()
                            .join("");
                        if !live_packet_text_seen && !text.trim().is_empty() {
                            let normalized =
                                asr::normalize_final_text(&text, remove_trailing_period);
                            if let Some(caption) = live_caption.update(&normalized) {
                                if let Some(text) = partial_limiter.emit_or_defer(&caption) {
                                    emit_partial_text(&app, &text);
                                }
                            }
                        }
                    }
                }
                if settling_after_final {
                    if !final_packet_candidate.is_empty() {
                        final_packet_text = Some(final_packet_candidate.clone());
                        final_update_seen = true;
                    }
                    if final_update_seen {
                        final_packet_settle_started = Some(Instant::now());
                    }
                }
                let effective_feedback_seen = doubao_packet_has_effective_feedback(
                    display_changed,
                    final_changed,
                    definite_feedback_seen,
                );
                if parsed.is_last_package
                    && update_final_packet_text(&mut final_packet_text, final_packet_candidate)
                {
                    final_packet_settle_started = Some(Instant::now());
                }
                if effective_feedback_seen {
                    activity.mark_feedback();
                }
            }
            Ok(Some(Ok(Message::Close(_)))) => {
                connection_closed_before_final = final_packet_text.is_none();
                break;
            }
            Ok(Some(Ok(_))) | Err(_) => {}
            Ok(Some(Err(err))) => return Err(format!("豆包 ASR 连接已中断: {}", err)),
            Ok(None) => {
                connection_closed_before_final = final_packet_text.is_none();
                break;
            }
        }
        abort_if_stale_generation(&session, generation, &mut websocket, "豆包").await?;
        if let Some(text) = partial_limiter.emit_pending_if_ready() {
            emit_partial_text(&app, &text);
        }

        if should_timeout_waiting_final(
            final_packet_text.is_some(),
            final_wait_started.map(|started| started.elapsed()),
            final_timeout,
        ) {
            close_websocket_quietly(&mut websocket).await;
            return Err(ASR_FINAL_TIMEOUT_MESSAGE.to_string());
        }
        if should_finish_final_packet_settle(
            final_packet_settle_started.map(|started| started.elapsed()),
        ) {
            break;
        }
    }

    if final_packet_text.is_none() {
        return Err(missing_final_result_error(connection_closed_before_final));
    }

    select_final_output_text(
        &definitive_segments,
        final_packet_text.as_deref(),
        &display_text,
        remove_trailing_period,
    )
}

/// 记录豆包最终包文本：首次收到最终包（即使为空，保持空识别失败态）或后续收到非空修正时更新；
/// 避免 settle 窗口内尾随的空 `is_last_package` 确认包覆盖此前已收到的非空最终文本，
/// 返回是否发生了有效更新（未更新时不重置 settle 计时器）。
fn update_final_packet_text(current: &mut Option<String>, incoming: String) -> bool {
    if current.is_none() || !incoming.trim().is_empty() {
        *current = Some(incoming);
        true
    } else {
        false
    }
}

fn has_changed_non_empty_text(next: &str, previous: &str) -> bool {
    !next.trim().is_empty() && next != previous
}

fn doubao_packet_has_effective_feedback(
    display_changed: bool,
    final_changed: bool,
    definite_feedback_seen: bool,
) -> bool {
    display_changed || final_changed || definite_feedback_seen
}

/// 仅提取豆包服务端错误包中的非正文元数据字段并脱敏，禁止输出识别正文、热词或密钥。
fn summarize_service_error_payload(payload_msg: Option<&serde_json::Value>) -> String {
    let Some(payload) = payload_msg else {
        return "none".to_string();
    };
    let raw = payload
        .get("error")
        .or_else(|| payload.get("message"))
        .or_else(|| payload.get("msg"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim();
    if raw.is_empty() {
        return "none".to_string();
    }
    let sanitized = raw
        .split_whitespace()
        .take(20)
        .map(|token| {
            let lower = token.to_ascii_lowercase();
            if lower.starts_with("sk-")
                || lower.contains("apikey")
                || lower.contains("api_key")
                || lower.contains("token=")
                || lower.contains("secret")
            {
                "[REDACTED]"
            } else {
                token
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    sanitized.chars().take(120).collect()
}

#[cfg(test)]
mod tests {
    use super::{
        abort_if_stale_generation, doubao_packet_has_effective_feedback,
        has_changed_non_empty_text, send_ws_message_with_timeout, summarize_service_error_payload,
        update_final_packet_text,
    };
    use crate::session::SessionController;
    use futures_util::Sink;
    use std::pin::Pin;
    use std::task::{Context, Poll};
    use std::time::Duration;
    use tokio_tungstenite::tungstenite::{Error as WsError, Message};

    struct MockWsSink {
        stall_send: bool,
        closed: bool,
        sent_count: usize,
    }

    impl Sink<Message> for MockWsSink {
        type Error = WsError;

        fn poll_ready(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Result<(), Self::Error>> {
            if self.stall_send {
                Poll::Pending
            } else {
                Poll::Ready(Ok(()))
            }
        }

        fn start_send(mut self: Pin<&mut Self>, _item: Message) -> Result<(), Self::Error> {
            self.sent_count += 1;
            Ok(())
        }

        fn poll_flush(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Result<(), Self::Error>> {
            if self.stall_send {
                Poll::Pending
            } else {
                Poll::Ready(Ok(()))
            }
        }

        fn poll_close(
            mut self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Result<(), Self::Error>> {
            self.closed = true;
            Poll::Ready(Ok(()))
        }
    }

    #[test]
    fn effective_feedback_requires_text_change_or_definite_update() {
        assert!(!has_changed_non_empty_text("", ""));
        assert!(!has_changed_non_empty_text("   ", ""));
        assert!(has_changed_non_empty_text("你好", ""));
        // 豆包 result_type=full 静音期间会持续回传相同文本，不应重置 30s 无反馈计时器。
        assert!(!has_changed_non_empty_text("你好", "你好"));
        assert!(!has_changed_non_empty_text("", "你好"));
        assert!(has_changed_non_empty_text("你好世界", "你好"));

        assert!(!doubao_packet_has_effective_feedback(false, false, false));
        assert!(doubao_packet_has_effective_feedback(true, false, false));
        assert!(doubao_packet_has_effective_feedback(false, true, false));
        assert!(doubao_packet_has_effective_feedback(false, false, true));
    }

    #[test]
    fn ws_send_timeout_fails_promptly_when_sink_stalls() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let mut sink = MockWsSink {
            stall_send: true,
            closed: false,
            sent_count: 0,
        };

        let err = runtime
            .block_on(send_ws_message_with_timeout(
                &mut sink,
                Message::Binary(vec![1, 2, 3].into()),
                Duration::from_millis(15),
                "发送 ASR 音频包",
            ))
            .unwrap_err();

        assert!(err.contains("发送 ASR 音频包超时"));
        assert_eq!(sink.sent_count, 0);
    }

    #[test]
    fn stale_generation_closes_websocket_and_exits_early() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let session = SessionController::default();
        let mut sink = MockWsSink {
            stall_send: false,
            closed: false,
            sent_count: 0,
        };

        // 当前 generation=0 应放行且不关闭连接。
        assert!(runtime
            .block_on(abort_if_stale_generation(&session, 0, &mut sink, "豆包"))
            .is_ok());
        assert!(!sink.closed);

        // 过期 generation 应主动关闭连接并提前返回过期错误。
        let err = runtime
            .block_on(abort_if_stale_generation(&session, 99, &mut sink, "豆包"))
            .unwrap_err();
        assert_eq!(err, "ASR session expired.");
        assert!(sink.closed);
    }

    #[test]
    fn service_error_payload_summary_redacts_secrets_and_ignores_transcript_fields() {
        let payload = serde_json::json!({
            "error": "invalid request with sk-live-secret and api_key=abc123",
            "result": { "text": "绝不能写入日志的识别正文" }
        });
        let summary = summarize_service_error_payload(Some(&payload));
        assert!(summary.contains("invalid request"));
        assert!(summary.contains("[REDACTED]"));
        assert!(!summary.contains("sk-live-secret"));
        assert!(!summary.contains("abc123"));
        assert!(!summary.contains("绝不能写入日志的识别正文"));

        let transcript_only = serde_json::json!({
            "result": { "text": "仅含正文不含错误字段" }
        });
        assert_eq!(
            summarize_service_error_payload(Some(&transcript_only)),
            "none"
        );
        assert_eq!(summarize_service_error_payload(None), "none");
    }

    #[test]
    fn final_packet_update_preserves_non_empty_text_against_trailing_empty_ack() {
        let mut final_text = None;
        assert!(update_final_packet_text(&mut final_text, String::new()));
        assert_eq!(final_text.as_deref(), Some(""));

        assert!(update_final_packet_text(
            &mut final_text,
            "最终识别文本".to_string()
        ));
        assert_eq!(final_text.as_deref(), Some("最终识别文本"));

        // 尾随空/空白最终包不应覆盖已收到的非空最终文本，也不应重置 settle 计时器。
        assert!(!update_final_packet_text(&mut final_text, String::new()));
        assert!(!update_final_packet_text(
            &mut final_text,
            "   \t ".to_string()
        ));
        assert_eq!(final_text.as_deref(), Some("最终识别文本"));

        // 后续更完整的非空最终包仍应更新并重置 settle 计时器。
        assert!(update_final_packet_text(
            &mut final_text,
            "最终识别文本补全".to_string()
        ));
        assert_eq!(final_text.as_deref(), Some("最终识别文本补全"));
    }
}
