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
      canConfirm: () => false,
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
      canConfirm: () => false,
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
});
