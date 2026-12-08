import { describe, expect, it, vi } from "vitest";
import { fallbackConfig } from "$lib/app/defaults";
import { clonePlain } from "$lib/utils/config";
import { createAutoHotwordsController } from "./autoHotwordsController.svelte";

describe("auto hotwords controller feedback and notice merging", () => {
  it("merges generation count and warning into a single notice so the warning does not overwrite success", async () => {
    const config = clonePlain(fallbackConfig);
    const showActionNotice = vi.fn();
    const setStatusMessage = vi.fn();

    const controller = createAutoHotwordsController({
      getConfig: () => config,
      t: (key, values = {}) => `${key}:${values.count ?? ""}`,
      formatNumber: (value) => value.toLocaleString("en-US"),
      fieldError: () => "",
      effectiveHotwords: () => [],
      getStatusMessage: () => "",
      setStatusMessage,
      showActionNotice,
      safeInvoke: async <T>(command: string) => {
        if (command === "generate_hotword_candidates") {
          return {
            candidates: [
              { word: "VoxType", category: "product", reason: "app name", confidence: 0.9, source_count: 3 },
            ],
            used_chars: 120,
            warning: "Truncated older history.",
          } as T;
        }
        return null;
      },
    });

    await controller.generate();

    expect(showActionNotice).toHaveBeenCalledTimes(1);
    expect(showActionNotice).toHaveBeenCalledWith(
      "autoHotwordsGeneratedOne:1 Truncated older history.",
      "warning",
    );
    expect(setStatusMessage).toHaveBeenCalledWith("autoHotwordsGeneratedOne:1 Truncated older history.");
  });

  it("shows light feedback on manual refreshStatus(true) and tracks refreshingStatus", async () => {
    const config = clonePlain(fallbackConfig);
    const showActionNotice = vi.fn();
    let resolveStatus!: (value: unknown) => void;

    const controller = createAutoHotwordsController({
      getConfig: () => config,
      t: (key) => key,
      fieldError: () => "",
      effectiveHotwords: () => [],
      getStatusMessage: () => "",
      setStatusMessage: vi.fn(),
      showActionNotice,
      safeInvoke: async <T>() =>
        new Promise<T | null>((resolve) => {
          resolveStatus = resolve as (value: unknown) => void;
        }),
    });

    const refreshPromise = controller.refreshStatus(true);
    expect(controller.refreshingStatus).toBe(true);
    resolveStatus({ enabled: true, entry_count: 1, total_chars: 20, max_history_chars: 5000 });
    await refreshPromise;

    expect(controller.refreshingStatus).toBe(false);
    expect(showActionNotice).toHaveBeenCalledWith("statusRefreshed", "success");
  });

  it("ignores duplicate clearAccepted triggers while confirmation is pending", async () => {
    const config = clonePlain(fallbackConfig);
    config.auto_hotwords.accepted_hotwords = ["VoxType"];
    let resolveConfirm!: (value: boolean) => void;
    const requestConfirm = vi.fn(
      () =>
        new Promise<boolean>((resolve) => {
          resolveConfirm = resolve;
        }),
    );

    const controller = createAutoHotwordsController({
      getConfig: () => config,
      t: (key) => key,
      fieldError: () => "",
      effectiveHotwords: () => ["VoxType"],
      getStatusMessage: () => "",
      setStatusMessage: vi.fn(),
      showActionNotice: vi.fn(),
      safeInvoke: async () => null,
      requestConfirm,
    });

    const first = controller.clearAccepted();
    const duplicate = controller.clearAccepted();
    expect(requestConfirm).toHaveBeenCalledTimes(1);

    resolveConfirm(false);
    await Promise.all([first, duplicate]);
    expect(config.auto_hotwords.accepted_hotwords).toEqual(["VoxType"]);
  });
});
