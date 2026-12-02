import { flushSync } from "svelte";
import { describe, expect, it, vi } from "vitest";
import { fallbackConfig } from "$lib/app/defaults";
import { clonePlain, configFingerprint } from "$lib/utils/config";
import { shouldProtectUnsavedChanges } from "$lib/utils/configPersistence";
import { createConfigController } from "./configController.svelte";
import { documentLanguageTag } from "./VoxTypeController.svelte";

describe("config fingerprint memoization and exit-guard transitions", () => {
  it("reuses one derived config fingerprint and only triggers exit-guard IPC when the boolean flips", () => {
    const exitGuardCalls: boolean[] = [];
    let fingerprintComputeCount = 0;

    const cleanup = $effect.root(() => {
      const store = $state({
        config: clonePlain(fallbackConfig),
        savedConfigFingerprint: configFingerprint(fallbackConfig),
        validationErrors: {} as Record<string, string>,
      });
      const currentConfigFingerprint = $derived.by(() => {
        fingerprintComputeCount += 1;
        return configFingerprint(store.config);
      });
      const settingsDirty = $derived(currentConfigFingerprint !== store.savedConfigFingerprint);

      const controller = createConfigController({
        autoSaveDelayMs: 700,
        t: (key) => key,
        getConfig: () => store.config,
        getConfigFingerprint: () => currentConfigFingerprint,
        setConfig: (value) => {
          store.config = value;
        },
        setSavedConfigFingerprint: (fingerprint) => {
          store.savedConfigFingerprint = fingerprint;
        },
        getSettingsDirty: () => settingsDirty,
        getConfigLoaded: () => true,
        setConfigExists: vi.fn(),
        setSnapshotHotkey: vi.fn(),
        getValidationErrors: () => store.validationErrors,
        setValidationErrors: (errors) => {
          store.validationErrors = errors;
        },
        validateHotkey: (hotkey) => (hotkey === "bad" ? "hotkeyUnsupported" : ""),
        requireAuthFields: () => true,
        syncSetupStatusFromConfig: vi.fn(),
        scrollToSettingsPanel: vi.fn(),
        focusFirstValidationError: vi.fn(),
        setStatusMessage: vi.fn(),
        hasTauriApi: () => true,
        canAutoSave: () => true,
        logFrontendError: vi.fn(),
      });

      const configExitGuardActive = $derived(
        shouldProtectUnsavedChanges(settingsDirty, controller.lastSaveError),
      );

      $effect(() => {
        exitGuardCalls.push(configExitGuardActive);
      });

      flushSync();
      expect(exitGuardCalls).toEqual([false]);
      expect(fingerprintComputeCount).toBe(1);

      // 连续编辑多个按键：每次按键只计算一次 fingerprint，且 exit-guard 不重复触发 IPC
      store.config.auth.console_api_key = "a";
      flushSync();
      expect(controller.configSaveState(false)).toBe("pending");
      expect(controller.lastSaveError).toBe("");
      expect(fingerprintComputeCount).toBe(2);
      expect(exitGuardCalls).toEqual([false]);

      store.config.auth.console_api_key = "ab";
      flushSync();
      expect(controller.configSaveState(false)).toBe("pending");
      expect(controller.lastSaveError).toBe("");
      expect(fingerprintComputeCount).toBe(3);
      expect(exitGuardCalls).toEqual([false]);

      // 模拟保存校验失败：exit-guard 从 false 翻转为 true（仅触发一次）
      store.config.hotkey = "bad";
      flushSync();
      expect(fingerprintComputeCount).toBe(4);
      expect(exitGuardCalls).toEqual([false]);

      void controller.persistConfig({ enforceAuth: false, focusErrors: false });
      flushSync();
      expect(controller.lastSaveError).toBe("hotkeyUnsupported");
      expect(controller.configSaveState(false)).toBe("error");
      expect(exitGuardCalls).toEqual([false, true]);

      // 修改后离开失败配置：exit-guard 从 true 翻转为 false（仅触发一次）
      store.config.hotkey = "ctrl+k";
      flushSync();
      expect(controller.lastSaveError).toBe("");
      expect(controller.configSaveState(false)).toBe("pending");
      expect(exitGuardCalls).toEqual([false, true, false]);

      // 继续输入不应再次触发 exit-guard IPC
      store.config.auth.console_api_key = "abc";
      flushSync();
      expect(exitGuardCalls).toEqual([false, true, false]);

      controller.dispose();
    });

    cleanup();
  });
});

describe("document language tag mapping", () => {
  it("maps app languages to standard BCP-47 html lang tags matching app.html", () => {
    expect(documentLanguageTag("zh-CN")).toBe("zh-Hans");
    expect(documentLanguageTag("zh-TW")).toBe("zh-Hant");
    expect(documentLanguageTag("en")).toBe("en");
  });
});
