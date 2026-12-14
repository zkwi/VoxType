import { describe, expect, it } from "vitest";
import { actionsForUserError } from "./errorActions";
import { copy, userErrorDetails, type Language } from "$lib/i18n";
import { busyPhaseHintKey } from "$lib/app/VoxTypeController.svelte";
import {
  invokeErrorCode,
  isOverlayErrorStatusCode,
  outputWarningText,
  overlayStatusText,
} from "$lib/utils/statusCodes";

describe("localized status codes", () => {
  const t = (key: string) => `translated:${key}`;

  it("localizes known overlay states and ASR/output error codes while keeping fallback text for unknown states", () => {
    expect(overlayStatusText("starting", "fallback", t)).toBe("translated:overlayStatusStarting");
    expect(overlayStatusText("paste_failed", "fallback", t)).toBe("translated:overlayStatusPasteFailed");
    expect(overlayStatusText("PASTE_FAILED", "fallback", t)).toBe("translated:overlayStatusPasteFailed");
    expect(overlayStatusText("CLIPBOARD_WRITE_FAILED", "fallback", t)).toBe("translated:overlayStatusClipboardWriteFailed");
    expect(overlayStatusText("CLIPBOARD_NON_RESTORABLE", "fallback", t)).toBe("translated:clipboardNonRestorableWarning");
    expect(overlayStatusText("CLIPBOARD_RESTORE_FAILED", "fallback", t)).toBe("translated:clipboardRestoreFailedWarning");
    expect(overlayStatusText("ASR_CONNECT_TIMEOUT", "fallback", t)).toBe("translated:overlayStatusAsrConnectTimeout");
    expect(overlayStatusText("ASR_CONNECT_FAILED", "fallback", t)).toBe("translated:overlayStatusAsrConnectFailed");
    expect(overlayStatusText("ASR_FINAL_TIMEOUT", "fallback", t)).toBe("translated:overlayStatusAsrFinalTimeout");
    expect(overlayStatusText("ASR_CONNECTION_CLOSED", "fallback", t)).toBe("translated:overlayStatusAsrConnectionClosed");
    expect(overlayStatusText("ASR_EMPTY_RESULT", "fallback", t)).toBe("translated:overlayStatusEmpty");
    expect(overlayStatusText("EMPTY_TRANSCRIPT", "fallback", t)).toBe("translated:overlayStatusEmpty");
    expect(overlayStatusText("ASR_AUTH_FAILED", "fallback", t)).toBe("translated:overlayStatusAsrAuthFailed");
    expect(overlayStatusText("ASR_AUTH_MISSING", "fallback", t)).toBe("translated:overlayStatusAsrAuthFailed");
    expect(overlayStatusText("ASR_NETWORK_FAILED", "fallback", t)).toBe("translated:overlayStatusAsrNetworkFailed");
    expect(overlayStatusText("ASR_SERVICE_FAILED", "fallback", t)).toBe("translated:overlayStatusAsrServiceFailed");
    expect(overlayStatusText("future_state", "fallback", t)).toBe("fallback");
  });

  it("offers microphone checks and a retry when no audio arrived", () => {
    expect(actionsForUserError("ASR_NO_AUDIO")).toEqual(["retry_recording", "open_options"]);
    expect(actionsForUserError("EMPTY_TRANSCRIPT")).toEqual(["retry_recording"]);
    for (const language of ["zh-CN", "zh-TW", "en"] as const) {
      const message = overlayStatusText("ASR_NO_AUDIO", "fallback", key => copy[language][key]);
      expect(message).toBe(copy[language].overlayStatusAsrNoAudio);
      expect(message).not.toBe(copy[language].overlayStatusAsrNetworkFailed);
      expect(userErrorDetails[language].ASR_NO_AUDIO.action).toMatch(/麦克风|麥克風|microphone/);
    }
  });

  it("uses the fallback when a payload does not carry a status code", () => {
    expect(overlayStatusText(null, "live transcript", t)).toBe("live transcript");
  });

  it("localizes clipboard output warning codes and preserves unknown warnings", () => {
    expect(outputWarningText("CLIPBOARD_NON_RESTORABLE", "raw", t)).toBe("translated:clipboardNonRestorableWarning");
    expect(outputWarningText("CLIPBOARD_RESTORE_FAILED", "raw", t)).toBe("translated:clipboardRestoreFailedWarning");
    expect(outputWarningText(null, "raw", t)).toBe("raw");
    expect(outputWarningText("OTHER_WARNING", "raw", t)).toBe("raw");
  });

  it("maps update commands to stable frontend error codes", () => {
    expect(invokeErrorCode("check_for_update")).toBe("UPDATE_CHECK_FAILED");
    expect(invokeErrorCode("download_and_install_update")).toBe("UPDATE_DOWNLOAD_FAILED");
    expect(invokeErrorCode("get_usage_stats")).toBeNull();
  });

  it("identifies overlay error status codes while excluding live progress states", () => {
    expect(isOverlayErrorStatusCode(null)).toBe(false);
    expect(isOverlayErrorStatusCode("starting")).toBe(false);
    expect(isOverlayErrorStatusCode("recording")).toBe(false);
    expect(isOverlayErrorStatusCode("post_editing")).toBe(false);
    expect(isOverlayErrorStatusCode("PASTE_FAILED")).toBe(true);
    expect(isOverlayErrorStatusCode("paste_failed")).toBe(true);
    expect(isOverlayErrorStatusCode("CLIPBOARD_WRITE_FAILED")).toBe(true);
    expect(isOverlayErrorStatusCode("ASR_CONNECT_TIMEOUT")).toBe(true);
    expect(isOverlayErrorStatusCode("MIC_DEVICE_NOT_FOUND")).toBe(true);
    expect(isOverlayErrorStatusCode("EMPTY_TRANSCRIPT")).toBe(true);
  });
});

describe("3-language i18n accuracy and busy phase copy", () => {
  const languages: Language[] = ["zh-CN", "zh-TW", "en"];

  it("does not expose raw config.toml keys in ASR_FINAL_TIMEOUT", () => {
    for (const lang of languages) {
      const detail = userErrorDetails[lang].ASR_FINAL_TIMEOUT;
      expect(detail.action).not.toContain("config.toml");
      expect(detail.action).not.toContain("final_result_timeout_seconds");
    }
  });

  it("points LLM test errors to Thinking adapter instead of a removed thinking toggle", () => {
    const keys = [
      "llmTestErrorThinkingOnlyModel",
      "llmTestErrorOutputTruncated",
      "llmTestErrorReasoningExhausted",
      "llmTestErrorBudgetExhausted",
      "llmTestErrorReasoningOnly",
      "llmTestErrorEmptyOutput",
    ] as const;

    const adapterTerms: Record<Language, string> = {
      "zh-CN": "思考适配",
      "zh-TW": "思考適配",
      en: "Thinking adapter",
    };

    for (const lang of languages) {
      expect(copy[lang].llmAutoTestDataHint).not.toMatch(/模型或思考适配策略|模型或思考適配策略|or thinking adapter changes/);
      for (const key of keys) {
        const message = copy[lang][key];
        expect(message).toContain(adapterTerms[lang]);
        expect(message).not.toMatch(/请关闭思考模式|请开启思考模式|請關閉思考模式|請開啟思考模式|Enable thinking|Disable thinking|or disable thinking/);
      }
    }
  });

  it("uses localized colon punctuation on Home labels and distinct busy phase hints", () => {
    expect(copy["zh-CN"].errorCauseLabel.endsWith("：")).toBe(true);
    expect(copy["zh-TW"].errorCauseLabel.endsWith("：")).toBe(true);
    expect(copy.en.errorCauseLabel.endsWith(": ")).toBe(true);
    expect(copy.en.errorActionLabel.endsWith(": ")).toBe(true);
    expect(copy.en.lastOutcomeWarningLabel.endsWith(": ")).toBe(true);

    const busyPhases = ["starting", "stopping", "waiting_final_result", "post_editing", "pasting"] as const;
    for (const phase of busyPhases) {
      const key = busyPhaseHintKey(phase);
      expect(key).not.toBeNull();
    }
    expect(busyPhaseHintKey("idle")).toBeNull();
    expect(busyPhaseHintKey("recording")).toBeNull();

    for (const lang of languages) {
      expect(copy[lang].sessionPostEditingHint).toContain("{hotkey}");
      expect(copy[lang].sessionPostEditingHint).not.toBe(copy[lang].sessionPostEditing);
    }
  });

  it("keeps zh-TW terminology unified (辨識 / 設定) and provides singular English count copy", () => {
    const zhTwValues = [
      ...Object.values(copy["zh-TW"]),
      ...Object.values(userErrorDetails["zh-TW"]).flatMap((d) => (d ? [d.title, d.cause, d.action] : [])),
    ];

    for (const text of zhTwValues) {
      expect(text).not.toMatch(/配置/);
      expect(text).not.toMatch(/識別(?!符)/);
    }

    expect(copy.en.setupHealthPendingTitleOne).toBe("{count} step left");
    expect(copy.en.privacyEntriesCountOne).toBe("{count} entry");
    expect(copy.en.privacyStatsCountOne).toBe("{count} record");
    expect(copy.en.autoHotwordsSourceCountOne).toBe("Seen {count} time");
    expect(copy.en.llmTestHistoryDescriptionOne).toBe("Latest {count} AI connection test");
    expect(copy.en.unitMinutes).toBe("min");
    expect(copy.en.unitHours).toBe("h");
  });
});
