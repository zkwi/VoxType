import { describe, expect, it, vi } from "vitest";
import { createNotificationController } from "./notificationController.svelte";
import { createUpdateController } from "./updateController.svelte";

describe("update controller", () => {
  it("shows an error ActionNotice when downloadLatest fails", async () => {
    let statusMessage = "";
    const showActionNotice = vi.fn();

    const updates = createUpdateController({
      t: (key) => key,
      safeInvoke: async <T>(command: string) => {
        if (command === "download_and_install_update") {
          statusMessage = "下载更新包失败，请检查网络连接";
          return null as T | null;
        }
        return null as T | null;
      },
      canAutoCheck: () => false,
      currentVersion: () => "0.21.0",
      getStatusMessage: () => statusMessage,
      setStatusMessage: (message) => {
        statusMessage = message;
      },
      showActionNotice,
    });

    await updates.downloadLatest();

    expect(showActionNotice).toHaveBeenCalledWith("下载更新包失败，请检查网络连接", "error");
  });

  it("keeps the download error notice visible when triggered from the update toast action", async () => {
    let statusMessage = "";
    const notifications = createNotificationController({
      t: (key) => key,
      setStatusMessage: (message) => {
        statusMessage = message;
      },
      logError: vi.fn(),
    });

    const updates = createUpdateController({
      t: (key) => key,
      safeInvoke: async <T>(command: string) => {
        if (command === "check_for_update") {
          return {
            current_version: "0.21.0",
            latest_version: "0.22.0",
            update_available: true,
            asset_name: "VoxType_0.22.0_x64-setup.exe",
            asset_size: 12_000_000,
          } as T;
        }
        if (command === "download_and_install_update") {
          statusMessage = "更新下载失败，请稍后重试";
          return null;
        }
        return null;
      },
      canAutoCheck: () => false,
      currentVersion: () => "0.21.0",
      getStatusMessage: () => statusMessage,
      setStatusMessage: (message) => {
        statusMessage = message;
      },
      showActionNotice: notifications.show,
    });

    await updates.check(true);
    expect(notifications.kind).toBe("warning");
    expect(notifications.actionLabel).toBe("updateNow");

    await notifications.runAction();

    expect(notifications.kind).toBe("error");
    expect(notifications.message).toBe("更新下载失败，请稍后重试");
    expect(notifications.actionLabel).toBe("");
    notifications.dispose();
  });

  it("shows a success ActionNotice when downloadLatest starts the installer", async () => {
    const showActionNotice = vi.fn();

    const updates = createUpdateController({
      t: (key) => key,
      safeInvoke: async <T>(command: string) => {
        if (command === "download_and_install_update") {
          return { version: "0.22.0", asset_name: "VoxType_0.22.0_x64-setup.exe" } as T;
        }
        return null;
      },
      canAutoCheck: () => false,
      currentVersion: () => "0.21.0",
      getStatusMessage: () => "",
      setStatusMessage: vi.fn(),
      showActionNotice,
    });

    await updates.downloadLatest();

    expect(showActionNotice).toHaveBeenCalledWith("updateInstallStarted", "success");
  });

  it("does not overwrite concurrent statusMessage when a quiet startup check finishes up-to-date or fails", async () => {
    let statusMessage = "Ready";
    const setStatusMessage = vi.fn((message: string) => {
      statusMessage = message;
    });
    let resolveCheck!: (value: unknown) => void;

    const updates = createUpdateController({
      t: (key) => key,
      safeInvoke: async <T>() =>
        new Promise<T | null>((resolve) => {
          resolveCheck = resolve as (value: unknown) => void;
        }),
      canAutoCheck: () => true,
      currentVersion: () => "0.22.0",
      getStatusMessage: () => statusMessage,
      setStatusMessage,
      showActionNotice: vi.fn(),
    });

    // Quiet check starts while statusMessage is "Ready"; user starts recording mid-flight.
    const upToDatePromise = updates.check(false);
    statusMessage = "Recording...";
    resolveCheck({
      current_version: "0.22.0",
      latest_version: "0.22.0",
      update_available: false,
      asset_name: null,
      asset_size: null,
    });
    await upToDatePromise;

    expect(statusMessage).toBe("Recording...");
    expect(setStatusMessage).not.toHaveBeenCalled();

    // Quiet check fails (returns null) while user encounters an error mid-flight.
    const failedPromise = updates.check(false);
    statusMessage = "Microphone error";
    resolveCheck(null);
    await failedPromise;

    expect(statusMessage).toBe("Microphone error");
    expect(setStatusMessage).not.toHaveBeenCalled();
  });
});
