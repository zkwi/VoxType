use crate::{app_log, config::TypingConfig};
use std::mem::size_of;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, CountClipboardFormats, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, GetOpenClipboardWindow, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, MapVirtualKeyW, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    MAPVK_VK_TO_VSC, VIRTUAL_KEY, VK_CONTROL, VK_INSERT, VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetClassNameW, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};

const CF_TEXT: u32 = 1;
const CF_BITMAP: u32 = 2;
const CF_METAFILEPICT: u32 = 3;
const CF_OEMTEXT: u32 = 7;
const CF_DIB: u32 = 8;
const CF_PALETTE: u32 = 9;
const CF_UNICODETEXT: u32 = 13;
const CF_ENHMETAFILE: u32 = 14;
const CF_LOCALE: u32 = 16;
const CF_DIBV5: u32 = 17;
const CF_OWNERDISPLAY: u32 = 0x0080;
const CF_DSPBITMAP: u32 = 0x0082;
const CF_DSPMETAFILEPICT: u32 = 0x0083;
const CF_DSPENHMETAFILE: u32 = 0x008E;
const CF_GDIOBJFIRST: u32 = 0x0300;
const CF_GDIOBJLAST: u32 = 0x03FF;
const KEY_INTERVAL: Duration = Duration::from_millis(10);
const MIN_RESTORE_DELAY_AFTER_PASTE_MS: u64 = 500;
// 剪贴板被其他程序短暂占用时先做几次短间隔重试，再交给按配置的慢速重试。
// 我们刚写完剪贴板，监听剪贴板的程序（远程桌面、剪贴板历史等）正好会来读，占用通常只有几毫秒。
const CLIPBOARD_OPEN_QUICK_ATTEMPTS: u32 = 5;
const CLIPBOARD_OPEN_QUICK_INTERVAL: Duration = Duration::from_millis(5);
// 备份剪贴板全部格式时的总耗时预算；超预算后跳过剩余格式的延迟渲染读取，避免拖垮粘贴主链路。
const CLIPBOARD_SNAPSHOT_TIME_BUDGET: Duration = Duration::from_millis(180);
// 进程内剪贴板快照缓存的生存时间与体积上限，避免敏感内容或超大快照长期滞留内存。
const CLIPBOARD_SNAPSHOT_CACHE_TTL: Duration = Duration::from_secs(5 * 60);
const CLIPBOARD_SNAPSHOT_CACHE_MAX_BYTES: usize = 16 * 1024 * 1024;
pub const WARNING_CLIPBOARD_PARTIAL_RESTORE: &str = "CLIPBOARD_PARTIAL_RESTORE";
pub const WARNING_CLIPBOARD_NON_RESTORABLE: &str = "CLIPBOARD_NON_RESTORABLE";
pub const WARNING_CLIPBOARD_RESTORE_FAILED: &str = "CLIPBOARD_RESTORE_FAILED";

pub struct OutputResult {
    pub warning: Option<String>,
    pub warning_code: Option<String>,
}

impl OutputResult {
    fn ok() -> Self {
        Self {
            warning: None,
            warning_code: None,
        }
    }

    fn warning(message: impl Into<String>, code: &'static str) -> Self {
        Self {
            warning: Some(message.into()),
            warning_code: Some(code.to_string()),
        }
    }
}

enum ClipboardBackup {
    Snapshot(ClipboardSnapshot),
    NonRestorable,
    Empty,
}

#[derive(Clone)]
struct ClipboardSnapshot {
    formats: Vec<ClipboardFormatBackup>,
    /// 恢复后确实拿不回来的格式数；系统能从已备份格式重新合成的不计入。
    skipped_formats: usize,
    /// 没有备份、但恢复后系统会自动合成的格式数（例如备份了 DIB 时的 CF_BITMAP）。
    resynthesized_formats: usize,
    total_bytes: usize,
}

#[derive(Clone)]
struct ClipboardFormatBackup {
    format: u32,
    bytes: Vec<u8>,
}

#[derive(Clone)]
struct CachedClipboardSnapshot {
    sequence_number: u32,
    cached_at: Instant,
    snapshot: ClipboardSnapshot,
}

#[derive(Default)]
struct ClipboardSnapshotCache {
    entry: Option<CachedClipboardSnapshot>,
    disabled: bool,
}

impl ClipboardSnapshotCache {
    fn apply_settings(&mut self, typing: &TypingConfig) {
        self.disabled =
            !typing.restore_clipboard_after_paste || typing.paste_method == "clipboard_only";
        if self.disabled {
            self.clear();
        }
    }

    fn expire_at(&mut self, now: Instant) {
        if self.entry.as_ref().is_some_and(|cached| {
            now.saturating_duration_since(cached.cached_at) >= CLIPBOARD_SNAPSHOT_CACHE_TTL
        }) {
            self.clear();
        }
    }

    fn lookup(&mut self, current_seq: Option<u32>, max_bytes: usize) -> Option<ClipboardSnapshot> {
        self.lookup_at(current_seq, max_bytes, Instant::now())
    }

    fn lookup_at(
        &mut self,
        current_seq: Option<u32>,
        max_bytes: usize,
        now: Instant,
    ) -> Option<ClipboardSnapshot> {
        let Some(seq) = current_seq else {
            self.entry = None;
            return None;
        };
        self.expire_at(now);
        let effective_max_bytes = max_bytes.min(CLIPBOARD_SNAPSHOT_CACHE_MAX_BYTES);
        // 写入识别结果后旧序号失效。将快照移交给本轮，恢复成功后再按新序号放回。
        self.entry
            .take()
            .filter(|cached| {
                cached.sequence_number == seq && cached.snapshot.total_bytes <= effective_max_bytes
            })
            .map(|cached| cached.snapshot)
    }

    fn store_restored(&mut self, restored_seq: Option<u32>, snapshot: ClipboardSnapshot) {
        self.store_restored_at(restored_seq, snapshot, Instant::now());
    }

    fn store_restored_at(
        &mut self,
        restored_seq: Option<u32>,
        mut snapshot: ClipboardSnapshot,
        now: Instant,
    ) {
        let Some(seq) = restored_seq else {
            self.entry = None;
            return;
        };
        if self.disabled || snapshot.total_bytes > CLIPBOARD_SNAPSHOT_CACHE_MAX_BYTES {
            self.entry = None;
            return;
        }
        // 恢复完成后，当前系统剪贴板只包含刚写回去的格式（及系统可自动合成的格式），
        // 后续若序列号未变，复用该内存快照不会再产生新的格式丢失。
        snapshot.skipped_formats = 0;
        snapshot.resynthesized_formats = 0;
        self.entry = Some(CachedClipboardSnapshot {
            sequence_number: seq,
            cached_at: now,
            snapshot,
        });
    }

    fn clear(&mut self) {
        self.entry = None;
    }
}

static CLIPBOARD_SNAPSHOT_CACHE: Mutex<ClipboardSnapshotCache> =
    Mutex::new(ClipboardSnapshotCache {
        entry: None,
        disabled: false,
    });

pub(crate) fn apply_clipboard_cache_settings(typing: &TypingConfig) {
    if let Ok(mut cache) = CLIPBOARD_SNAPSHOT_CACHE.lock() {
        cache.apply_settings(typing);
    }
}

fn lookup_cached_clipboard_snapshot(
    current_seq: Option<u32>,
    max_bytes: usize,
) -> Option<ClipboardSnapshot> {
    CLIPBOARD_SNAPSHOT_CACHE
        .lock()
        .ok()
        .and_then(|mut cache| cache.lookup(current_seq, max_bytes))
}

fn store_cached_clipboard_snapshot(restored_seq: Option<u32>, snapshot: ClipboardSnapshot) {
    if let Ok(mut cache) = CLIPBOARD_SNAPSHOT_CACHE.lock() {
        cache.store_restored(restored_seq, snapshot);
        if cache.entry.is_some() {
            // 即使用户不再录音也按期释放。定时任务不持有快照，旧任务不会清掉新缓存。
            tauri::async_runtime::spawn(async {
                tokio::time::sleep(CLIPBOARD_SNAPSHOT_CACHE_TTL).await;
                if let Ok(mut cache) = CLIPBOARD_SNAPSHOT_CACHE.lock() {
                    cache.expire_at(Instant::now());
                }
            });
        }
    }
}

fn clear_cached_clipboard_snapshot() {
    if let Ok(mut cache) = CLIPBOARD_SNAPSHOT_CACHE.lock() {
        cache.clear();
    }
}

/// 打开剪贴板时使用的隐藏消息窗口。
///
/// `OpenClipboard(NULL)` 不是独占的：其他同样传 NULL 的线程可以在我们持有期间再次"打开成功"
/// 并夺走剪贴板，此后本线程的 `GetClipboardData` 会以 `ERROR_CLIPBOARD_NOT_OPEN` 失败。
/// 写入后立刻读回校验时最容易撞上：监听剪贴板的程序正好在这时来读我们刚写的内容。
/// 带上属于本线程的窗口句柄后，系统才会真正拒绝并发打开，冲突表现为可重试的"拒绝访问"。
struct ClipboardOwnerWindow(HWND);

impl ClipboardOwnerWindow {
    fn create() -> Result<Self, String> {
        // 消息窗口不会出现在屏幕和任务栏上，也收不到广播消息，不需要消息循环。
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .map(Self)
        .map_err(|err| format!("创建剪贴板属主窗口失败: {err}"))
    }
}

impl Drop for ClipboardOwnerWindow {
    fn drop(&mut self) {
        // 写入的是真实数据而非延迟渲染，窗口销毁后剪贴板内容保留，只是不再有属主。
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

struct ClipboardGuard {
    // 字段在 `Drop::drop` 之后才析构：先关闭剪贴板，再销毁属主窗口。
    _owner: ClipboardOwnerWindow,
}

impl ClipboardGuard {
    fn open() -> Result<Self, String> {
        // 创建失败交给外层重试，不能在没有属主窗口时清空剪贴板。
        let owner = ClipboardOwnerWindow::create()?;
        let mut last_error = String::new();
        for attempt in 0..CLIPBOARD_OPEN_QUICK_ATTEMPTS {
            match unsafe { OpenClipboard(Some(owner.0)) } {
                Ok(()) => return Ok(Self { _owner: owner }),
                Err(err) => {
                    last_error = err.to_string();
                    if attempt + 1 < CLIPBOARD_OPEN_QUICK_ATTEMPTS {
                        thread::sleep(CLIPBOARD_OPEN_QUICK_INTERVAL);
                    }
                }
            }
        }
        let lock_owner = describe_open_clipboard_owner();
        app_log::warn(format!(
            "OpenClipboard 连续 {} 次失败: error={}, clipboard_lock={}",
            CLIPBOARD_OPEN_QUICK_ATTEMPTS, last_error, lock_owner
        ));
        Err(format!("打开剪贴板失败: {}", last_error))
    }
}

fn describe_open_clipboard_owner() -> String {
    let Ok(hwnd) = (unsafe { GetOpenClipboardWindow() }) else {
        return "owner=none".to_string();
    };
    if hwnd.is_invalid() {
        return "owner=none".to_string();
    }
    let mut buffer = [0u16; 128];
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) };
    if length <= 0 {
        return "owner=unknown_class".to_string();
    }
    let raw_class = String::from_utf16_lossy(&buffer[..length as usize]);
    format!("owner_class={}", sanitize_window_class_name(&raw_class))
}

fn sanitize_window_class_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | ':' | ' '))
        .take(64)
        .collect();
    if cleaned.is_empty() {
        "unknown".to_string()
    } else {
        cleaned
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

struct OwnedGlobalMemory {
    handle: Option<HGLOBAL>,
}

impl OwnedGlobalMemory {
    fn alloc(byte_len: usize) -> Result<Self, String> {
        let handle = unsafe {
            GlobalAlloc(GMEM_MOVEABLE, byte_len)
                .map_err(|err| format!("分配剪贴板内存失败: {}", err))?
        };
        Ok(Self {
            handle: Some(handle),
        })
    }

    fn handle(&self) -> HGLOBAL {
        *self.handle.as_ref().expect("global memory handle exists")
    }

    fn clipboard_handle(&self) -> HANDLE {
        HANDLE(self.handle().0)
    }

    /// `SetClipboardData` 成功后系统接管 `HGLOBAL`，此后本对象不能再释放它。
    fn transfer_to_clipboard(mut self) {
        self.handle = None;
    }
}

impl Drop for OwnedGlobalMemory {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            unsafe {
                let _ = GlobalFree(Some(handle));
            }
        }
    }
}

struct LockedMemory<T> {
    memory: HGLOBAL,
    ptr: *mut T,
}

impl<T> LockedMemory<T> {
    unsafe fn lock(memory: HGLOBAL) -> Result<Self, String> {
        let ptr = unsafe { GlobalLock(memory) } as *mut T;
        if ptr.is_null() {
            return Err("锁定剪贴板内存失败".to_string());
        }
        Ok(Self { memory, ptr })
    }

    fn as_ptr(&self) -> *const T {
        self.ptr as *const T
    }

    fn as_mut_ptr(&self) -> *mut T {
        self.ptr
    }
}

impl<T> Drop for LockedMemory<T> {
    fn drop(&mut self) {
        unsafe {
            let _ = GlobalUnlock(self.memory);
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ClipboardWriteReceipt {
    written_at: Instant,
    sequence_number: Option<u32>,
    readback_verified: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum ClipboardFormatSnapshotAction {
    TakeFormat,
    SkipFormat,
    StopSnapshot,
}

#[derive(Debug, PartialEq, Eq)]
enum RestoreAfterSeqChange {
    RestoreUnchangedText,
    SkipTextChanged,
    SkipNoTextFormat,
    SkipReadFailed,
}

enum SnapshotRestore {
    Restored(Option<u32>),
    Skipped(RestoreAfterSeqChange),
}

/// 将最终文本写入剪贴板，并按配置决定是否发送粘贴快捷键。
///
/// 该函数会短暂占用系统剪贴板。调用方必须保留最终文本的用户兜底提示：
/// 如果自动粘贴失败或原剪贴板无法完整恢复，用户仍应知道文本已经复制，可手动粘贴。
pub fn output_text(
    text: &str,
    typing: &TypingConfig,
    mut on_output_sent: impl FnMut(),
) -> Result<OutputResult, String> {
    if text.trim().is_empty() {
        return Ok(OutputResult::ok());
    }
    app_log::info(format!(
        "准备输出文本: chars={}, method={}, restore_clipboard={}, clipboard_restore_delay_ms={}, effective_restore_delay_ms={}, clipboard_snapshot_max_bytes={}",
        text.chars().count(),
        typing.paste_method,
        typing.restore_clipboard_after_paste,
        typing.clipboard_restore_delay_ms,
        effective_clipboard_restore_delay_ms(typing),
        typing.clipboard_snapshot_max_bytes
    ));
    let mut snapshot_cache_hit = false;
    let original_clipboard = if typing.restore_clipboard_after_paste
        && typing.paste_method != "clipboard_only"
    {
        let max_bytes = usize::try_from(typing.clipboard_snapshot_max_bytes).unwrap_or(usize::MAX);
        let pre_backup_seq = current_clipboard_sequence_number();
        if let Some(cached) = lookup_cached_clipboard_snapshot(pre_backup_seq, max_bytes) {
            snapshot_cache_hit = true;
            ClipboardBackup::Snapshot(cached)
        } else {
            match read_clipboard_backup_with_retry(typing) {
                Ok(value) => value,
                Err(err) => {
                    app_log::warn(format!("备份剪贴板失败，将继续输出: {}", err));
                    clear_cached_clipboard_snapshot();
                    ClipboardBackup::Empty
                }
            }
        }
    } else {
        clear_cached_clipboard_snapshot();
        ClipboardBackup::Empty
    };
    if let ClipboardBackup::Snapshot(snapshot) = &original_clipboard {
        app_log::info(format!(
            "剪贴板快照完成: clipboard_snapshot_formats={}, clipboard_skipped_formats={}, clipboard_resynthesized_formats={}, clipboard_snapshot_bytes={}, clipboard_snapshot_max_bytes={}, cache_hit={}",
            snapshot.formats.len(),
            snapshot.skipped_formats,
            snapshot.resynthesized_formats,
            snapshot.total_bytes,
            typing.clipboard_snapshot_max_bytes,
            snapshot_cache_hit
        ));
    } else {
        clear_cached_clipboard_snapshot();
    }

    let write_receipt = write_clipboard_text_with_retry(text, typing)?;
    if typing.paste_method == "clipboard_only" {
        app_log::info("文本已写入剪贴板: method=clipboard_only");
        on_output_sent();
        return Ok(OutputResult::ok());
    }
    // 粘贴延迟从文本写入剪贴板那一刻算起；读回校验遇到占用而重试的时间不再额外叠加。
    thread::sleep(remaining_paste_delay(
        typing.paste_delay_ms,
        write_receipt.written_at.elapsed(),
    ));
    let paste_receipt = ensure_clipboard_text_ready_for_paste(text, typing, write_receipt)?;
    match typing.paste_method.as_str() {
        "shift_insert" => send_shortcut(VK_SHIFT, VK_INSERT, true),
        _ => send_shortcut(VK_CONTROL, VK_V, false),
    }

    app_log::info(format!(
        "粘贴快捷键已发送: method={}, delay_ms={}",
        typing.paste_method, typing.paste_delay_ms
    ));
    on_output_sent();
    if let ClipboardBackup::Snapshot(original) = original_clipboard {
        thread::sleep(clipboard_restore_delay(typing));
        match write_clipboard_snapshot_with_retry(
            &original,
            typing,
            Some((text, paste_receipt.sequence_number)),
        ) {
            Ok(SnapshotRestore::Skipped(reason)) => {
                clear_cached_clipboard_snapshot();
                app_log::info(format!(
                    "粘贴后无法确认仍为本次文本，跳过恢复原剪贴板: reason={reason:?}"
                ));
                Ok(OutputResult::ok())
            }
            Ok(SnapshotRestore::Restored(restored_seq)) => {
                app_log::info(format!(
                    "发送粘贴快捷键后已恢复原剪贴板: clipboard_snapshot_formats={}, clipboard_skipped_formats={}, clipboard_resynthesized_formats={}, clipboard_snapshot_bytes={}, clipboard_restore_delay_ms={}",
                    original.formats.len(),
                    original.skipped_formats,
                    original.resynthesized_formats,
                    original.total_bytes,
                    typing.clipboard_restore_delay_ms
                ));
                let partial = original.skipped_formats > 0;
                store_cached_clipboard_snapshot(restored_seq, original);
                if partial {
                    let warning =
                        "原剪贴板内容较大或包含特殊格式，已恢复可备份部分，部分格式未备份。"
                            .to_string();
                    // 静默提示：识别文本已正常粘贴，不打断用户，也不按告警级别记录。
                    app_log::info(&warning);
                    Ok(OutputResult::warning(
                        warning,
                        WARNING_CLIPBOARD_PARTIAL_RESTORE,
                    ))
                } else {
                    Ok(OutputResult::ok())
                }
            }
            Err(err) => {
                clear_cached_clipboard_snapshot();
                app_log::warn(format!("恢复原剪贴板失败: {}", err));
                Ok(OutputResult::warning(
                    "已发送粘贴快捷键，但恢复原剪贴板失败。",
                    WARNING_CLIPBOARD_RESTORE_FAILED,
                ))
            }
        }
    } else if matches!(original_clipboard, ClipboardBackup::NonRestorable) {
        let warning =
            "已发送粘贴快捷键；原剪贴板内容较大或包含暂不支持恢复的格式，当前剪贴板保留识别文本。"
                .to_string();
        app_log::warn(&warning);
        Ok(OutputResult::warning(
            warning,
            WARNING_CLIPBOARD_NON_RESTORABLE,
        ))
    } else {
        Ok(OutputResult::ok())
    }
}

pub fn is_quiet_output_warning_code(code: Option<&str>) -> bool {
    matches!(code, Some(WARNING_CLIPBOARD_PARTIAL_RESTORE))
}

/// 仅复制文本到剪贴板，不发送任何粘贴快捷键。
///
/// 用于自动粘贴失败后的兜底路径，避免在不确定目标窗口状态时继续模拟按键。
pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    clear_cached_clipboard_snapshot();
    write_clipboard_text_with_retry(text, &TypingConfig::default()).map(|_| ())
}

fn read_clipboard_backup_with_retry(typing: &TypingConfig) -> Result<ClipboardBackup, String> {
    with_clipboard_retry(typing, || read_clipboard_backup(typing))
}

/// 写入并校验文本，返回本次写入的时间戳、剪贴板序号和读回校验状态。
fn write_clipboard_text_with_retry(
    text: &str,
    typing: &TypingConfig,
) -> Result<ClipboardWriteReceipt, String> {
    with_clipboard_retry(typing, || write_clipboard_text_verified(text))
}

fn read_clipboard_text_with_retry(typing: &TypingConfig) -> Result<String, String> {
    with_clipboard_retry(typing, read_clipboard_text)
}

fn write_clipboard_snapshot_with_retry(
    snapshot: &ClipboardSnapshot,
    typing: &TypingConfig,
    mut expected: Option<(&str, Option<u32>)>,
) -> Result<SnapshotRestore, String> {
    // 分配和拷贝可能耗时，先在锁外完成。每次重试都在真正清空前、同一把锁内复核，
    // 不能用申请内存或等待其他进程释放剪贴板之前的序号决定是否覆盖。
    let mut prepared = Some(prepare_clipboard_snapshot_memories(snapshot)?);
    with_clipboard_retry_mut(typing, || {
        if prepared.is_none() {
            prepared = Some(prepare_clipboard_snapshot_memories(snapshot)?);
        }
        let clipboard = ClipboardGuard::open()?;
        if let Some((text, written_seq)) = expected {
            let current_seq = current_clipboard_sequence_number();
            if !clipboard_sequence_matches(written_seq, current_seq) {
                let current_text = read_open_clipboard_unicode_text(&clipboard);
                let decision = evaluate_restore_after_sequence_change(text, &current_text);
                if decision != RestoreAfterSeqChange::RestoreUnchangedText {
                    return Ok(SnapshotRestore::Skipped(decision));
                }
                app_log::info("粘贴后剪贴板序号变化但文本未变，继续恢复原剪贴板。");
            }
        }
        let result = write_prepared_clipboard_snapshot(&clipboard, &mut prepared);
        // 部分格式已交给系统时，只有剪贴板仍保持本次写入的状态才可重试。
        if result.is_err() && prepared.is_none() {
            if let Some((_, seq)) = &mut expected {
                *seq = current_clipboard_sequence_number();
            }
        }
        result.map(SnapshotRestore::Restored)
    })
}

fn with_clipboard_retry<T>(
    typing: &TypingConfig,
    operation: impl Fn() -> Result<T, String>,
) -> Result<T, String> {
    with_clipboard_retry_mut(typing, operation)
}

fn with_clipboard_retry_mut<T>(
    typing: &TypingConfig,
    mut operation: impl FnMut() -> Result<T, String>,
) -> Result<T, String> {
    let attempts = typing.clipboard_open_retry_count.max(1);
    let interval = Duration::from_millis(typing.clipboard_open_retry_interval_ms);
    let mut last_error = String::new();
    for attempt in 0..attempts {
        match operation() {
            Ok(value) => return Ok(value),
            Err(err) => {
                last_error = err;
                if attempt + 1 < attempts {
                    thread::sleep(interval);
                }
            }
        }
    }
    Err(last_error)
}

fn current_clipboard_sequence_number() -> Option<u32> {
    let seq = unsafe { GetClipboardSequenceNumber() };
    (seq != 0).then_some(seq)
}

fn should_skip_pre_paste_readback(
    receipt: &ClipboardWriteReceipt,
    current_seq: Option<u32>,
) -> bool {
    receipt.readback_verified && clipboard_sequence_matches(receipt.sequence_number, current_seq)
}

fn clipboard_sequence_matches(written_seq: Option<u32>, current_seq: Option<u32>) -> bool {
    written_seq.is_some() && written_seq == current_seq
}

fn evaluate_restore_after_sequence_change(
    expected_text: &str,
    current_unicode_text: &Result<Option<String>, String>,
) -> RestoreAfterSeqChange {
    match current_unicode_text {
        Ok(Some(actual)) if clipboard_text_equivalent_for_restore(expected_text, actual) => {
            RestoreAfterSeqChange::RestoreUnchangedText
        }
        Ok(Some(_)) => RestoreAfterSeqChange::SkipTextChanged,
        Ok(None) => RestoreAfterSeqChange::SkipNoTextFormat,
        Err(_) => RestoreAfterSeqChange::SkipReadFailed,
    }
}

/// 粘贴后比对剪贴板文本是否仍为刚写入的正文；统一规整 `\r\n` -> `\n`，
/// 避免 Windows 剪贴板工具或历史服务重写换行符后误判为用户主动复制了新内容。
fn clipboard_text_equivalent_for_restore(expected: &str, actual: &str) -> bool {
    if actual == expected {
        return true;
    }
    normalize_clipboard_newlines(actual) == normalize_clipboard_newlines(expected)
}

fn normalize_clipboard_newlines(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn ensure_clipboard_text_ready_for_paste(
    text: &str,
    typing: &TypingConfig,
    receipt: ClipboardWriteReceipt,
) -> Result<ClipboardWriteReceipt, String> {
    let current_seq = current_clipboard_sequence_number();
    if should_skip_pre_paste_readback(&receipt, current_seq) {
        return Ok(receipt);
    }
    let seq_before_read = current_seq;
    match read_clipboard_text_with_retry(typing) {
        Ok(actual) if clipboard_text_ready_for_paste(text, &actual) => {
            let seq_after_read = current_clipboard_sequence_number();
            let stable_seq = seq_before_read.is_some() && seq_after_read == seq_before_read;
            Ok(ClipboardWriteReceipt {
                written_at: receipt.written_at,
                sequence_number: if stable_seq {
                    seq_after_read
                } else {
                    seq_before_read.or(receipt.sequence_number)
                },
                readback_verified: stable_seq,
            })
        }
        Ok(_) => {
            app_log::warn("粘贴前剪贴板内容已变化，重新写入本次识别文本。");
            write_clipboard_text_with_retry(text, typing)
        }
        Err(err) => {
            app_log::warn(format!(
                "粘贴前读取剪贴板失败，将重新写入本次识别文本: {}",
                err
            ));
            write_clipboard_text_with_retry(text, typing)
        }
    }
}

fn remaining_paste_delay(paste_delay_ms: u64, elapsed_since_write: Duration) -> Duration {
    Duration::from_millis(paste_delay_ms).saturating_sub(elapsed_since_write)
}

fn clipboard_text_ready_for_paste(expected: &str, actual: &str) -> bool {
    actual == expected
}

fn read_clipboard_backup(typing: &TypingConfig) -> Result<ClipboardBackup, String> {
    let started_at = Instant::now();
    let _clipboard = ClipboardGuard::open()?;
    let format_count = unsafe { CountClipboardFormats() };
    if format_count == 0 {
        return Ok(ClipboardBackup::Empty);
    }
    let mut formats = Vec::new();
    let mut skipped_format_ids = Vec::new();
    let mut total_bytes = 0usize;
    let max_bytes = usize::try_from(typing.clipboard_snapshot_max_bytes).unwrap_or(usize::MAX);
    let mut budget_exhausted = false;
    let mut time_budget_exceeded = false;
    let mut format = 0;
    loop {
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            break;
        }
        if !budget_exhausted
            && snapshot_time_budget_exceeded(started_at.elapsed(), CLIPBOARD_SNAPSHOT_TIME_BUDGET)
        {
            budget_exhausted = true;
            time_budget_exceeded = true;
        }
        // 额度或耗时预算用完后不再读取数据，但继续记下剩余格式，才能判断它们是否可由系统重新合成。
        if budget_exhausted || is_known_non_memory_clipboard_format(format) {
            skipped_format_ids.push(format);
            continue;
        }
        let Some((memory, size)) = clipboard_format_memory(format) else {
            skipped_format_ids.push(format);
            continue;
        };
        match clipboard_format_snapshot_action(total_bytes, size, max_bytes) {
            ClipboardFormatSnapshotAction::TakeFormat => match copy_global_memory(memory, size) {
                Some(bytes) => {
                    total_bytes += bytes.len();
                    formats.push(ClipboardFormatBackup { format, bytes });
                    if total_bytes >= max_bytes {
                        budget_exhausted = true;
                    }
                }
                None => skipped_format_ids.push(format),
            },
            ClipboardFormatSnapshotAction::SkipFormat => skipped_format_ids.push(format),
            ClipboardFormatSnapshotAction::StopSnapshot => {
                skipped_format_ids.push(format);
                budget_exhausted = true;
            }
        }
    }

    if time_budget_exceeded {
        app_log::info(format!(
            "剪贴板快照达到耗时预算，已跳过剩余格式: elapsed_ms={}, budget_ms={}, captured_formats={}, skipped_candidates={}",
            started_at.elapsed().as_millis(),
            CLIPBOARD_SNAPSHOT_TIME_BUDGET.as_millis(),
            formats.len(),
            skipped_format_ids.len()
        ));
    }

    if formats.is_empty() {
        return Ok(ClipboardBackup::NonRestorable);
    }
    let captured_format_ids = formats.iter().map(|item| item.format).collect::<Vec<_>>();
    let resynthesized_formats = skipped_format_ids
        .iter()
        .filter(|format| is_resynthesized_after_restore(**format, &captured_format_ids))
        .count();
    Ok(ClipboardBackup::Snapshot(ClipboardSnapshot {
        formats,
        skipped_formats: skipped_format_ids.len() - resynthesized_formats,
        resynthesized_formats,
        total_bytes,
    }))
}

fn snapshot_time_budget_exceeded(elapsed: Duration, budget: Duration) -> bool {
    elapsed >= budget
}

/// 没有备份的格式里，哪些在恢复后会由系统从已备份格式自动合成，因而不算丢失。
///
/// Windows 会在位图族（CF_BITMAP / CF_DIB / CF_DIBV5，以及由它们派生的 CF_PALETTE）和
/// 文本族（CF_TEXT / CF_OEMTEXT / CF_UNICODETEXT / CF_LOCALE）内部互相合成。
/// 剪贴板里有截图时最常见：DIB 已备份，句柄型的 CF_BITMAP 没法按内存复制，但恢复后照样可用。
/// 把它们算成"部分格式未备份"会让每次输入都带上一条并不成立的提示。
///
/// 文本族只认"已备份 Unicode 文本"这一个方向：从 ANSI 文本反推 Unicode 会丢掉代码页之外的字符，
/// 那种情况仍按丢失计。
///
/// 位图族保持双向，这是已接受的差异：来源程序同时放了 CF_DIB 和带透明通道的 CF_DIBV5、
/// 而后者因额度被跳过时，恢复后由系统合成的 V5 没有透明通道，这里不会计入丢失。
/// API 分不出一份 V5 是程序放的还是系统合成的，按单向收紧会把截图场景的误报全部带回来。
fn is_resynthesized_after_restore(skipped_format: u32, captured_formats: &[u32]) -> bool {
    let captured = |candidates: &[u32]| {
        candidates
            .iter()
            .any(|item| captured_formats.contains(item))
    };
    match skipped_format {
        CF_BITMAP | CF_PALETTE | CF_DIB | CF_DIBV5 => captured(&[CF_DIB, CF_DIBV5]),
        CF_TEXT | CF_OEMTEXT | CF_LOCALE => captured(&[CF_UNICODETEXT]),
        _ => false,
    }
}

fn read_clipboard_text() -> Result<String, String> {
    let clipboard = ClipboardGuard::open()?;
    read_open_clipboard_unicode_text(&clipboard).map(Option::unwrap_or_default)
}

fn read_open_clipboard_unicode_text(_clipboard: &ClipboardGuard) -> Result<Option<String>, String> {
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
            return Ok(None);
        }
        let handle =
            GetClipboardData(CF_UNICODETEXT).map_err(|err| format!("读取剪贴板失败: {}", err))?;
        read_clipboard_text_from_handle(handle).map(Some)
    }
}

/// 取出某个格式的全局内存句柄和大小。
///
/// 每个格式只调用一次 `GetClipboardData`，大小和内容取自同一个句柄。
fn clipboard_format_memory(format: u32) -> Option<(HGLOBAL, usize)> {
    let handle = unsafe { GetClipboardData(format) }.ok()?;
    if handle.is_invalid() {
        return None;
    }
    let memory = HGLOBAL(handle.0);
    let size = unsafe { GlobalSize(memory) };
    if size == 0 {
        return None;
    }
    Some((memory, size))
}

fn copy_global_memory(memory: HGLOBAL, size: usize) -> Option<Vec<u8>> {
    let locked = unsafe { LockedMemory::<u8>::lock(memory) }.ok()?;
    Some(unsafe { std::slice::from_raw_parts(locked.as_ptr(), size) }.to_vec())
}

fn clipboard_format_snapshot_action(
    current_total_bytes: usize,
    format_bytes: usize,
    max_total_bytes: usize,
) -> ClipboardFormatSnapshotAction {
    if current_total_bytes >= max_total_bytes {
        return ClipboardFormatSnapshotAction::StopSnapshot;
    }
    let remaining_bytes = max_total_bytes - current_total_bytes;
    if format_bytes > remaining_bytes {
        return ClipboardFormatSnapshotAction::SkipFormat;
    }
    ClipboardFormatSnapshotAction::TakeFormat
}

fn read_clipboard_text_from_handle(handle: HANDLE) -> Result<String, String> {
    if handle.is_invalid() {
        return Ok(String::new());
    }
    unsafe {
        let memory = HGLOBAL(handle.0);
        let size = GlobalSize(memory);
        let locked = LockedMemory::<u16>::lock(memory)?;
        let units = size / size_of::<u16>();
        let slice = std::slice::from_raw_parts(locked.as_ptr(), units);
        let len = slice.iter().position(|value| *value == 0).unwrap_or(units);
        Ok(String::from_utf16_lossy(&slice[..len]))
    }
}

fn is_known_non_memory_clipboard_format(format: u32) -> bool {
    matches!(
        format,
        CF_BITMAP
            | CF_METAFILEPICT
            | CF_PALETTE
            | CF_ENHMETAFILE
            | CF_OWNERDISPLAY
            | CF_DSPBITMAP
            | CF_DSPMETAFILEPICT
            | CF_DSPENHMETAFILE
    ) || (CF_GDIOBJFIRST..=CF_GDIOBJLAST).contains(&format)
}

fn write_clipboard_text_verified(text: &str) -> Result<ClipboardWriteReceipt, String> {
    let mut utf16: Vec<u16> = text.encode_utf16().collect();
    utf16.push(0);
    let byte_len = utf16.len() * size_of::<u16>();
    unsafe {
        let memory = OwnedGlobalMemory::alloc(byte_len)?;
        {
            let locked = LockedMemory::<u16>::lock(memory.handle())?;
            std::ptr::copy_nonoverlapping(utf16.as_ptr(), locked.as_mut_ptr(), utf16.len());
        }

        let clipboard = ClipboardGuard::open()?;
        EmptyClipboard().map_err(|err| format!("清空剪贴板失败: {}", err))?;
        SetClipboardData(CF_UNICODETEXT, Some(memory.clipboard_handle()))
            .map_err(|err| format!("写入剪贴板失败: {}", err))?;
        memory.transfer_to_clipboard();
        // 关闭后剪贴板同步工具可能立即占锁。直接在写入窗口内读回，粘贴前仍核对序号。
        let written_at = Instant::now();
        let readback = read_open_clipboard_unicode_text(&clipboard).map(Option::unwrap_or_default);
        let sequence_number = current_clipboard_sequence_number();
        drop(clipboard);
        let verified = clipboard_write_readback_verdict(text, readback)?;
        let readback_verified = verified && sequence_number.is_some();
        app_log::info(format!(
            "剪贴板写入完成: chars={}, readback_verified={readback_verified}",
            text.chars().count()
        ));
        Ok(ClipboardWriteReceipt {
            written_at,
            sequence_number,
            readback_verified,
        })
    }
}

fn prepare_clipboard_snapshot_memories(
    snapshot: &ClipboardSnapshot,
) -> Result<Vec<(u32, OwnedGlobalMemory)>, String> {
    if snapshot.formats.is_empty() {
        return Err("没有可恢复的剪贴板格式".to_string());
    }
    let mut prepared = Vec::with_capacity(snapshot.formats.len());
    for item in &snapshot.formats {
        if item.bytes.is_empty() {
            return Err("剪贴板格式内容为空，无法恢复".to_string());
        }
        let memory = OwnedGlobalMemory::alloc(item.bytes.len())?;
        unsafe {
            let locked = LockedMemory::<u8>::lock(memory.handle())?;
            std::ptr::copy_nonoverlapping(
                item.bytes.as_ptr(),
                locked.as_mut_ptr(),
                item.bytes.len(),
            );
        }
        prepared.push((item.format, memory));
    }
    Ok(prepared)
}

fn write_prepared_clipboard_snapshot(
    _clipboard: &ClipboardGuard,
    prepared: &mut Option<Vec<(u32, OwnedGlobalMemory)>>,
) -> Result<Option<u32>, String> {
    // OpenClipboard / EmptyClipboard 失败时不消耗 prepared，重试可直接复用预分配好的 HGLOBAL；
    // 必须在持有 ClipboardGuard 期间读取最终序列号，避免 CloseClipboard 后被其他程序并发改写污染快照缓存。
    unsafe {
        EmptyClipboard().map_err(|err| format!("清空剪贴板失败: {}", err))?;
        let entries = prepared
            .take()
            .ok_or_else(|| "剪贴板快照缓冲未就绪".to_string())?;
        for (format, memory) in entries {
            SetClipboardData(format, Some(memory.clipboard_handle()))
                .map_err(|err| format!("恢复剪贴板格式失败: {}", err))?;
            memory.transfer_to_clipboard();
        }
    }
    Ok(current_clipboard_sequence_number())
}

fn clipboard_write_readback_verdict(
    expected: &str,
    readback: Result<String, String>,
) -> Result<bool, String> {
    match readback {
        Ok(actual) if actual == expected => Ok(true),
        Ok(_) => Err("剪贴板写入后校验失败：读取内容与目标文本不一致".to_string()),
        Err(err) => {
            app_log::warn(format!("剪贴板写入后读回失败: {}", err));
            Ok(false)
        }
    }
}

fn clipboard_restore_delay(typing: &TypingConfig) -> Duration {
    Duration::from_millis(effective_clipboard_restore_delay_ms(typing))
}

fn effective_clipboard_restore_delay_ms(typing: &TypingConfig) -> u64 {
    typing
        .clipboard_restore_delay_ms
        .max(MIN_RESTORE_DELAY_AFTER_PASTE_MS)
}

fn send_shortcut(modifier: VIRTUAL_KEY, key: VIRTUAL_KEY, key_extended: bool) {
    send_key_event(modifier, false, false);
    thread::sleep(KEY_INTERVAL);
    send_key_event(key, false, key_extended);
    thread::sleep(KEY_INTERVAL);
    send_key_event(key, true, key_extended);
    thread::sleep(KEY_INTERVAL);
    send_key_event(modifier, true, false);
}

fn send_key_event(key: VIRTUAL_KEY, key_up: bool, extended: bool) {
    let scan_code = unsafe { MapVirtualKeyW(key.0 as u32, MAPVK_VK_TO_VSC) as u8 };
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if key_up {
        flags |= KEYEVENTF_KEYUP;
    }
    unsafe {
        keybd_event(key.0 as u8, scan_code, flags, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        clipboard_format_snapshot_action, clipboard_restore_delay, clipboard_sequence_matches,
        clipboard_text_ready_for_paste, clipboard_write_readback_verdict,
        effective_clipboard_restore_delay_ms, evaluate_restore_after_sequence_change,
        is_known_non_memory_clipboard_format, is_quiet_output_warning_code,
        is_resynthesized_after_restore, output_text, prepare_clipboard_snapshot_memories,
        read_clipboard_backup_with_retry, read_clipboard_text, remaining_paste_delay,
        sanitize_window_class_name, should_skip_pre_paste_readback, snapshot_time_budget_exceeded,
        write_clipboard_snapshot_with_retry, write_clipboard_text_verified, ClipboardBackup,
        ClipboardFormatBackup, ClipboardFormatSnapshotAction, ClipboardGuard, ClipboardSnapshot,
        ClipboardSnapshotCache, ClipboardWriteReceipt, LockedMemory, OwnedGlobalMemory,
        RestoreAfterSeqChange, CF_BITMAP, CF_DIB, CF_DIBV5, CF_ENHMETAFILE, CF_PALETTE, CF_TEXT,
        CF_UNICODETEXT, CLIPBOARD_SNAPSHOT_CACHE_MAX_BYTES, CLIPBOARD_SNAPSHOT_CACHE_TTL,
        CLIPBOARD_SNAPSHOT_TIME_BUDGET, MIN_RESTORE_DELAY_AFTER_PASTE_MS,
        WARNING_CLIPBOARD_NON_RESTORABLE, WARNING_CLIPBOARD_PARTIAL_RESTORE,
    };
    use crate::config::TypingConfig;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::GlobalFree;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };

    #[test]
    fn restore_delay_uses_independent_clipboard_restore_setting() {
        let typing = TypingConfig {
            paste_delay_ms: 0,
            clipboard_restore_delay_ms: 300,
            ..TypingConfig::default()
        };
        assert_eq!(
            clipboard_restore_delay(&typing),
            Duration::from_millis(MIN_RESTORE_DELAY_AFTER_PASTE_MS)
        );
        let typing = TypingConfig {
            paste_delay_ms: 120,
            clipboard_restore_delay_ms: 2_400,
            ..TypingConfig::default()
        };
        assert_eq!(
            clipboard_restore_delay(&typing),
            Duration::from_millis(2_400)
        );
    }

    #[test]
    fn effective_restore_delay_never_goes_below_paste_safety_floor() {
        let typing = TypingConfig {
            clipboard_restore_delay_ms: 0,
            ..TypingConfig::default()
        };
        assert_eq!(
            effective_clipboard_restore_delay_ms(&typing),
            MIN_RESTORE_DELAY_AFTER_PASTE_MS
        );
    }

    #[test]
    fn owned_global_memory_can_transfer_ownership_after_locking() {
        unsafe {
            let memory = OwnedGlobalMemory::alloc(2).expect("allocate global memory");
            {
                let locked = LockedMemory::<u16>::lock(memory.handle()).expect("lock memory");
                std::ptr::write(locked.as_mut_ptr(), 42);
            }

            let handle = memory.handle();
            memory.transfer_to_clipboard();
            {
                let locked = LockedMemory::<u16>::lock(handle).expect("lock transferred memory");
                assert_eq!(*locked.as_ptr(), 42);
            }
            let _ = GlobalFree(Some(handle));
        }
    }

    #[test]
    fn clipboard_text_must_still_match_before_paste() {
        assert!(clipboard_text_ready_for_paste("识别文本", "识别文本"));
        assert!(!clipboard_text_ready_for_paste("识别文本", "旧剪贴板文本"));
    }

    #[test]
    fn readback_failure_after_successful_write_is_non_fatal() {
        let result = clipboard_write_readback_verdict(
            "识别文本",
            Err("读取剪贴板失败: Thread does not have a clipboard open. (0x8007058A)".to_string()),
        );

        assert_eq!(result, Ok(false));
    }

    #[test]
    fn readback_mismatch_after_successful_write_stays_fatal() {
        let result = clipboard_write_readback_verdict("识别文本", Ok("其他剪贴板文本".to_string()));

        assert!(result.is_err());
    }

    #[test]
    fn empty_output_does_not_signal_output_sent() {
        let mut called = false;
        let result = output_text("", &TypingConfig::default(), || called = true);

        assert!(result.is_ok());
        assert!(!called);
    }

    #[test]
    fn snapshot_limit_skips_oversized_formats_and_keeps_trying_smaller_formats() {
        assert_eq!(
            clipboard_format_snapshot_action(0, 9 * 1024 * 1024, 8 * 1024 * 1024),
            ClipboardFormatSnapshotAction::SkipFormat
        );
        // 单格式超出剩余额度时跳过当前大格式，继续尝试后续小格式（例如 CF_UNICODETEXT）。
        assert_eq!(
            clipboard_format_snapshot_action(7 * 1024 * 1024, 2 * 1024 * 1024, 8 * 1024 * 1024),
            ClipboardFormatSnapshotAction::SkipFormat
        );
        assert_eq!(
            clipboard_format_snapshot_action(7 * 1024 * 1024, 512 * 1024, 8 * 1024 * 1024),
            ClipboardFormatSnapshotAction::TakeFormat
        );
        // 总额度彻底用满后才停止继续读取。
        assert_eq!(
            clipboard_format_snapshot_action(8 * 1024 * 1024, 16, 8 * 1024 * 1024),
            ClipboardFormatSnapshotAction::StopSnapshot
        );
        assert_eq!(
            clipboard_format_snapshot_action(2 * 1024 * 1024, 512 * 1024, 8 * 1024 * 1024),
            ClipboardFormatSnapshotAction::TakeFormat
        );
    }

    #[test]
    fn snapshot_time_budget_stops_enumeration_once_elapsed_reaches_limit() {
        assert!(!snapshot_time_budget_exceeded(
            Duration::from_millis(179),
            CLIPBOARD_SNAPSHOT_TIME_BUDGET
        ));
        assert!(snapshot_time_budget_exceeded(
            CLIPBOARD_SNAPSHOT_TIME_BUDGET,
            CLIPBOARD_SNAPSHOT_TIME_BUDGET
        ));
        assert!(snapshot_time_budget_exceeded(
            Duration::from_millis(250),
            CLIPBOARD_SNAPSHOT_TIME_BUDGET
        ));
    }

    #[test]
    fn restore_after_sequence_change_continues_only_when_unicode_text_is_unchanged() {
        assert_eq!(
            evaluate_restore_after_sequence_change("识别文本", &Ok(Some("识别文本".to_string()))),
            RestoreAfterSeqChange::RestoreUnchangedText
        );
        // 多行润色文本被剪贴板工具规整换行（\n <-> \r\n）时仍视为同一段正文，应继续恢复。
        assert_eq!(
            evaluate_restore_after_sequence_change(
                "第一段\n第二段\n第三段",
                &Ok(Some("第一段\r\n第二段\r\n第三段".to_string()))
            ),
            RestoreAfterSeqChange::RestoreUnchangedText
        );
        assert_eq!(
            evaluate_restore_after_sequence_change(
                "第一段\r\n第二段",
                &Ok(Some("第一段\n第二段".to_string()))
            ),
            RestoreAfterSeqChange::RestoreUnchangedText
        );
        assert_eq!(
            evaluate_restore_after_sequence_change(
                "第一段\n第二段",
                &Ok(Some("第一段\r\n不同内容".to_string()))
            ),
            RestoreAfterSeqChange::SkipTextChanged
        );
        assert_eq!(
            evaluate_restore_after_sequence_change("识别文本", &Ok(Some("用户新复制".to_string()))),
            RestoreAfterSeqChange::SkipTextChanged
        );
        assert_eq!(
            evaluate_restore_after_sequence_change("识别文本", &Ok(None)),
            RestoreAfterSeqChange::SkipNoTextFormat
        );
        assert_eq!(
            evaluate_restore_after_sequence_change("识别文本", &Err("打开剪贴板失败".to_string())),
            RestoreAfterSeqChange::SkipReadFailed
        );
    }

    #[test]
    fn clipboard_snapshot_cache_reuses_matching_sequence_and_evicts_on_mismatch_ttl_or_size() {
        let mut cache = ClipboardSnapshotCache::default();
        let snapshot = ClipboardSnapshot {
            formats: vec![ClipboardFormatBackup {
                format: CF_UNICODETEXT,
                bytes: vec![1, 2, 3, 4],
            }],
            skipped_formats: 3,
            resynthesized_formats: 1,
            total_bytes: 1_024,
        };
        let base = Instant::now();
        cache.store_restored_at(Some(42), snapshot.clone(), base);

        let hit = cache
            .lookup_at(Some(42), 2_048, base + Duration::from_secs(60))
            .expect("cache hit before TTL");
        assert_eq!(hit.formats.len(), 1);
        assert_eq!(hit.total_bytes, 1_024);
        assert_eq!(hit.skipped_formats, 0);
        assert_eq!(hit.resynthesized_formats, 0);

        assert!(cache.entry.is_none(), "命中后快照应移出缓存，等待本次恢复");
        // 序号变化必须立刻淘汰缓存，避免敏感快照继续滞留内存。
        cache.store_restored_at(Some(42), hit, base);
        assert!(cache.lookup_at(Some(43), 2_048, base).is_none());
        assert!(cache.entry.is_none());

        // 超过 5 分钟 TTL 必须淘汰缓存。
        cache.store_restored_at(Some(42), snapshot.clone(), base);
        assert!(cache
            .lookup_at(Some(42), 2_048, base + CLIPBOARD_SNAPSHOT_CACHE_TTL)
            .is_none());
        assert!(cache.entry.is_none());

        // 配置上限缩小导致超出 max_bytes 时立刻淘汰。
        cache.store_restored_at(Some(42), snapshot.clone(), base);
        assert!(cache.lookup_at(Some(42), 512, base).is_none());
        assert!(cache.entry.is_none());

        // 序列号缺失时淘汰缓存。
        cache.store_restored_at(Some(42), snapshot.clone(), base);
        assert!(cache.lookup_at(None, 2_048, base).is_none());
        assert!(cache.entry.is_none());

        // 超过最大缓存体积上限（16 MiB）拒绝缓存并清空旧项。
        cache.store_restored_at(Some(42), snapshot.clone(), base);
        let oversized = ClipboardSnapshot {
            formats: vec![],
            skipped_formats: 0,
            resynthesized_formats: 0,
            total_bytes: CLIPBOARD_SNAPSHOT_CACHE_MAX_BYTES + 1,
        };
        cache.store_restored_at(Some(99), oversized, base);
        assert!(cache.entry.is_none());

        cache.store_restored_at(Some(42), snapshot.clone(), base);
        cache.clear();
        assert!(cache.entry.is_none());
    }

    #[test]
    fn cache_expires_while_idle_and_does_not_repopulate_after_disabling_restore() {
        let mut cache = ClipboardSnapshotCache::default();
        let snapshot = ClipboardSnapshot {
            formats: vec![ClipboardFormatBackup {
                format: CF_UNICODETEXT,
                bytes: vec![65, 0, 0, 0],
            }],
            skipped_formats: 0,
            resynthesized_formats: 0,
            total_bytes: 4,
        };
        let base = Instant::now();
        let later = base + Duration::from_secs(1);
        cache.store_restored_at(Some(1), snapshot.clone(), base);
        cache.store_restored_at(Some(2), snapshot.clone(), later);
        cache.expire_at(base + CLIPBOARD_SNAPSHOT_CACHE_TTL);
        assert_eq!(cache.entry.as_ref().unwrap().sequence_number, 2);
        cache.expire_at(later + CLIPBOARD_SNAPSHOT_CACHE_TTL);
        assert!(cache.entry.is_none());

        for disabled in [
            TypingConfig {
                restore_clipboard_after_paste: false,
                ..Default::default()
            },
            TypingConfig {
                paste_method: "clipboard_only".into(),
                ..Default::default()
            },
        ] {
            cache.apply_settings(&TypingConfig::default());
            cache.store_restored_at(Some(3), snapshot.clone(), base);
            assert!(cache.entry.is_some());
            cache.apply_settings(&disabled);
            assert!(cache.entry.is_none());
            cache.store_restored_at(Some(4), snapshot.clone(), later);
            assert!(cache.entry.is_none());
        }
    }

    #[test]
    fn window_class_name_sanitizer_keeps_safe_ascii_and_bounds_length() {
        assert_eq!(
            sanitize_window_class_name("Chrome_WidgetWin_1"),
            "Chrome_WidgetWin_1"
        );
        assert_eq!(sanitize_window_class_name("   "), "unknown");
        assert_eq!(sanitize_window_class_name("中文类名"), "unknown");
        let long_name = "A".repeat(100);
        assert_eq!(sanitize_window_class_name(&long_name).len(), 64);
    }

    #[test]
    fn known_handle_clipboard_formats_are_not_memory_snapshotted() {
        assert!(is_known_non_memory_clipboard_format(2));
        assert!(is_known_non_memory_clipboard_format(9));
        assert!(is_known_non_memory_clipboard_format(14));
        assert!(!is_known_non_memory_clipboard_format(13));
        assert!(!is_known_non_memory_clipboard_format(15));
        assert!(!is_known_non_memory_clipboard_format(49350));
    }

    #[test]
    fn gdi_object_clipboard_formats_are_not_memory_snapshotted() {
        // CF_GDIOBJFIRST..=CF_GDIOBJLAST 里放的是 GDI 对象句柄，不能当全局内存读取。
        assert!(is_known_non_memory_clipboard_format(0x0300));
        assert!(is_known_non_memory_clipboard_format(0x03FF));
        assert!(!is_known_non_memory_clipboard_format(0x02FF));
        assert!(!is_known_non_memory_clipboard_format(0x0400));
    }

    #[test]
    fn formats_windows_resynthesizes_are_not_reported_as_lost() {
        // 剪贴板里是截图：DIB 已按内存备份，句柄型的 CF_BITMAP/CF_PALETTE 以及
        // 因额度没再读取的 CF_DIBV5，恢复后都能由系统从 DIB 重新合成。
        for skipped in [CF_BITMAP, CF_PALETTE, CF_DIBV5] {
            assert!(is_resynthesized_after_restore(skipped, &[CF_DIB]));
        }
        assert!(is_resynthesized_after_restore(CF_DIB, &[CF_DIBV5]));
        assert!(is_resynthesized_after_restore(CF_TEXT, &[CF_UNICODETEXT]));
    }

    #[test]
    fn formats_without_a_captured_source_still_count_as_lost() {
        // 只备份了文本时，位图族拿不回来。
        assert!(!is_resynthesized_after_restore(
            CF_BITMAP,
            &[CF_UNICODETEXT]
        ));
        // 图元文件互相合成的两种格式都是句柄，一个也备份不了。
        assert!(!is_resynthesized_after_restore(CF_ENHMETAFILE, &[CF_DIB]));
        // 从 ANSI 文本反推 Unicode 会丢字符，不能当作无损恢复。
        assert!(!is_resynthesized_after_restore(CF_UNICODETEXT, &[CF_TEXT]));
        // 应用私有的注册格式没有合成来源。
        assert!(!is_resynthesized_after_restore(
            49350,
            &[CF_DIB, CF_UNICODETEXT]
        ));
    }

    #[test]
    fn paste_delay_counts_from_the_clipboard_write() {
        assert_eq!(
            remaining_paste_delay(120, Duration::from_millis(20)),
            Duration::from_millis(100)
        );
        // 读回校验因剪贴板被占用而重试得比延迟还久时，不再额外等待。
        assert_eq!(
            remaining_paste_delay(120, Duration::from_millis(500)),
            Duration::ZERO
        );
        assert_eq!(remaining_paste_delay(0, Duration::ZERO), Duration::ZERO);
    }

    /// 手工回归都要独占真实系统剪贴板。并行运行会互相覆盖，还可能把对方写入的测试内容
    /// 当成"原内容"恢复回去，所以即使忘了加 `--test-threads=1` 也让它们串行。
    static REAL_CLIPBOARD_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// 测试结束时把用户原来的剪贴板内容放回去；断言失败提前退出时同样生效。
    struct RealClipboardRestore {
        original: ClipboardBackup,
        typing: TypingConfig,
    }

    impl Drop for RealClipboardRestore {
        fn drop(&mut self) {
            let restored = match &self.original {
                ClipboardBackup::Snapshot(snapshot) => {
                    write_clipboard_snapshot_with_retry(snapshot, &self.typing, None).is_ok()
                }
                _ => ClipboardGuard::open().is_ok_and(|_guard| unsafe { EmptyClipboard() }.is_ok()),
            };
            // 断言已经失败时不再叠加 panic，否则进程会直接中止、连失败信息都看不到。
            if !restored && !std::thread::panicking() {
                panic!("restore clipboard");
            }
        }
    }

    /// 记下当前剪贴板内容并返回负责恢复的守卫；内容无法完整恢复时返回 `None`，测试直接跳过。
    fn take_over_real_clipboard(typing: &TypingConfig) -> Option<RealClipboardRestore> {
        let original = read_clipboard_backup_with_retry(typing).expect("snapshot clipboard");
        let fully_restorable = match &original {
            ClipboardBackup::Empty => true,
            ClipboardBackup::Snapshot(snapshot) => snapshot.skipped_formats == 0,
            ClipboardBackup::NonRestorable => false,
        };
        if !fully_restorable {
            eprintln!("skipped: 当前剪贴板内容无法完整恢复，不在其上运行测试。");
            return None;
        }
        Some(RealClipboardRestore {
            original,
            typing: typing.clone(),
        })
    }

    /// 手工回归：会短暂改写真实系统剪贴板（结束时恢复原内容），因此默认不运行。
    ///
    /// 运行：`cargo test --lib real_clipboard -- --ignored --nocapture --test-threads=1`
    #[test]
    #[ignore = "touches the real system clipboard; run manually"]
    fn real_clipboard_open_is_exclusive_and_text_survives_owner_window() {
        let _exclusive = REAL_CLIPBOARD_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let typing = TypingConfig::default();
        let Some(_restore) = take_over_real_clipboard(&typing) else {
            return;
        };

        let text = "VoxType 剪贴板回归 clipboard regression";
        let receipt = write_clipboard_text_verified(text).expect("write and verify text");
        assert!(receipt.readback_verified);
        // 写入用的属主窗口此时已经销毁：内容必须还在。
        assert_eq!(read_clipboard_text().expect("read text back"), text);

        {
            let _guard = ClipboardGuard::open().expect("open clipboard with owner window");
            let opened_by_other_thread = std::thread::spawn(|| unsafe {
                let opened = OpenClipboard(None).is_ok();
                if opened {
                    let _ = CloseClipboard();
                }
                opened
            })
            .join()
            .expect("contending thread");
            // 回归：用 NULL 打开时，这里会"打开成功"并夺走剪贴板，随后本线程读取报
            // ERROR_CLIPBOARD_NOT_OPEN (0x8007058A)。
            assert!(!opened_by_other_thread);
            assert!(unsafe { GetClipboardData(CF_UNICODETEXT) }.is_ok());
        }
    }

    #[test]
    #[ignore = "touches the real system clipboard; run manually"]
    fn real_clipboard_restore_preserves_new_copy_and_accepts_resynthesized_text() {
        let _exclusive = REAL_CLIPBOARD_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let typing = TypingConfig::default();
        let Some(_restore) = take_over_real_clipboard(&typing) else {
            return;
        };
        write_clipboard_text_verified("原内容").unwrap();
        let ClipboardBackup::Snapshot(original) =
            read_clipboard_backup_with_retry(&typing).unwrap()
        else {
            panic!("expected a text snapshot");
        };
        let text = "第一行\n第二行";
        let receipt = write_clipboard_text_verified(text).unwrap();
        let expected = Some((text, receipt.sequence_number));
        write_clipboard_text_verified("新复制的内容").unwrap();
        assert!(matches!(
            write_clipboard_snapshot_with_retry(&original, &typing, expected),
            Ok(super::SnapshotRestore::Skipped(
                RestoreAfterSeqChange::SkipTextChanged
            ))
        ));
        assert_eq!(read_clipboard_text().unwrap(), "新复制的内容");
        write_clipboard_text_verified("第一行\r\n第二行").unwrap();
        assert!(matches!(
            write_clipboard_snapshot_with_retry(&original, &typing, expected),
            Ok(super::SnapshotRestore::Restored(_))
        ));
        assert_eq!(read_clipboard_text().unwrap(), "原内容");
    }

    /// 手工回归：验证"截图在剪贴板里"时快照不再误报丢失，且恢复后位图句柄格式仍可用。
    ///
    /// 运行：`cargo test --lib real_clipboard -- --ignored --nocapture --test-threads=1`
    #[test]
    #[ignore = "touches the real system clipboard; run manually"]
    fn real_clipboard_image_snapshot_restores_bitmap_through_synthesis() {
        let _exclusive = REAL_CLIPBOARD_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let typing = TypingConfig::default();
        let Some(_restore) = take_over_real_clipboard(&typing) else {
            return;
        };

        // 2x2 的 32 位 DIB：40 字节 BITMAPINFOHEADER + 16 字节像素。
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&2i32.to_le_bytes());
        dib.extend_from_slice(&2i32.to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&32u16.to_le_bytes());
        dib.extend_from_slice(&0u32.to_le_bytes());
        dib.extend_from_slice(&16u32.to_le_bytes());
        dib.extend_from_slice(&[0u8; 16]);
        dib.extend_from_slice(&[0x7Fu8; 16]);
        let image_only = ClipboardSnapshot {
            total_bytes: dib.len(),
            formats: vec![ClipboardFormatBackup {
                format: CF_DIB,
                bytes: dib,
            }],
            skipped_formats: 0,
            resynthesized_formats: 0,
        };
        write_clipboard_snapshot_with_retry(&image_only, &typing, None)
            .expect("put image on clipboard");

        let ClipboardBackup::Snapshot(snapshot) =
            read_clipboard_backup_with_retry(&typing).expect("snapshot image clipboard")
        else {
            panic!("image clipboard should produce a snapshot");
        };
        // 系统枚举时会带上合成出来的 CF_BITMAP；它是句柄，备份不了，但不应算丢失。
        assert!(snapshot.formats.iter().any(|item| item.format == CF_DIB));
        assert!(snapshot.resynthesized_formats >= 1);
        assert_eq!(snapshot.skipped_formats, 0);

        write_clipboard_snapshot_with_retry(&snapshot, &typing, None)
            .expect("restore image snapshot");
        {
            let _guard = ClipboardGuard::open().expect("open clipboard");
            assert!(unsafe { IsClipboardFormatAvailable(CF_BITMAP) }.is_ok());
            assert!(unsafe { GetClipboardData(CF_BITMAP) }.is_ok());
        }
    }

    #[test]
    fn only_partial_restore_warning_is_quiet() {
        assert!(is_quiet_output_warning_code(Some(
            WARNING_CLIPBOARD_PARTIAL_RESTORE
        )));
        assert!(!is_quiet_output_warning_code(Some(
            WARNING_CLIPBOARD_NON_RESTORABLE
        )));
        assert!(!is_quiet_output_warning_code(None));
    }

    #[test]
    fn pre_paste_readback_is_skipped_only_when_verified_sequence_is_unchanged() {
        let verified = ClipboardWriteReceipt {
            written_at: Instant::now(),
            sequence_number: Some(42),
            readback_verified: true,
        };
        assert!(should_skip_pre_paste_readback(&verified, Some(42)));
        assert!(!should_skip_pre_paste_readback(&verified, Some(43)));
        assert!(!should_skip_pre_paste_readback(&verified, None));

        let unverified = ClipboardWriteReceipt {
            written_at: Instant::now(),
            sequence_number: Some(42),
            readback_verified: false,
        };
        assert!(!should_skip_pre_paste_readback(&unverified, Some(42)));

        let missing_seq = ClipboardWriteReceipt {
            written_at: Instant::now(),
            sequence_number: None,
            readback_verified: true,
        };
        assert!(!should_skip_pre_paste_readback(&missing_seq, Some(42)));
        assert!(!should_skip_pre_paste_readback(&missing_seq, None));
    }

    #[test]
    fn changed_or_missing_sequence_requires_locked_text_comparison() {
        assert!(clipboard_sequence_matches(Some(100), Some(100)));
        assert!(!clipboard_sequence_matches(Some(100), Some(101)));
        assert!(!clipboard_sequence_matches(Some(100), Some(99)));
        // 缺少有效序号时也必须核对文本，不能盲目清空。
        assert!(!clipboard_sequence_matches(None, Some(100)));
        assert!(!clipboard_sequence_matches(Some(100), None));
        assert!(!clipboard_sequence_matches(None, None));
    }

    #[test]
    fn snapshot_preallocation_rejects_empty_snapshot_or_empty_format_before_opening_clipboard() {
        let empty = ClipboardSnapshot {
            formats: Vec::new(),
            skipped_formats: 0,
            resynthesized_formats: 0,
            total_bytes: 0,
        };
        assert!(prepare_clipboard_snapshot_memories(&empty).is_err());

        let with_empty_format = ClipboardSnapshot {
            formats: vec![
                ClipboardFormatBackup {
                    format: CF_UNICODETEXT,
                    bytes: vec![0x41, 0x00, 0x00, 0x00],
                },
                ClipboardFormatBackup {
                    format: CF_TEXT,
                    bytes: Vec::new(),
                },
            ],
            skipped_formats: 0,
            resynthesized_formats: 0,
            total_bytes: 4,
        };
        assert!(prepare_clipboard_snapshot_memories(&with_empty_format).is_err());

        let valid = ClipboardSnapshot {
            formats: vec![ClipboardFormatBackup {
                format: CF_UNICODETEXT,
                bytes: vec![0x41, 0x00, 0x00, 0x00],
            }],
            skipped_formats: 0,
            resynthesized_formats: 0,
            total_bytes: 4,
        };
        let prepared = prepare_clipboard_snapshot_memories(&valid).expect("preallocate snapshot");
        assert_eq!(prepared.len(), 1);
        assert_eq!(prepared[0].0, CF_UNICODETEXT);

        // 空快照必须在重试前直接失败，不触发等待重试。
        let slow_retry_typing = TypingConfig {
            clipboard_open_retry_count: 5,
            clipboard_open_retry_interval_ms: 500,
            ..TypingConfig::default()
        };
        let started = Instant::now();
        assert!(write_clipboard_snapshot_with_retry(&empty, &slow_retry_typing, None).is_err());
        assert!(started.elapsed() < Duration::from_millis(200));
    }
}
