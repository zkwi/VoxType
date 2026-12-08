use crate::{app_log, audio, config, overlay, session, text_output};
use session::SessionController;
use tauri::{AppHandle, State};

#[tauri::command]
pub(crate) fn get_overlay_text() -> overlay::OverlayTextSnapshot {
    overlay::current_snapshot()
}

#[tauri::command]
pub(crate) fn get_overlay_config() -> overlay::OverlayConfig {
    let ui = config::load_config()
        .map(|loaded| loaded.data.ui)
        .unwrap_or_else(|_| overlay::current_config());
    overlay::OverlayConfig { ui }
}

#[tauri::command]
pub(crate) fn list_audio_input_devices() -> Result<Vec<audio::AudioDeviceInfo>, String> {
    audio::list_input_devices()
}

#[tauri::command]
pub(crate) fn get_session_state(session: State<'_, SessionController>) -> session::SessionState {
    session.current_state()
}

#[tauri::command]
pub(crate) fn start_recording(
    app: AppHandle,
    session: State<'_, SessionController>,
) -> Result<session::SessionState, String> {
    session.start(Some(app))
}

#[tauri::command]
pub(crate) fn stop_recording(
    app: AppHandle,
    session: State<'_, SessionController>,
) -> Result<session::SessionState, String> {
    session.stop(Some(app))
}

#[tauri::command]
pub(crate) fn toggle_recording(
    app: AppHandle,
    session: State<'_, SessionController>,
) -> Result<session::SessionState, String> {
    session.toggle(Some(app))
}

#[tauri::command]
pub(crate) fn clear_recovery_text(
    app: AppHandle,
    session: State<'_, SessionController>,
) -> Result<(), String> {
    if session.clear_recovery_text(Some(&app)) {
        app_log::info("已清空内存中的临时恢复文本");
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn copy_recovery_text(session: State<'_, SessionController>) -> Result<bool, String> {
    let Some(text) = session.recovery_text() else {
        return Ok(false);
    };
    if text.trim().is_empty() {
        return Ok(false);
    }
    text_output::copy_text_to_clipboard(&text)?;
    app_log::info(format!(
        "临时恢复文本已重新复制到剪贴板: chars={}",
        text.chars().count()
    ));
    Ok(true)
}
