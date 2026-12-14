mod audio_stream;
mod connection;
mod errors;
mod final_text;
mod output;
mod partial_text;
mod session;
mod worker;

#[cfg(test)]
pub(crate) use audio_stream::SendPace;
pub(crate) use audio_stream::{
    send_pace_for_queue, websocket_response_poll_timeout, AudioSendPacer,
};
pub(crate) use connection::test_doubao_connection;
pub(crate) use errors::ASR_NO_AUDIO_MESSAGE;
pub use output::AsrFinalText;
pub(crate) use partial_text::{emit_partial_text, LiveCaptionBuffer, PartialTextLimiter};
pub(crate) use session::{
    abort_if_stale_generation, close_websocket_quietly, run_doubao_websocket_session,
    send_ws_message_with_timeout, WS_SEND_TIMEOUT,
};
pub(crate) use worker::{spawn_asr_worker, AsrWorkerInput};
