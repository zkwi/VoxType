import { describe, expect, it, vi } from "vitest";
import { fallbackConfig } from "$lib/app/defaults";
import { clonePlain } from "$lib/utils/config";
import { createWindowController } from "./windowController.svelte";

describe("window controller close-to-tray dialog", () => {
  it("cancels the dialog without hiding the window or persisting notice_shown", () => {
    const safeInvoke = vi.fn(async () => null);
    const config = clonePlain(fallbackConfig);

    const windows = createWindowController({
      getConfig: () => config,
      applyLoadedConfig: vi.fn(),
      safeInvoke,
      retryFailedSave: async () => null,
      discardUnsavedChanges: vi.fn(),
    });

    windows.showClosePrompt({ first_time: true, behavior: "close_to_tray" });
    expect(windows.closePromptVisible).toBe(true);
    expect(windows.closePromptBehavior).toBe("close_to_tray");
    expect(windows.closePromptFirstTime).toBe(true);

    windows.cancelClosePrompt();
    expect(windows.closePromptVisible).toBe(false);
    expect(safeInvoke).not.toHaveBeenCalled();
  });

  it("branches persistence between first-time close_to_tray and ask_every_time on confirm", async () => {
    const safeInvoke = vi.fn(async () => null);
    const config = clonePlain(fallbackConfig);

    const windows = createWindowController({
      getConfig: () => config,
      applyLoadedConfig: vi.fn(),
      safeInvoke,
      retryFailedSave: async () => null,
      discardUnsavedChanges: vi.fn(),
    });

    // ask_every_time: 只隐藏到托盘，不修改配置偏好
    windows.showClosePrompt({ first_time: true, behavior: "ask_every_time" });
    expect(windows.closePromptBehavior).toBe("ask_every_time");
    await windows.confirmClosePrompt();
    expect(windows.closePromptVisible).toBe(false);
    expect(safeInvoke).toHaveBeenCalledTimes(1);
    expect(safeInvoke).toHaveBeenCalledWith("hide_main_window", undefined, true);

    safeInvoke.mockClear();

    // close_to_tray 首次提示：先记录已提示，再隐藏到托盘
    windows.showClosePrompt({ first_time: true, behavior: "close_to_tray" });
    await windows.confirmClosePrompt();
    expect(safeInvoke).toHaveBeenNthCalledWith(
      1,
      "update_close_preference",
      { closeBehavior: "close_to_tray", closeToTrayNoticeShown: true },
      true,
    );
    expect(safeInvoke).toHaveBeenNthCalledWith(2, "hide_main_window", undefined, true);
  });
});
