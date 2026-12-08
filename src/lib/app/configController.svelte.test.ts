import { flushSync } from "svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { fallbackConfig } from "$lib/app/defaults";
import { copy, type CopyKey, type Language } from "$lib/i18n";
import { clonePlain, configFingerprint } from "$lib/utils/config";
import { shouldProtectUnsavedChanges } from "$lib/utils/configPersistence";
import { createConfigController } from "./configController.svelte";
import { documentLanguageTag, interpolateCopy } from "./VoxTypeController.svelte";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
}));

beforeEach(() => {
  invokeMock.mockReset();
});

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

  it("replaces repeated placeholders safely without interpreting $& or $1 replacement patterns", () => {
    expect(
      interpolateCopy("Press {hotkey} to start and {hotkey} to stop on {device}.", {
        hotkey: "Ctrl+$&",
        device: "Mic $1 $'",
      }),
    ).toBe("Press Ctrl+$& to start and Ctrl+$& to stop on Mic $1 $'.");
  });
});

describe("config controller local pre-validation, localization, and flush", () => {
  function makeControllerHarness(initialLanguage: Language = "zh-CN") {
    let language = initialLanguage;
    let config = clonePlain(fallbackConfig);
    let savedFingerprint = configFingerprint(config);
    let validationErrors: Record<string, string> = {};
    let statusMessage = "";
    const focusFirstValidationError = vi.fn();

    const t = (key: CopyKey, values: Record<string, string> = {}) => {
      let text: string = copy[language][key];
      for (const [name, replacement] of Object.entries(values)) {
        text = text.replace(`{${name}}`, replacement);
      }
      return text;
    };

    const controller = createConfigController({
      autoSaveDelayMs: 700,
      t,
      getConfig: () => config,
      setConfig: (value) => {
        config = value;
      },
      setSavedConfigFingerprint: (fingerprint) => {
        savedFingerprint = fingerprint;
      },
      getSettingsDirty: () => configFingerprint(config) !== savedFingerprint,
      getConfigLoaded: () => true,
      setConfigExists: vi.fn(),
      setSnapshotHotkey: vi.fn(),
      getValidationErrors: () => validationErrors,
      setValidationErrors: (errors) => {
        validationErrors = errors;
      },
      validateHotkey: () => "",
      requireAuthFields: () => true,
      syncSetupStatusFromConfig: vi.fn(),
      scrollToSettingsPanel: vi.fn(),
      focusFirstValidationError,
      setStatusMessage: (message) => {
        statusMessage = message;
      },
      hasTauriApi: () => true,
      canAutoSave: () => true,
      logFrontendError: vi.fn(),
    });

    return {
      controller,
      t,
      get config() { return config; },
      get validationErrors() { return validationErrors; },
      get statusMessage() { return statusMessage; },
      setLanguage(next: Language) { language = next; },
      focusFirstValidationError,
    };
  }

  it("blocks save_app_config IPC and highlights the cleared numeric field with localized copy", async () => {
    const harness = makeControllerHarness("zh-CN");
    (harness.config.llm_post_edit as { min_chars: unknown }).min_chars = null;

    const result = await harness.controller.persistConfig({ enforceAuth: false, focusErrors: true });

    expect(result).toBeNull();
    expect(invokeMock).not.toHaveBeenCalled();
    expect(harness.validationErrors["llm_post_edit.min_chars"]).toBe("请填写 0 到 10000 之间的有效数字。");
    expect(harness.statusMessage).toBe(copy["zh-CN"].validationFailed);
    expect(harness.focusFirstValidationError).toHaveBeenCalledTimes(1);

    // Switching language refreshes inline validation errors immediately.
    harness.setLanguage("en");
    harness.controller.refreshLocalizedErrors();
    expect(harness.validationErrors["llm_post_edit.min_chars"]).toBe("Enter a valid number between 0 and 10000.");
  });

  it("flushes pending dirty changes immediately via flushPendingSave", async () => {
    const harness = makeControllerHarness("en");
    harness.config.llm_post_edit.min_chars = 60;
    const savedConfig = clonePlain(harness.config);
    invokeMock.mockResolvedValue({ path: "config.toml", exists: true, data: savedConfig });

    const flushed = await harness.controller.flushPendingSave();

    expect(flushed).toBe(true);
    expect(invokeMock).toHaveBeenCalledWith("save_app_config", { config: savedConfig });
    expect(harness.controller.lastSaveError).toBe("");
    harness.controller.dispose();
  });

  it("coalesces concurrent flushPendingSave calls while an earlier save and mid-flight edit settle", async () => {
    const harness = makeControllerHarness("en");
    let resolveFirstSave!: (value: unknown) => void;
    let callCount = 0;

    invokeMock.mockImplementation((_command: string, args: { config: typeof harness.config }) => {
      callCount += 1;
      if (callCount === 1) {
        return new Promise((resolve) => {
          resolveFirstSave = resolve;
        });
      }
      return Promise.resolve({ path: "config.toml", exists: true, data: clonePlain(args.config) });
    });

    // First save starts for min_chars = 60.
    harness.config.llm_post_edit.min_chars = 60;
    const firstSnapshot = clonePlain(harness.config);
    const firstSave = harness.controller.persistConfig({ enforceAuth: false, focusErrors: false });

    // While first save is in flight, user edits min_chars to 80, then two close paths call flushPendingSave concurrently.
    harness.config.llm_post_edit.min_chars = 80;
    const flushA = harness.controller.flushPendingSave();
    const flushB = harness.controller.flushPendingSave();

    resolveFirstSave({ path: "config.toml", exists: true, data: firstSnapshot });
    await firstSave;
    const [resultA, resultB] = await Promise.all([flushA, flushB]);

    expect(resultA).toBe(true);
    expect(resultB).toBe(true);
    expect(invokeMock).toHaveBeenCalledTimes(2);
    expect(harness.controller.lastSaveError).toBe("");
    harness.controller.dispose();
  });

  it("clears inFlightSavePromise after synchronous validation exits so flushPendingSave does not hang", async () => {
    const harness = makeControllerHarness("en");
    (harness.config.llm_post_edit as { min_chars: unknown }).min_chars = null;

    const failedSave = await harness.controller.persistConfig({ enforceAuth: false, focusErrors: false });
    expect(failedSave).toBeNull();
    expect(invokeMock).not.toHaveBeenCalled();

    const flushed = await harness.controller.flushPendingSave();
    expect(flushed).toBe(false);
    expect(invokeMock).not.toHaveBeenCalled();
    expect(harness.validationErrors["llm_post_edit.min_chars"]).toBe("Enter a valid number between 0 and 10000.");
    harness.controller.dispose();
  });
});
