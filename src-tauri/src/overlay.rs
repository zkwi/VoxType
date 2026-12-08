use crate::config::{UiConfig, MIN_UI_HEIGHT};
use crate::session::{SessionController, StartingOverlayAction};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{
    utils::config::Color, AppHandle, Emitter, LogicalSize, Manager, Monitor, PhysicalPosition,
    PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

const OVERLAY_LABEL: &str = "caption-overlay";
pub const STARTING_TEXT: &str = "正在启动麦克风...";
pub const RECORDING_TEXT: &str = "正在听你说话...";
pub const POST_EDITING_TEXT: &str = "正在润色...";
pub const EMPTY_TRANSCRIPT_TEXT: &str = "没有识别到文字，请重试一次。";
pub const PASTE_FAILED_TEXT: &str = "粘贴失败，文本已复制，可手动 Ctrl+V。";
const DEFAULT_TEXT: &str = RECORDING_TEXT;
const TRANSPARENT_BACKGROUND: Color = Color(0, 0, 0, 0);
const DISMISS_DURATION: Duration = Duration::from_millis(140);
static OVERLAY_TEXT: OnceLock<Mutex<OverlayText>> = OnceLock::new();
static OVERLAY_UI: OnceLock<Mutex<UiConfig>> = OnceLock::new();
// 字幕页据此决定兜底轮询的快慢：隐藏时没有内容可更新，不需要每秒问好几次。
static OVERLAY_VISIBLE: AtomicBool = AtomicBool::new(false);
static OVERLAY_REVISION: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize)]
pub struct OverlayText {
    pub text: String,
    pub status_code: Option<String>,
    pub fallback_text: Option<String>,
}

/// `get_overlay_text` 的返回：当前字幕内容，以及字幕窗此刻是否显示。
#[derive(Debug, Clone, Serialize)]
pub struct OverlayTextSnapshot {
    #[serde(flatten)]
    pub text: OverlayText,
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverlayConfig {
    pub ui: UiConfig,
}

pub fn create_overlay_window(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window(OVERLAY_LABEL).is_some() {
        return Ok(());
    }
    let window =
        WebviewWindowBuilder::new(app, OVERLAY_LABEL, WebviewUrl::App("/?overlay=1".into()))
            .title("ASR Caption")
            .inner_size(350.0, 64.0)
            .resizable(false)
            .decorations(false)
            // Windows 给启用阴影的无边框窗口加 1px 白边。
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .transparent(true)
            .background_color(TRANSPARENT_BACKGROUND)
            .focused(false)
            .visible(false)
            .build()
            .map_err(|err| format!("创建悬浮字幕窗失败: {}", err))?;

    if let Err(err) = window.set_background_color(Some(TRANSPARENT_BACKGROUND)) {
        crate::app_log::warn(format!("设置悬浮字幕窗透明背景失败: {}", err));
    }

    if let Err(err) = window.set_focusable(false) {
        crate::app_log::warn(format!("设置悬浮字幕窗不可聚焦失败: {}", err));
    }

    exclude_overlay_from_capture(&window);

    crate::app_log::info("悬浮字幕窗已创建");
    Ok(())
}

pub fn show_message(app: &AppHandle, ui: &UiConfig, text: impl Into<String>) {
    show_with_payload(app, ui, Some(plain_payload(text.into())));
}

pub fn show_status(app: &AppHandle, ui: &UiConfig, code: &str, fallback_text: &str) {
    show_with_payload(app, ui, Some(status_payload(code, fallback_text)));
}

/// 录音起步时单次派发到主线程显示悬浮窗，避免在开麦前同步阻塞多次跨线程 Win32 往返。
///
/// 在派发主线程前先同步把内存载荷重置为 `starting`（无 Win32 往返，仅内存锁），确保无论主线程闭包
/// 落在 `Starting`、`Recording` 写载荷前还是 `Recording` 写载荷后，都不会回显上一轮会话的残留字幕或错误。
/// 同时通过 generation 与阶段守卫保证若开麦先完成并写入了 `recording`/实时字幕，不会被回退覆盖成 `starting`；
/// 若会话已失败或过期则直接跳过。
pub(crate) fn show_starting_for_generation(
    app: &AppHandle,
    session: &SessionController,
    generation: u64,
    ui: &UiConfig,
) {
    prepare_starting_overlay_payload();
    let app_owned = app.clone();
    let session = session.clone();
    let ui = ui.clone();
    let _ = app.run_on_main_thread(move || match session.starting_overlay_action(generation) {
        StartingOverlayAction::Skip => {}
        StartingOverlayAction::ShowStarting => {
            show_with_payload(
                &app_owned,
                &ui,
                Some(status_payload("starting", STARTING_TEXT)),
            );
        }
        StartingOverlayAction::ShowPreserveCurrentPayload => {
            show_with_payload(&app_owned, &ui, None);
        }
    });
}

fn prepare_starting_overlay_payload() {
    set_current_text(status_payload("starting", STARTING_TEXT));
}

fn show_with_payload(app: &AppHandle, ui: &UiConfig, payload: Option<OverlayText>) {
    if let Err(err) = create_overlay_window(app) {
        crate::app_log::warn(err);
        return;
    }
    let Some(window) = app.get_webview_window(OVERLAY_LABEL) else {
        return;
    };
    OVERLAY_REVISION.fetch_add(1, Ordering::AcqRel);
    if let Some(monitor) = current_monitor(app).or_else(|| window.primary_monitor().ok().flatten())
    {
        let position = monitor.position();
        let size = monitor.size();
        let (physical_pos, physical_size) = compute_overlay_physical_bounds(
            position.x,
            position.y,
            size.width,
            size.height,
            monitor.scale_factor(),
            ui.width,
            ui.height,
            ui.margin_bottom,
        );
        // 先按目标显示器物理坐标移动，再按该显示器缩放后的物理尺寸调整大小，避免跨 DPI 换算错位与跳动闪烁。
        let _ = window.set_position(physical_pos);
        let _ = window.set_size(physical_size);
    } else {
        let effective_height = effective_overlay_height(ui.height);
        let _ = window.set_size(LogicalSize::new(ui.width as f64, effective_height as f64));
    }
    // 先置位再推送：字幕页收到下面的事件会立刻回查一次，必须已经能看到"正在显示"。
    OVERLAY_VISIBLE.store(true, Ordering::Release);
    update_config(app, ui);
    match payload {
        Some(payload) => update_payload(app, payload),
        None => {
            let _ = app.emit_to(OVERLAY_LABEL, "overlay-text", current_payload());
        }
    }
    if let Err(err) = window.set_focusable(false) {
        crate::app_log::warn(format!("显示前设置悬浮字幕窗不可聚焦失败: {}", err));
    }

    if let Err(err) = window.show() {
        OVERLAY_VISIBLE.store(false, Ordering::Release);
        crate::app_log::warn(format!("显示悬浮字幕窗失败: {}", err));
    } else {
        let _ = app.emit_to(OVERLAY_LABEL, "overlay-visibility", true);
        refresh_visible_window(&window);
        crate::app_log::info("悬浮字幕窗已显示");
    }
}

fn effective_overlay_height(configured_height: u32) -> u32 {
    configured_height.max(MIN_UI_HEIGHT)
}

#[allow(clippy::too_many_arguments)]
fn compute_overlay_physical_bounds(
    monitor_x: i32,
    monitor_y: i32,
    monitor_width: u32,
    monitor_height: u32,
    scale_factor: f64,
    ui_width: u32,
    ui_height: u32,
    margin_bottom: u32,
) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    let scale = if scale_factor.is_finite() {
        scale_factor.max(1.0)
    } else {
        1.0
    };
    let effective_height = effective_overlay_height(ui_height);
    let width_px = ((ui_width as f64) * scale).round().max(1.0) as u32;
    let height_px = ((effective_height as f64) * scale).round().max(1.0) as u32;
    let margin_bottom_px = ((margin_bottom as f64) * scale).round().max(0.0) as u32;

    let x_offset = monitor_width.saturating_sub(width_px) / 2;
    let y_offset = monitor_height
        .saturating_sub(height_px)
        .saturating_sub(margin_bottom_px);

    let x = monitor_x.saturating_add(i32::try_from(x_offset).unwrap_or(i32::MAX));
    let y = monitor_y.saturating_add(i32::try_from(y_offset).unwrap_or(i32::MAX));

    (
        PhysicalPosition::new(x, y),
        PhysicalSize::new(width_px, height_px),
    )
}

#[cfg(windows)]
fn exclude_overlay_from_capture(window: &WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
    };

    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    // Windows 10 2004+ 支持将悬浮窗排除出 BitBlt 截图与 OCR；旧系统不支持时静默忽略。
    if let Err(err) = unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) } {
        crate::app_log::info(format!(
            "设置悬浮字幕窗防截图属性未生效（旧版 Windows 可忽略）: {}",
            err
        ));
    }
}

#[cfg(not(windows))]
fn exclude_overlay_from_capture(_window: &WebviewWindow) {}

fn refresh_visible_window(window: &WebviewWindow) {
    if let Err(err) = window.set_always_on_top(true) {
        crate::app_log::warn(format!("刷新悬浮字幕置顶状态失败: {}", err));
    }

    platform_refresh_visible_window(window);
}

#[cfg(windows)]
fn platform_refresh_visible_window(window: &WebviewWindow) {
    use windows::Win32::Graphics::Gdi::{
        RedrawWindow, RDW_ALLCHILDREN, RDW_INVALIDATE, RDW_UPDATENOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };

    let Ok(hwnd) = window.hwnd() else {
        return;
    };

    unsafe {
        if let Err(err) = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        ) {
            crate::app_log::warn(format!("刷新悬浮字幕窗口层级失败: {}", err));
        }

        // 长时间隐藏/显示后，透明 WebView 偶发会处于可见但不重绘的状态。
        let _ = RedrawWindow(
            Some(hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN,
        );
    }
}

#[cfg(not(windows))]
fn platform_refresh_visible_window(_window: &WebviewWindow) {}

fn current_monitor(app: &AppHandle) -> Option<Monitor> {
    let cursor = cursor_position()?;
    let monitors = app.available_monitors().ok()?;
    monitors.into_iter().find(|monitor| {
        let position = monitor.position();
        let size = monitor.size();
        let left = position.x;
        let top = position.y;
        let right = left + size.width as i32;
        let bottom = top + size.height as i32;
        cursor.x >= left && cursor.x < right && cursor.y >= top && cursor.y < bottom
    })
}

fn cursor_position() -> Option<POINT> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point).ok()? };
    Some(point)
}

pub fn update_text(app: &AppHandle, text: impl Into<String>) {
    update_payload(app, plain_payload(text.into()));
}

pub fn update_status(app: &AppHandle, code: &str, fallback_text: &str) {
    update_payload(app, status_payload(code, fallback_text));
}

fn update_payload(app: &AppHandle, payload: OverlayText) {
    set_current_text(payload.clone());
    let _ = app.emit_to(OVERLAY_LABEL, "overlay-text", payload);
}

pub fn update_config(app: &AppHandle, ui: &UiConfig) {
    set_current_config(ui);
    let _ = app.emit_to(
        OVERLAY_LABEL,
        "overlay-config",
        OverlayConfig { ui: ui.clone() },
    );
}

pub fn hide(app: &AppHandle) {
    OVERLAY_REVISION.fetch_add(1, Ordering::AcqRel);
    OVERLAY_VISIBLE.store(false, Ordering::Release);
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = window.hide();
    }
    let _ = app.emit_to(OVERLAY_LABEL, "overlay-visibility", false);
}

pub(crate) fn run_for_generation(
    app: &AppHandle,
    session: &SessionController,
    generation: u64,
    action: impl FnOnce(&AppHandle) + Send + 'static,
) {
    let app_owned = app.clone();
    let session = session.clone();
    let _ = app.run_on_main_thread(move || {
        session.with_current_generation(generation, || action(&app_owned));
    });
}

pub(crate) fn dismiss_after_paste(app: &AppHandle, session: &SessionController, generation: u64) {
    if !client_animations_enabled() {
        run_for_generation(app, session, generation, hide);
        return;
    }
    let mut revision = None;
    session.with_current_generation(generation, || {
        if OVERLAY_VISIBLE.load(Ordering::Acquire) {
            revision = Some(OVERLAY_REVISION.load(Ordering::Acquire));
            let _ = app.emit_to(OVERLAY_LABEL, "overlay-dismissing", ());
        }
    });
    let Some(revision) = revision else { return };
    let app = app.clone();
    let session = session.clone();
    std::thread::spawn(move || {
        std::thread::sleep(DISMISS_DURATION);
        run_for_generation(&app, &session, generation, move |app| {
            if OVERLAY_REVISION.load(Ordering::Acquire) == revision {
                hide(app);
            }
        });
    });
}

fn client_animations_enabled() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut enabled: i32 = 1;
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut enabled as *mut i32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    enabled != 0
}

pub fn current_payload() -> OverlayText {
    OVERLAY_TEXT
        .get_or_init(|| Mutex::new(status_payload("recording", DEFAULT_TEXT)))
        .lock()
        .map(|text| text.clone())
        .unwrap_or_else(|_| status_payload("recording", DEFAULT_TEXT))
}

pub fn current_snapshot() -> OverlayTextSnapshot {
    OverlayTextSnapshot {
        text: current_payload(),
        visible: OVERLAY_VISIBLE.load(Ordering::Acquire),
    }
}

pub fn current_config() -> UiConfig {
    OVERLAY_UI
        .get_or_init(|| Mutex::new(UiConfig::default()))
        .lock()
        .map(|ui| ui.clone())
        .unwrap_or_default()
}

fn set_current_text(payload: OverlayText) {
    if let Ok(mut current) = OVERLAY_TEXT
        .get_or_init(|| Mutex::new(status_payload("recording", DEFAULT_TEXT)))
        .lock()
    {
        *current = if payload.text.trim().is_empty() {
            status_payload("recording", DEFAULT_TEXT)
        } else {
            payload
        };
    }
}

fn plain_payload(text: String) -> OverlayText {
    OverlayText {
        text,
        status_code: None,
        fallback_text: None,
    }
}

fn status_payload(code: &str, fallback_text: &str) -> OverlayText {
    OverlayText {
        text: fallback_text.to_string(),
        status_code: Some(code.to_string()),
        fallback_text: Some(fallback_text.to_string()),
    }
}

fn set_current_config(ui: &UiConfig) {
    if let Ok(mut current) = OVERLAY_UI
        .get_or_init(|| Mutex::new(UiConfig::default()))
        .lock()
    {
        *current = ui.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        compute_overlay_physical_bounds, current_payload, effective_overlay_height, plain_payload,
        prepare_starting_overlay_payload, set_current_text, status_payload, OverlayTextSnapshot,
        RECORDING_TEXT, STARTING_TEXT,
    };
    use tauri::{PhysicalPosition, PhysicalSize};

    #[test]
    fn snapshot_keeps_payload_fields_flat_next_to_visibility() {
        // 字幕页把这个返回当作普通字幕载荷使用，字段必须和事件载荷保持同一层级。
        let snapshot = OverlayTextSnapshot {
            text: status_payload("recording", "正在听你说话..."),
            visible: true,
        };

        let value = serde_json::to_value(&snapshot).expect("serialize overlay snapshot");

        assert_eq!(value["text"], "正在听你说话...");
        assert_eq!(value["status_code"], "recording");
        assert_eq!(value["fallback_text"], "正在听你说话...");
        assert_eq!(value["visible"], true);
    }

    #[test]
    fn clamps_legacy_low_height_for_two_lines() {
        assert_eq!(effective_overlay_height(40), 52);
        assert_eq!(effective_overlay_height(51), 52);
        assert_eq!(effective_overlay_height(52), 52);
        assert_eq!(effective_overlay_height(88), 88);
    }

    #[test]
    fn status_payload_keeps_a_stable_code_and_fallback_text() {
        let payload = status_payload("starting", "正在启动麦克风...");

        assert_eq!(payload.status_code.as_deref(), Some("starting"));
        assert_eq!(payload.fallback_text.as_deref(), Some("正在启动麦克风..."));
        assert_eq!(payload.text, "正在启动麦克风...");
    }

    #[test]
    fn mixed_dpi_physical_bounds_center_on_target_monitor_using_its_own_scale() {
        // 4K 150% 主屏 (0, 0)
        let (pos, size) = compute_overlay_physical_bounds(0, 0, 3840, 2160, 1.5, 350, 64, 48);
        assert_eq!(size, PhysicalSize::new(525, 96));
        assert_eq!(pos, PhysicalPosition::new((3840 - 525) / 2, 2160 - 96 - 72));

        // 位于右侧的 1080p 100% 副屏 (3840, 0)：直接使用目标屏物理起点与 1.0 缩放，不乘旧屏 1.5 倍率。
        let (pos, size) = compute_overlay_physical_bounds(3840, 0, 1920, 1080, 1.0, 350, 64, 48);
        assert_eq!(size, PhysicalSize::new(350, 64));
        assert_eq!(
            pos,
            PhysicalPosition::new(3840 + (1920 - 350) / 2, 1080 - 64 - 48)
        );

        // 位于左侧负坐标的 1080p 125% 副屏 (-1920, 200)，同时校验低于 MIN_UI_HEIGHT 的高度钳制。
        let (pos, size) =
            compute_overlay_physical_bounds(-1920, 200, 1920, 1080, 1.25, 350, 40, 48);
        assert_eq!(size, PhysicalSize::new(438, 65));
        assert_eq!(
            pos,
            PhysicalPosition::new(-1920 + (1920 - 438) / 2, 200 + 1080 - 65 - 60)
        );
    }

    #[test]
    fn mixed_dpi_physical_bounds_clamp_safely_on_narrow_monitor_or_invalid_scale() {
        let (pos, size) =
            compute_overlay_physical_bounds(100, 50, 300, 120, f64::NAN, 400, 80, 100);
        assert_eq!(size, PhysicalSize::new(400, 80));
        assert_eq!(pos, PhysicalPosition::new(100, 50));
    }

    #[test]
    fn starting_overlay_payload_reset_clears_previous_session_text_before_main_thread_runs() {
        // 模拟上一轮会话残留的正文载荷（overlay::hide 不会清空 OVERLAY_TEXT）。
        set_current_text(plain_payload("上一轮残留字幕".to_string()));
        assert_eq!(current_payload().text, "上一轮残留字幕");

        // 起步派发主线程前同步重置内存载荷，防止 ShowPreserveCurrentPayload 闪现上一轮残留正文。
        prepare_starting_overlay_payload();
        let after_prepare = current_payload();
        assert_eq!(after_prepare.status_code.as_deref(), Some("starting"));
        assert_eq!(after_prepare.text, STARTING_TEXT);

        // 随后若开麦完成更新为 recording，当前内存载荷应保持为 recording。
        set_current_text(status_payload("recording", RECORDING_TEXT));
        let after_recording = current_payload();
        assert_eq!(after_recording.status_code.as_deref(), Some("recording"));
        assert_eq!(after_recording.text, RECORDING_TEXT);
    }
}
