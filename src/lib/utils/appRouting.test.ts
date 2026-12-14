import { describe, expect, it } from "vitest";
import {
  isConfigError,
  isConfigErrorCode,
  isLlmConfigError,
  isSessionErrorState,
  sectionForSettingsPanel,
  settingsPanelForError,
  settingsPanelForSetupAction,
  shouldOpenSettingsForError,
  shouldShowSetupAlert,
} from "./appRouting";

describe("app routing", () => {
  it("routes known setting panels to their sections", () => {
    expect(sectionForSettingsPanel("settings-hotwords")).toBe("Hotwords");
    expect(sectionForSettingsPanel("settings-screen-context")).toBe("Hotwords");
    expect(sectionForSettingsPanel("settings-llm-api")).toBe("ApiConfig");
    expect(sectionForSettingsPanel("settings-audio")).toBe("Options");
  });

  it("classifies ASR and LLM configuration errors via structured codes and legacy fallback", () => {
    expect(isConfigErrorCode("CONFIG_MISSING")).toBe(true);
    expect(isConfigErrorCode("ASR_AUTH_MISSING")).toBe(true);
    expect(isConfigErrorCode("MIC_DEVICE_NOT_FOUND")).toBe(false);
    expect(isConfigError("English error message", "ASR_AUTH_MISSING")).toBe(true);
    expect(isConfigError("豆包 ASR 认证缺失")).toBe(true);
    expect(isConfigError("普通网络错误")).toBe(false);
    expect(isLlmConfigError("thinking strategy is invalid")).toBe(true);
    expect(isLlmConfigError("麦克风不可用")).toBe(false);
  });

  it("determines session error state structurally without depending on localized display text", () => {
    expect(isSessionErrorState("failed", null)).toBe(true);
    expect(isSessionErrorState("idle", "ASR_CONNECT_TIMEOUT")).toBe(true);
    expect(isSessionErrorState("idle", null)).toBe(false);
    expect(isSessionErrorState("recording", null)).toBe(false);
  });

  it("opens the most relevant settings panel for an error", () => {
    expect(shouldOpenSettingsForError("", "MIC_DEVICE_NOT_FOUND")).toBe(true);
    expect(settingsPanelForError("", "MIC_DEVICE_NOT_FOUND")).toBe("settings-audio");
    expect(settingsPanelForError("", "ASR_NO_AUDIO")).toBe("settings-audio");
    expect(shouldOpenSettingsForError("", "ASR_NO_AUDIO")).toBe(false);
    expect(settingsPanelForError("大模型 Base URL 不完整")).toBe("settings-llm-api");
    expect(settingsPanelForError("ASR 未配置")).toBe("settings-auth");
  });

  it("deduplicates Home setup alert when auth error card is already visible", () => {
    expect(shouldShowSetupAlert({
      requiresAsrAuth: true,
      inputStatus: "idle",
      hasActiveErrorDetail: false,
      errorCode: null,
    })).toBe(true);

    expect(shouldShowSetupAlert({
      requiresAsrAuth: true,
      inputStatus: "error",
      hasActiveErrorDetail: true,
      errorCode: "ASR_AUTH_MISSING",
    })).toBe(false);

    expect(shouldShowSetupAlert({
      requiresAsrAuth: true,
      inputStatus: "error",
      hasActiveErrorDetail: true,
      errorCode: "CONFIG_MISSING",
    })).toBe(false);

    // Unrelated error (e.g. microphone missing) keeps the auth setup alert visible.
    expect(shouldShowSetupAlert({
      requiresAsrAuth: true,
      inputStatus: "error",
      hasActiveErrorDetail: true,
      errorCode: "MIC_DEVICE_NOT_FOUND",
    })).toBe(true);
  });
});
describe("settings shortcuts", () => {
  it("opens paste settings from the setup health card", () => {
    expect(settingsPanelForSetupAction("typing")).toBe("settings-basic-output");
    expect(settingsPanelForSetupAction("hotkey")).toBe("settings-output");
    expect(sectionForSettingsPanel("settings-backup-triggers")).toBe("Options");
  });
});
