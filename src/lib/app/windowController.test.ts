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

  it("distinguishes hide-this-time confirm from hide-and-dont-show-again persistence", async () => {
    const safeInvoke = vi.fn(async () => null);
    const config = clonePlain(fallbackConfig);

    const windows = createWindowController({
      getConfig: () => config,
      applyLoadedConfig: vi.fn(),
      safeInvoke,
      retryFailedSave: async () => null,
      discardUnsavedChanges: vi.fn(),
    });

    // ask_every_time: 仅本次隐藏，不修改关闭偏好
    windows.showClosePrompt({ first_time: true, behavior: "ask_every_time" });
    expect(windows.closePromptBehavior).toBe("ask_every_time");
    await windows.confirmClosePrompt();
    expect(windows.closePromptVisible).toBe(false);
    expect(safeInvoke).toHaveBeenCalledTimes(1);
    expect(safeInvoke).toHaveBeenCalledWith("hide_main_window", undefined, true);

    safeInvoke.mockClear();

    // close_to_tray 首次提示点击“仅本次隐藏”：只隐藏，不写入 notice_shown
    windows.showClosePrompt({ first_time: true, behavior: "close_to_tray" });
    await windows.confirmClosePrompt();
    expect(safeInvoke).toHaveBeenCalledTimes(1);
    expect(safeInvoke).toHaveBeenCalledWith("hide_main_window", undefined, true);

    safeInvoke.mockClear();

    // 点击“隐藏并不再提示”：写入 close_to_tray + notice_shown=true，再隐藏到托盘
    windows.showClosePrompt({ first_time: true, behavior: "close_to_tray" });
    await windows.closeWithoutFuturePrompt();
    expect(safeInvoke).toHaveBeenNthCalledWith(
      1,
      "update_close_preference",
      { closeBehavior: "close_to_tray", closeToTrayNoticeShown: true },
      true,
    );
    expect(safeInvoke).toHaveBeenNthCalledWith(2, "hide_main_window", undefined, true);
  });

  it("flushes pending debounced config changes before saving close preference or exiting", async () => {
    const callOrder: string[] = [];
    const safeInvoke = vi.fn(async (command: string) => {
      callOrder.push(`invoke:${command}`);
      return null;
    });
    const flushPendingConfig = vi.fn(async () => {
      callOrder.push("flush");
      return true;
    });
    const config = clonePlain(fallbackConfig);

    const windows = createWindowController({
      getConfig: () => config,
      applyLoadedConfig: vi.fn(),
      safeInvoke,
      hasPendingConfigChanges: () => true,
      hasConfigSaveError: () => false,
      flushPendingConfig,
      retryFailedSave: async () => null,
      discardUnsavedChanges: vi.fn(),
    });

    windows.showClosePrompt({ first_time: true, behavior: "close_to_tray" });
    await windows.closeWithoutFuturePrompt();

    expect(callOrder).toEqual([
      "flush",
      "invoke:update_close_preference",
      "invoke:hide_main_window",
    ]);

    callOrder.length = 0;
    await windows.exitFromPrompt();
    expect(callOrder).toEqual([
      "flush",
      "invoke:set_config_exit_guard",
      "invoke:exit_application",
    ]);
  });

  it("opens save failure dialog instead of losing edits when pending flush fails on close", async () => {
    const safeInvoke = vi.fn(async () => null);
    const config = clonePlain(fallbackConfig);

    const windows = createWindowController({
      getConfig: () => config,
      applyLoadedConfig: vi.fn(),
      safeInvoke,
      hasPendingConfigChanges: () => true,
      hasConfigSaveError: () => false,
      flushPendingConfig: async () => false,
      retryFailedSave: async () => null,
      discardUnsavedChanges: vi.fn(),
    });

    windows.showClosePrompt({ first_time: true, behavior: "close_to_tray" });
    await windows.closeWithoutFuturePrompt();

    expect(windows.saveFailurePromptVisible).toBe(true);
    expect(safeInvoke).not.toHaveBeenCalled();
  });

  it("flushes pending config seamlessly on config-exit-guard event when no save error occurred yet", async () => {
    const safeInvoke = vi.fn(async () => null);
    const flushPendingConfig = vi.fn(async () => true);
    const config = clonePlain(fallbackConfig);

    const windows = createWindowController({
      getConfig: () => config,
      applyLoadedConfig: vi.fn(),
      safeInvoke,
      hasPendingConfigChanges: () => true,
      hasConfigSaveError: () => false,
      flushPendingConfig,
      retryFailedSave: async () => null,
      discardUnsavedChanges: vi.fn(),
    });

    await windows.handleConfigExitGuard({ action: "exit" });

    expect(flushPendingConfig).toHaveBeenCalledTimes(1);
    expect(windows.saveFailurePromptVisible).toBe(false);
    expect(safeInvoke).toHaveBeenNthCalledWith(1, "set_config_exit_guard", { active: false }, true);
    expect(safeInvoke).toHaveBeenNthCalledWith(2, "exit_application", undefined, true);
  });
});
