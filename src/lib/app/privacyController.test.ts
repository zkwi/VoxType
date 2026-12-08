import { describe, expect, it, vi } from "vitest";
import { createPrivacyController } from "./privacyController.svelte";

describe("privacy controller", () => {
  it("surfaces an error ActionNotice when any clear action fails", async () => {
    let statusMessage = "";
    const showActionNotice = vi.fn();
    const refreshStats = vi.fn(async () => {});
    const refreshAutoHotwordStatus = vi.fn(async () => {});

    const privacy = createPrivacyController({
      t: (key) => key,
      safeInvoke: async (command) => {
        statusMessage = `failed:${command}`;
        return null;
      },
      getStatusMessage: () => statusMessage,
      showActionNotice,
      requestConfirm: async () => true,
      refreshStats,
      refreshAutoHotwordStatus,
    });

    await privacy.clearRecentContext();
    expect(showActionNotice).toHaveBeenLastCalledWith("failed:clear_recent_context", "error");

    await privacy.clearAutoHotwordHistory();
    expect(showActionNotice).toHaveBeenLastCalledWith("failed:clear_hotword_history", "error");

    await privacy.clearUsageStats();
    expect(showActionNotice).toHaveBeenLastCalledWith("failed:clear_usage_stats", "error");

    expect(refreshStats).not.toHaveBeenCalled();
    expect(refreshAutoHotwordStatus).not.toHaveBeenCalled();
  });

  it("shows a success ActionNotice and refreshes dependent state when clear actions succeed", async () => {
    const showActionNotice = vi.fn();
    const refreshStats = vi.fn(async () => {});
    const refreshAutoHotwordStatus = vi.fn(async () => {});

    const privacy = createPrivacyController({
      t: (key) => key,
      safeInvoke: async <T>(command: string) => {
        if (command === "get_local_data_status") return null;
        return { message: "ok" } as T;
      },
      getStatusMessage: () => "",
      showActionNotice,
      requestConfirm: async () => true,
      refreshStats,
      refreshAutoHotwordStatus,
    });

    await privacy.clearRecentContext();
    expect(showActionNotice).toHaveBeenLastCalledWith("privacyRecentContextCleared", "success");

    await privacy.clearAutoHotwordHistory();
    expect(showActionNotice).toHaveBeenLastCalledWith("autoHotwordsHistoryCleared", "success");
    expect(refreshAutoHotwordStatus).toHaveBeenCalledTimes(1);

    await privacy.clearUsageStats();
    expect(showActionNotice).toHaveBeenLastCalledWith("privacyUsageStatsCleared", "success");
    expect(refreshStats).toHaveBeenCalledTimes(1);
  });

  it("aborts clear actions without invoking IPC when the in-app confirmation dialog is cancelled", async () => {
    const safeInvoke = vi.fn(async () => null);
    const requestConfirm = vi.fn(async () => false);

    const privacy = createPrivacyController({
      t: (key) => key,
      safeInvoke,
      getStatusMessage: () => "",
      showActionNotice: vi.fn(),
      requestConfirm,
      refreshStats: vi.fn(async () => {}),
      refreshAutoHotwordStatus: vi.fn(async () => {}),
    });

    await privacy.clearRecentContext();
    await privacy.clearAutoHotwordHistory();
    await privacy.clearUsageStats();

    expect(requestConfirm).toHaveBeenCalledTimes(3);
    expect(safeInvoke).not.toHaveBeenCalled();
  });

  it("shows light feedback only on manual refreshStatus(true) and stays silent on initial load", async () => {
    const showActionNotice = vi.fn();
    let nextResult: unknown = {
      config_path: "config.toml",
      log_path: "voice_input.log",
      recent_context_enabled: false,
      recent_context_count: 0,
      auto_hotwords_enabled: false,
      auto_hotword_entry_count: 0,
      auto_hotword_total_chars: 0,
      stats_event_count: 0,
      screen_context_enabled: true,
      llm_post_edit_enabled: false,
      restore_clipboard_after_paste: true,
    };

    const privacy = createPrivacyController({
      t: (key) => key,
      safeInvoke: async <T>() => nextResult as T | null,
      getStatusMessage: () => "",
      showActionNotice,
      requestConfirm: async () => true,
      refreshStats: vi.fn(async () => {}),
      refreshAutoHotwordStatus: vi.fn(async () => {}),
    });

    await privacy.refreshStatus(false);
    expect(showActionNotice).not.toHaveBeenCalled();

    await privacy.refreshStatus(true);
    expect(showActionNotice).toHaveBeenLastCalledWith("statusRefreshed", "success");

    nextResult = null;
    await privacy.refreshStatus(true);
    expect(showActionNotice).toHaveBeenLastCalledWith("statusRefreshFailed", "error");
    expect(privacy.refreshing).toBe(false);
  });

  it("ignores repeated clear triggers while a confirmation dialog is already pending", async () => {
    let resolveConfirm!: (value: boolean) => void;
    const requestConfirm = vi.fn(
      () =>
        new Promise<boolean>((resolve) => {
          resolveConfirm = resolve;
        }),
    );
    const safeInvoke = vi.fn(async () => ({ message: "ok" }));

    const privacy = createPrivacyController({
      t: (key) => key,
      safeInvoke: safeInvoke as never,
      getStatusMessage: () => "",
      showActionNotice: vi.fn(),
      requestConfirm,
      refreshStats: vi.fn(async () => {}),
      refreshAutoHotwordStatus: vi.fn(async () => {}),
    });

    const first = privacy.clearRecentContext();
    const duplicate = privacy.clearRecentContext();
    expect(requestConfirm).toHaveBeenCalledTimes(1);

    resolveConfirm(false);
    await Promise.all([first, duplicate]);
    expect(safeInvoke).not.toHaveBeenCalled();
  });
});
