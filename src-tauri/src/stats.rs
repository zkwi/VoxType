use chrono::{DateTime, Duration, Local};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

const STATS_FILE_NAME: &str = "voice_input_stats.jsonl";
const HISTORY_LIMIT: usize = 30;
const RECENT_RETENTION_DAYS: i64 = 8;
const RECENT_PRUNE_THRESHOLD: usize = 2_048;

static STATS_CACHE: Mutex<StatsCache> = Mutex::new(StatsCache::new());

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UsageStats {
    pub session_count: u64,
    pub total_seconds: f64,
    pub total_chars: u64,
    pub total_minutes_int: u32,
    pub avg_chars_per_minute: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DailyUsageStats {
    pub day: String,
    pub stats: UsageStats,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatsSnapshot {
    pub path: String,
    pub recent_24h: UsageStats,
    pub recent_7d: UsageStats,
    pub total: UsageStats,
    pub by_day: Vec<DailyUsageStats>,
    pub history: Vec<HistoryEvent>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HistoryEvent {
    pub created_at: String,
    pub duration_seconds: f64,
    pub text_chars: u32,
}

#[derive(Debug, Deserialize)]
struct RawEvent {
    created_at: String,
    duration_seconds: Option<f64>,
    text_chars: Option<u32>,
}

#[derive(Debug, Clone)]
struct ParsedEvent {
    created_at: DateTime<Local>,
    duration_seconds: f64,
    text_chars: u32,
}

impl UsageStats {
    fn from_totals(session_count: u64, total_seconds: f64, total_chars: u64) -> Self {
        let total_minutes_int = (total_seconds / 60.0).floor() as u32;
        let avg_chars_per_minute = if total_seconds <= 0.0 {
            0.0
        } else {
            total_chars as f64 / (total_seconds / 60.0)
        };
        Self {
            session_count,
            total_seconds,
            total_chars,
            total_minutes_int,
            avg_chars_per_minute,
        }
    }

    fn from_events<'a>(events: impl Iterator<Item = &'a ParsedEvent>) -> Self {
        let mut session_count = 0_u64;
        let mut total_seconds = 0.0_f64;
        let mut total_chars = 0_u64;
        for event in events {
            session_count += 1;
            total_seconds += event.duration_seconds.max(0.0);
            total_chars += u64::from(event.text_chars);
        }
        Self::from_totals(session_count, total_seconds, total_chars)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FileStamp {
    Missing,
    Present {
        len: u64,
        modified: Option<SystemTime>,
    },
}

fn file_stamp(path: &Path) -> FileStamp {
    match std::fs::metadata(path) {
        Ok(metadata) => FileStamp::Present {
            len: metadata.len(),
            modified: metadata.modified().ok(),
        },
        Err(_) => FileStamp::Missing,
    }
}

struct CachedStats {
    path: PathBuf,
    stamp: FileStamp,
    total_count: u64,
    total_seconds: f64,
    total_chars: u64,
    recent_events: Vec<ParsedEvent>,
    /// 仅当加载或裁剪时丢弃过早于该时间点的事件时为 Some，用于时钟回拨保护。
    dropped_before: Option<DateTime<Local>>,
    history_tail: VecDeque<ParsedEvent>,
}

impl CachedStats {
    fn from_events(
        path: PathBuf,
        stamp: FileStamp,
        events: Vec<ParsedEvent>,
        now: DateTime<Local>,
    ) -> Self {
        let retention_start = now - Duration::days(RECENT_RETENTION_DAYS);
        let mut total_count = 0_u64;
        let mut total_seconds = 0.0_f64;
        let mut total_chars = 0_u64;
        let mut recent_events = Vec::new();
        let mut dropped_before = None;
        let mut history_tail = VecDeque::with_capacity(HISTORY_LIMIT);

        for event in events {
            total_count += 1;
            total_seconds += event.duration_seconds.max(0.0);
            total_chars += u64::from(event.text_chars);
            if history_tail.len() == HISTORY_LIMIT {
                history_tail.pop_front();
            }
            history_tail.push_back(event.clone());
            if event.created_at >= retention_start {
                recent_events.push(event);
            } else {
                dropped_before = Some(retention_start);
            }
        }

        Self {
            path,
            stamp,
            total_count,
            total_seconds,
            total_chars,
            recent_events,
            dropped_before,
            history_tail,
        }
    }

    fn covers_snapshot_window(&self, now: DateTime<Local>) -> bool {
        let Some(cutoff) = self.dropped_before else {
            return true;
        };
        let recent_7d_start = now - Duration::days(7);
        let oldest_by_day = (now - Duration::days(6)).date_naive();
        cutoff <= recent_7d_start && cutoff.date_naive() < oldest_by_day
    }

    fn push_event(&mut self, event: ParsedEvent, new_stamp: FileStamp, now: DateTime<Local>) {
        self.total_count += 1;
        self.total_seconds += event.duration_seconds.max(0.0);
        self.total_chars += u64::from(event.text_chars);
        if self.history_tail.len() == HISTORY_LIMIT {
            self.history_tail.pop_front();
        }
        self.history_tail.push_back(event.clone());
        self.recent_events.push(event);
        self.stamp = new_stamp;

        if self.recent_events.len() > RECENT_PRUNE_THRESHOLD {
            let prune_cutoff = now - Duration::days(RECENT_RETENTION_DAYS);
            let before = self.recent_events.len();
            self.recent_events
                .retain(|item| item.created_at >= prune_cutoff);
            if self.recent_events.len() < before {
                self.dropped_before = Some(
                    self.dropped_before
                        .map_or(prune_cutoff, |prev| prev.max(prune_cutoff)),
                );
            }
        }
    }

    fn build_snapshot(&self, now: DateTime<Local>) -> StatsSnapshot {
        build_snapshot_from_parts(
            &self.path,
            &self.recent_events,
            UsageStats::from_totals(self.total_count, self.total_seconds, self.total_chars),
            self.history_tail.iter().rev(),
            now,
        )
    }
}

struct StatsCache {
    entry: Option<CachedStats>,
    #[cfg(test)]
    full_parse_count: usize,
}

impl StatsCache {
    const fn new() -> Self {
        Self {
            entry: None,
            #[cfg(test)]
            full_parse_count: 0,
        }
    }

    fn invalidate(&mut self) {
        self.entry = None;
    }

    fn reload(&mut self, path: &Path, now: DateTime<Local>) -> &CachedStats {
        let stamp = file_stamp(path);
        let events = read_events(path);
        #[cfg(test)]
        {
            self.full_parse_count += 1;
        }
        self.entry = Some(CachedStats::from_events(
            path.to_path_buf(),
            stamp,
            events,
            now,
        ));
        self.entry.as_ref().expect("stats cache just populated")
    }

    fn load_snapshot_at(&mut self, path: &Path, now: DateTime<Local>) -> StatsSnapshot {
        let stamp = file_stamp(path);
        let cache_hit = self.entry.as_ref().is_some_and(|cached| {
            cached.path == path && cached.stamp == stamp && cached.covers_snapshot_window(now)
        });
        if cache_hit {
            return self
                .entry
                .as_ref()
                .expect("stats cache verified present")
                .build_snapshot(now);
        }
        self.reload(path, now).build_snapshot(now)
    }

    fn event_count(&mut self, path: &Path) -> usize {
        let stamp = file_stamp(path);
        if let Some(cached) = self.entry.as_ref() {
            if cached.path == path && cached.stamp == stamp {
                return cached.total_count as usize;
            }
        }
        self.reload(path, Local::now()).total_count as usize
    }

    fn append_event_at(
        &mut self,
        path: &Path,
        text: &str,
        duration_seconds: f64,
        now: DateTime<Local>,
    ) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|err| format!("创建统计目录失败: {}", err))?;
        }
        let pre_stamp = file_stamp(path);
        let cache_matches = self
            .entry
            .as_ref()
            .is_some_and(|cached| cached.path == path && cached.stamp == pre_stamp);

        let created_at_str = now.format("%Y-%m-%dT%H:%M:%S").to_string();
        let safe_duration = if duration_seconds.is_finite() {
            duration_seconds.max(0.0)
        } else {
            0.0
        };
        let rounded_duration = (safe_duration * 100.0).round() / 100.0;
        let text_chars = count_text_chars(text);
        let event = json!({
            "created_at": created_at_str,
            "duration_seconds": rounded_duration,
            "text_chars": text_chars,
        });
        {
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map_err(|err| format!("打开统计文件失败: {}", err))?;
            writeln!(file, "{}", event).map_err(|err| format!("写入统计文件失败: {}", err))?;
            file.flush()
                .map_err(|err| format!("刷新统计文件失败: {}", err))?;
        }

        let post_stamp = file_stamp(path);
        if cache_matches {
            if let Some(cached) = self.entry.as_mut() {
                if let Some(created_at) = parse_local_timestamp(&created_at_str) {
                    cached.push_event(
                        ParsedEvent {
                            created_at,
                            duration_seconds: rounded_duration,
                            text_chars,
                        },
                        post_stamp,
                        now,
                    );
                } else {
                    cached.stamp = post_stamp;
                }
            }
        } else {
            self.invalidate();
        }
        Ok(())
    }
}

pub fn stats_path() -> PathBuf {
    let candidates = stats_path_candidates();
    for candidate in &candidates {
        if candidate.exists() {
            return dunce::simplified(candidate).to_path_buf();
        }
    }
    let fallback = new_stats_file_path(
        crate::config::is_development_layout(),
        candidates.first().cloned(),
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf())),
    );
    dunce::simplified(&fallback).to_path_buf()
}

/// 还没有统计文件时，新文件建在哪里。
///
/// 安装版被开机自启动拉起时，工作目录是系统目录，往那里写会一直失败，统计也就永远记不上。
/// 所以安装版固定建在程序所在目录，和从快捷方式启动时的位置一致；开发时仍放在工作目录。
fn new_stats_file_path(
    development_layout: bool,
    working_dir_candidate: Option<PathBuf>,
    exe_dir: Option<PathBuf>,
) -> PathBuf {
    let beside_exe = exe_dir.map(|dir| dir.join(STATS_FILE_NAME));
    let preferred = if development_layout {
        working_dir_candidate.or(beside_exe)
    } else {
        beside_exe.or(working_dir_candidate)
    };
    preferred.unwrap_or_else(|| PathBuf::from(STATS_FILE_NAME))
}

fn stats_path_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(STATS_FILE_NAME));
        candidates.push(cwd.join("..").join(STATS_FILE_NAME));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(STATS_FILE_NAME));
            candidates.push(dir.join("..").join("..").join("..").join(STATS_FILE_NAME));
            candidates.push(
                dir.join("..")
                    .join("..")
                    .join("..")
                    .join("..")
                    .join("..")
                    .join(STATS_FILE_NAME),
            );
        }
    }
    candidates
}

pub fn load_stats_snapshot() -> StatsSnapshot {
    let path = stats_path();
    let mut cache = STATS_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.load_snapshot_at(&path, Local::now())
}

#[cfg(test)]
fn build_stats_snapshot(
    path: &Path,
    events: &[ParsedEvent],
    now: DateTime<Local>,
) -> StatsSnapshot {
    build_snapshot_from_parts(
        path,
        events,
        UsageStats::from_events(events.iter()),
        events.iter().rev().take(HISTORY_LIMIT),
        now,
    )
}

fn build_snapshot_from_parts<'a>(
    path: &Path,
    window_events: &[ParsedEvent],
    total: UsageStats,
    history_events: impl Iterator<Item = &'a ParsedEvent>,
    now: DateTime<Local>,
) -> StatsSnapshot {
    let recent_24h_start = now - Duration::hours(24);
    let recent_7d_start = now - Duration::days(7);
    let recent_24h = UsageStats::from_events(
        window_events
            .iter()
            .filter(|event| event.created_at >= recent_24h_start),
    );
    let recent_7d = UsageStats::from_events(
        window_events
            .iter()
            .filter(|event| event.created_at >= recent_7d_start),
    );

    let mut by_day = Vec::with_capacity(7);
    for offset in (0..7).rev() {
        let day = (now - Duration::days(offset)).date_naive();
        let day_key = day.to_string();
        let stats = UsageStats::from_events(
            window_events
                .iter()
                .filter(|event| event.created_at.date_naive() == day),
        );
        by_day.push(DailyUsageStats {
            day: day_key,
            stats,
        });
    }

    let history = history_events
        .map(|event| HistoryEvent {
            created_at: event.created_at.format("%Y-%m-%d %H:%M:%S").to_string(),
            duration_seconds: event.duration_seconds,
            text_chars: event.text_chars,
        })
        .collect();

    StatsSnapshot {
        path: path.display().to_string(),
        recent_24h,
        recent_7d,
        total,
        by_day,
        history,
    }
}

pub fn stats_event_count() -> usize {
    let path = stats_path();
    let mut cache = STATS_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.event_count(&path)
}

pub fn clear_stats() -> Result<(), String> {
    let mut cache = STATS_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let result = clear_stats_paths(&stats_path_candidates());
    cache.invalidate();
    result
}

fn clear_stats_paths(paths: &[PathBuf]) -> Result<(), String> {
    let mut cleared = Vec::new();
    for path in paths {
        let path = dunce::simplified(path).to_path_buf();
        if cleared
            .iter()
            .any(|cleared_path: &PathBuf| cleared_path == &path)
        {
            continue;
        }
        if path.exists() {
            std::fs::remove_file(&path).map_err(|err| format!("清空统计数据失败: {}", err))?;
        }
        cleared.push(path);
    }
    Ok(())
}

pub fn append_event(text: &str, duration_seconds: f64) -> Result<(), String> {
    let path = stats_path();
    let mut cache = STATS_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.append_event_at(&path, text, duration_seconds, Local::now())
}

fn count_text_chars(text: &str) -> u32 {
    text.split_whitespace().collect::<String>().chars().count() as u32
}

fn parse_local_timestamp(raw: &str) -> Option<DateTime<Local>> {
    chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%dT%H:%M:%S")
        .ok()
        .and_then(|value| value.and_local_timezone(Local).single())
}

fn read_events(path: &Path) -> Vec<ParsedEvent> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };

    text.lines()
        .filter_map(|line| serde_json::from_str::<RawEvent>(line).ok())
        .filter_map(|raw| {
            let created_at = parse_local_timestamp(&raw.created_at)?;
            Some(ParsedEvent {
                created_at,
                duration_seconds: raw.duration_seconds.unwrap_or(0.0),
                text_chars: raw.text_chars.unwrap_or(0),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        build_stats_snapshot, clear_stats_paths, new_stats_file_path, parse_local_timestamp,
        read_events, ParsedEvent, StatsCache,
    };
    use chrono::{Duration, Local};
    use serde_json::json;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn cumulative_stats_include_events_outside_the_recent_windows_and_history_limit() {
        let now = Local::now();
        let events = (0..32)
            .map(|index| ParsedEvent {
                created_at: now - Duration::days(40 - index),
                duration_seconds: 15.0,
                text_chars: 20,
            })
            .collect::<Vec<_>>();
        let snapshot = build_stats_snapshot(Path::new("stats.jsonl"), &events, now);

        assert_eq!(snapshot.recent_24h.session_count, 0);
        assert_eq!(snapshot.recent_7d.total_chars, 0);
        assert_eq!(snapshot.history.len(), 30);
        assert_eq!(snapshot.total.session_count, 32);
        assert_eq!(snapshot.total.total_chars, 640);
        assert_eq!(snapshot.total.total_seconds, 480.0);
        assert_eq!(snapshot.total.avg_chars_per_minute, 80.0);
    }

    #[test]
    fn installed_app_creates_stats_beside_the_executable() {
        // 回归：开机自启动拉起时工作目录是系统目录，此前新统计文件会落到那里而写入失败。
        let path = new_stats_file_path(
            false,
            Some(PathBuf::from(
                r"C:\Windows\System32\voice_input_stats.jsonl",
            )),
            Some(PathBuf::from(r"C:\Users\Alice\AppData\Local\VoxType")),
        );

        assert_eq!(
            path,
            PathBuf::from(r"C:\Users\Alice\AppData\Local\VoxType\voice_input_stats.jsonl")
        );
    }

    #[test]
    fn development_run_keeps_stats_in_the_working_directory() {
        let path = new_stats_file_path(
            true,
            Some(PathBuf::from(r"C:\repo\src-tauri\voice_input_stats.jsonl")),
            Some(PathBuf::from(r"C:\repo\src-tauri\target\debug")),
        );

        assert_eq!(
            path,
            PathBuf::from(r"C:\repo\src-tauri\voice_input_stats.jsonl")
        );
    }

    #[test]
    fn stats_path_still_resolves_when_no_directory_is_known() {
        assert_eq!(
            new_stats_file_path(false, None, None),
            PathBuf::from("voice_input_stats.jsonl")
        );
    }

    struct TempStatsDir {
        dir: PathBuf,
    }

    impl TempStatsDir {
        fn new() -> Self {
            let suffix = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "voxtype_stats_clear_{}_{}",
                std::process::id(),
                suffix
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self { dir }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.dir.join(name)
        }
    }

    impl Drop for TempStatsDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn clear_stats_removes_all_existing_candidate_files() {
        let fixture = TempStatsDir::new();
        let primary = fixture.path("primary.jsonl");
        let fallback = fixture.path("fallback.jsonl");
        std::fs::write(&primary, "{}\n").unwrap();
        std::fs::write(&fallback, "{}\n").unwrap();

        clear_stats_paths(&[primary.clone(), fallback.clone(), primary.clone()]).unwrap();

        assert!(!primary.exists());
        assert!(!fallback.exists());
    }

    #[test]
    fn stats_cache_updates_incrementally_and_matches_full_parse_across_date_rollover() {
        let fixture = TempStatsDir::new();
        let path = fixture.path("voice_input_stats.jsonl");

        // 选在月末 23:55，便于验证跨午夜、跨周和跨月滚转时与全量解析完全一致。
        let base_now = parse_local_timestamp("2026-01-31T23:55:00").unwrap();
        let mut initial_lines = String::new();
        for days_ago in [35_i64, 15, 7, 2, 1, 0] {
            let ts = (base_now - Duration::days(days_ago))
                .format("%Y-%m-%dT%H:%M:%S")
                .to_string();
            let line = json!({
                "created_at": ts,
                "duration_seconds": 12.34,
                "text_chars": 25,
            });
            initial_lines.push_str(&line.to_string());
            initial_lines.push('\n');
        }
        std::fs::write(&path, initial_lines).unwrap();

        let mut cache = StatsCache::new();
        let snap0 = cache.load_snapshot_at(&path, base_now);
        assert_eq!(cache.full_parse_count, 1);
        assert_eq!(
            snap0,
            build_stats_snapshot(&path, &read_events(&path), base_now)
        );
        assert_eq!(cache.event_count(&path), 6);
        assert_eq!(cache.full_parse_count, 1);

        // 增量追加一条 23:59:30 的记录：不触发全量重读，且与全量解析一致。
        let append_t1 = parse_local_timestamp("2026-01-31T23:59:30").unwrap();
        cache
            .append_event_at(&path, "你好 世界", 4.567, append_t1)
            .unwrap();
        let snap1 = cache.load_snapshot_at(&path, append_t1);
        assert_eq!(cache.full_parse_count, 1);
        assert_eq!(
            snap1,
            build_stats_snapshot(&path, &read_events(&path), append_t1)
        );
        assert_eq!(cache.event_count(&path), 7);

        // 跨午夜进入 2 月 1 日并再追加一条：无需全量重读，by_day 与 24h/7d 精确滚转。
        let append_t2 = parse_local_timestamp("2026-02-01T00:05:00").unwrap();
        cache
            .append_event_at(&path, "次日输入", 8.2, append_t2)
            .unwrap();
        let snap2 = cache.load_snapshot_at(&path, append_t2);
        assert_eq!(cache.full_parse_count, 1);
        assert_eq!(
            snap2,
            build_stats_snapshot(&path, &read_events(&path), append_t2)
        );
        assert_eq!(snap2.by_day.last().unwrap().day, "2026-02-01");
        assert_eq!(snap2.by_day.last().unwrap().stats.session_count, 1);

        // 跨周和跨月（+35 天）查询：recent_24h/recent_7d/by_day 全部自然清零，total 与 history 仍一致。
        let next_month = parse_local_timestamp("2026-03-08T10:00:00").unwrap();
        let snap3 = cache.load_snapshot_at(&path, next_month);
        assert_eq!(cache.full_parse_count, 1);
        assert_eq!(
            snap3,
            build_stats_snapshot(&path, &read_events(&path), next_month)
        );
        assert_eq!(snap3.recent_24h.session_count, 0);
        assert_eq!(snap3.recent_7d.session_count, 0);
        assert_eq!(snap3.total.session_count, 8);
    }

    #[test]
    fn stats_cache_reloads_on_external_change_clear_path_switch_and_clock_rollback() {
        let fixture = TempStatsDir::new();
        let path_a = fixture.path("a.jsonl");
        let path_b = fixture.path("b.jsonl");
        let t0 = parse_local_timestamp("2026-05-10T12:00:00").unwrap();

        let mut cache = StatsCache::new();
        // 文件尚不存在时缓存 Missing，首次 append 可直接增量命中。
        let empty = cache.load_snapshot_at(&path_a, t0);
        assert_eq!(empty.total.session_count, 0);
        assert_eq!(cache.full_parse_count, 1);

        cache.append_event_at(&path_a, "首条记录", 3.0, t0).unwrap();
        let after_append = cache.load_snapshot_at(&path_a, t0);
        assert_eq!(after_append.total.session_count, 1);
        assert_eq!(cache.full_parse_count, 1);

        // 外部修改文件（长度变化）应自动失效并重载。
        let extra = format!(
            "{}\n{}\n",
            json!({"created_at": "2026-04-01T10:00:00", "duration_seconds": 10.0, "text_chars": 10}),
            json!({"created_at": "2026-05-10T12:00:00", "duration_seconds": 3.0, "text_chars": 4}),
        );
        std::fs::write(&path_a, extra).unwrap();
        let reloaded = cache.load_snapshot_at(&path_a, t0);
        assert_eq!(cache.full_parse_count, 2);
        assert_eq!(reloaded.total.session_count, 2);

        // 时钟回拨到早于裁剪边界时应回退全量重载，保证窗口精确。
        let rolled_back = parse_local_timestamp("2026-04-05T12:00:00").unwrap();
        let back_snap = cache.load_snapshot_at(&path_a, rolled_back);
        assert_eq!(cache.full_parse_count, 3);
        assert_eq!(
            back_snap,
            build_stats_snapshot(&path_a, &read_events(&path_a), rolled_back)
        );

        // 切换路径应触发重载。
        std::fs::write(
            &path_b,
            format!(
                "{}\n",
                json!({"created_at": "2026-05-10T12:00:00", "duration_seconds": 5.0, "text_chars": 9})
            ),
        )
        .unwrap();
        let snap_b = cache.load_snapshot_at(&path_b, t0);
        assert_eq!(cache.full_parse_count, 4);
        assert_eq!(snap_b.total.total_chars, 9);

        // 清空并 invalidate 后返回空快照。
        clear_stats_paths(std::slice::from_ref(&path_b)).unwrap();
        cache.invalidate();
        let cleared = cache.load_snapshot_at(&path_b, t0);
        assert_eq!(cache.full_parse_count, 5);
        assert_eq!(cleared.total.session_count, 0);
    }
}
