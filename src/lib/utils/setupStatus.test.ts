import { describe, expect, it } from "vitest";
import { fallbackConfig } from "$lib/app/defaults";
import type { AppConfig } from "$lib/types/app";
import {
  buildLocalSetupStatus,
  buildSetupStatusItems,
  currentAsrConnectionStatus,
  mergeSetupStatusFromConfig,
  pasteMethodLabel,
  startTriggerHint,
} from "./setupStatus";

function configuredApp(): AppConfig {
  // 用旧版接入方式覆盖新装默认，保证这里测的是"认证已填写"而不是默认值本身。
  const config = structuredClone(fallbackConfig);
  config.asr.provider = "doubao";
  config.auth.mode = "app_access";
  config.auth.app_key = "test-app";
  config.auth.access_key = "test-access";
  config.triggers.hotkey_enabled = true;
  return config;
}

describe("setup status", () => {
  it("requires auth, an audio device, and at least one trigger", () => {
    const config = configuredApp();
    expect(buildLocalSetupStatus(config)).toMatchObject({ ready: false, missing_auth: false, has_audio_device: false });
    expect(buildLocalSetupStatus(config, [{ index: 0, name: "Microphone", is_default: true }])).toMatchObject({
      ready: true,
      missing_auth: false,
      has_audio_device: true,
    });

    config.triggers.hotkey_enabled = false;
    expect(buildLocalSetupStatus(config, [{ index: 0, name: "Microphone", is_default: true }]).ready).toBe(false);
  });

  it("invalidates ready state when edited config loses authentication", () => {
    const config = configuredApp();
    const current = buildLocalSetupStatus(config, [{ index: 0, name: "Microphone", is_default: true }]);
    config.auth.access_key = "";
    expect(mergeSetupStatusFromConfig(config, current)).toMatchObject({ ready: false, missing_auth: true });
  });

  it("uses Right Ctrl as the only enabled trigger and clears the old disabled warning", () => {
    const config = configuredApp();
    const devices = [{ index: 0, name: "Microphone", is_default: true }];
    const t = (key: string) => key === "rightCtrl" ? "Right Ctrl" : key;
    config.triggers.hotkey_enabled = false;
    const before = buildLocalSetupStatus(config, devices, [
      { code: "TRIGGER_DISABLED", level: "blocking", title: "", message: "", action: "hotkey" },
    ]);

    config.triggers.right_ctrl_enabled = true;
    const localStatus = buildLocalSetupStatus(config, devices, before.warnings);
    expect(localStatus).toMatchObject({ ready: true, warnings: [] });
    expect(mergeSetupStatusFromConfig(config, before)).toMatchObject({ ready: true, warnings: [] });
    const triggerText = startTriggerHint(config, config.hotkey, t, (value) => value);
    expect(triggerText).toBe("Right Ctrl");
    expect(buildSetupStatusItems({
      loading: false,
      configLoaded: true,
      config,
      setupStatus: null,
      localStatus,
      audioDevices: devices,
      asrStatus: "configured_not_tested",
      triggerText,
      t,
    }).find((item) => item.action === "hotkey")).toMatchObject({ ok: true, value: "Right Ctrl" });
  });

  it("uses only a matching tested ASR fingerprint", () => {
    expect(currentAsrConnectionStatus({
      status: null,
      authReady: true,
      testingAsr: false,
      currentFingerprint: "new",
      testedFingerprint: "old",
      asrConnectionStatus: "tested_ok",
    })).toBe("configured_not_tested");
    expect(currentAsrConnectionStatus({
      status: null,
      authReady: true,
      testingAsr: false,
      currentFingerprint: "same",
      testedFingerprint: "same",
      asrConnectionStatus: "tested_failed",
    })).toBe("tested_failed");
  });

  it("tells the user to press the triggers that are actually enabled", () => {
    const t = (key: string) => (key === "rightAlt" ? "右 Alt 键" : key === "middleMouse" ? "鼠标中键" : key);
    const formatHotkey = (value: string) => value.toUpperCase();
    const config = configuredApp();

    expect(startTriggerHint(config, "ctrl+q", t as never, formatHotkey)).toBe("CTRL+Q");

    config.triggers.right_alt_enabled = true;
    expect(startTriggerHint(config, "ctrl+q", t as never, formatHotkey)).toBe("CTRL+Q / 右 Alt 键");

    // 回归：主快捷键关掉、只用右 Alt 时，提示仍然写着"按 Ctrl + Q"。
    config.triggers.hotkey_enabled = false;
    expect(startTriggerHint(config, "ctrl+q", t as never, formatHotkey)).toBe("右 Alt 键");
  });

  it("falls back to the main hotkey wording when every trigger is off", () => {
    const t = (key: string) => key;
    const config = configuredApp();
    config.triggers.hotkey_enabled = false;

    expect(startTriggerHint(config, "ctrl+q", t as never, (value) => value.toUpperCase())).toBe("CTRL+Q");
  });

  it("labels paste methods without translation ambiguity", () => {
    const t = (key: string) => key;
    expect(pasteMethodLabel("clipboard_only", t as never)).toBe("clipboardOnly");
    expect(pasteMethodLabel("shift_insert", t as never)).toBe("Shift + Insert");
    expect(pasteMethodLabel("ctrl_v", t as never)).toBe("Ctrl + V");
  });

  it("clears stale ASR_AUTH_MISSING warning once credentials are filled", () => {
    const config = configuredApp();
    const devices = [{ index: 0, name: "Microphone", is_default: true }];
    const staleBefore = {
      ready: false,
      missing_auth: true,
      has_audio_device: true,
      hotkey: config.hotkey,
      paste_method: config.typing.paste_method,
      privacy_recent_context_enabled: false,
      warnings: [
        { code: "ASR_AUTH_MISSING", level: "blocking" as const, title: "", message: "", action: "asr_auth" },
      ],
    };

    const merged = mergeSetupStatusFromConfig(config, staleBefore);
    expect(merged.ready).toBe(true);
    expect(merged.missing_auth).toBe(false);
    expect(merged.warnings).toEqual([]);

    const local = buildLocalSetupStatus(config, devices, staleBefore.warnings);
    expect(local.warnings).toEqual([]);
  });

  it("marks the ASR health item as checking (spinner) instead of a warning while testing", () => {
    const config = configuredApp();
    const devices = [{ index: 0, name: "Microphone", is_default: true }];
    const localStatus = buildLocalSetupStatus(config, devices);
    const t = (key: string) => key;

    const items = buildSetupStatusItems({
      loading: false,
      configLoaded: true,
      config,
      setupStatus: localStatus,
      localStatus,
      audioDevices: devices,
      asrStatus: "testing",
      triggerText: "Ctrl + Q",
      t: t as never,
    });

    const authItem = items.find((item) => item.action === "asr_auth");
    expect(authItem).toMatchObject({
      ok: false,
      checking: true,
      value: "setupAsrTesting",
    });
  });
});
