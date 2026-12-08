import { describe, expect, it, vi } from "vitest";
import type { LastSessionOutcome } from "$lib/types/app";
import { createSessionController } from "./sessionController.svelte";

describe("session result preview", () => {
  it("clears the polished and original texts together when the next recording starts", () => {
    const setLastOutcome = vi.fn<(outcome: LastSessionOutcome) => void>();
    const session = createSessionController({
      t: (key) => key,
      safeInvoke: async () => null,
      notify: vi.fn(),
      requireAsrAuthGate: () => false,
      userErrorMessage: (_, fallback) => fallback,
      shouldOpenSettingsForError: () => false,
      scrollToSettingsPanel: vi.fn(),
      settingsPanelForError: () => "",
      isConfigError: () => false,
      sessionPhaseMessage: (phase) => phase,
      scheduleSucceededIdleHint: vi.fn(),
      getPhase: () => "succeeded",
      setRecording: vi.fn(),
      setPhase: vi.fn(),
      setErrorCode: vi.fn(),
      setLastOutcome,
      setLastAudioQualityDiagnostic: vi.fn(),
      setAudioLevel: vi.fn(),
      setStatusMessage: vi.fn(),
      clearSensitivePreviews: () => setLastOutcome(null),
    });

    session.applyAsrFinalText({
      generation: 12,
      text: "润色结果",
      raw_text: "识别原文",
      error: null,
      error_code: null,
      warning: null,
      warning_code: null,
    });
    expect(setLastOutcome).toHaveBeenLastCalledWith(expect.objectContaining({
      text: "润色结果",
      rawText: "识别原文",
    }));

    session.applyState({ recording: true, phase: "starting", message: "", error_code: null });
    expect(setLastOutcome).toHaveBeenLastCalledWith(null);
  });

  it("localizes LLM_VISION_FALLBACK_OCR warnings while keeping polished and raw text", () => {
    const notify = vi.fn();
    const setLastOutcome = vi.fn<(outcome: LastSessionOutcome) => void>();
    const session = createSessionController({
      t: (key) => key,
      safeInvoke: async () => null,
      notify,
      requireAsrAuthGate: () => false,
      userErrorMessage: (_, fallback) => fallback,
      shouldOpenSettingsForError: () => false,
      scrollToSettingsPanel: vi.fn(),
      settingsPanelForError: () => "",
      isConfigError: () => false,
      sessionPhaseMessage: (phase) => phase,
      scheduleSucceededIdleHint: vi.fn(),
      getPhase: () => "succeeded",
      setRecording: vi.fn(),
      setPhase: vi.fn(),
      setErrorCode: vi.fn(),
      setLastOutcome,
      setLastAudioQualityDiagnostic: vi.fn(),
      setAudioLevel: vi.fn(),
      setStatusMessage: vi.fn(),
      clearSensitivePreviews: () => setLastOutcome(null),
    });

    session.applyAsrFinalText({
      generation: 15,
      text: "润色结果",
      raw_text: "识别原文",
      error: null,
      error_code: null,
      warning: "raw warning",
      warning_code: "LLM_VISION_FALLBACK_OCR",
    });

    expect(notify).toHaveBeenCalledWith("polishVisionFallbackOcr", "warning");
    expect(setLastOutcome).toHaveBeenLastCalledWith(expect.objectContaining({
      text: "润色结果",
      rawText: "识别原文",
      warning: "polishVisionFallbackOcr",
      warningCode: "LLM_VISION_FALLBACK_OCR",
    }));
  });

  it("localizes LLM_POLISH_TOO_LONG warnings while keeping the original transcript", () => {
    const notify = vi.fn();
    const setLastOutcome = vi.fn<(outcome: LastSessionOutcome) => void>();
    const session = createSessionController({
      t: (key) => key,
      safeInvoke: async () => null,
      notify,
      requireAsrAuthGate: () => false,
      userErrorMessage: (_, fallback) => fallback,
      shouldOpenSettingsForError: () => false,
      scrollToSettingsPanel: vi.fn(),
      settingsPanelForError: () => "",
      isConfigError: () => false,
      sessionPhaseMessage: (phase) => phase,
      scheduleSucceededIdleHint: vi.fn(),
      getPhase: () => "succeeded",
      setRecording: vi.fn(),
      setPhase: vi.fn(),
      setErrorCode: vi.fn(),
      setLastOutcome,
      setLastAudioQualityDiagnostic: vi.fn(),
      setAudioLevel: vi.fn(),
      setStatusMessage: vi.fn(),
      clearSensitivePreviews: () => setLastOutcome(null),
    });

    session.applyAsrFinalText({
      generation: 16,
      text: "识别原文",
      raw_text: "识别原文",
      error: null,
      error_code: null,
      warning: "raw warning",
      warning_code: "LLM_POLISH_TOO_LONG",
    });

    expect(notify).toHaveBeenCalledWith("polishTooLongFallback", "warning");
    expect(setLastOutcome).toHaveBeenLastCalledWith(expect.objectContaining({
      text: "识别原文",
      warning: "polishTooLongFallback",
      warningCode: "LLM_POLISH_TOO_LONG",
    }));
  });

  it("transitions phase to failed and clears recording when applyAsrFinalText receives an error", () => {
    const setRecording = vi.fn();
    const setPhase = vi.fn();
    const setErrorCode = vi.fn();
    const notify = vi.fn();

    const session = createSessionController({
      t: (key) => key,
      safeInvoke: async () => null,
      notify,
      requireAsrAuthGate: () => false,
      userErrorMessage: (code) => `localized:${code}`,
      shouldOpenSettingsForError: () => false,
      scrollToSettingsPanel: vi.fn(),
      settingsPanelForError: () => "",
      isConfigError: () => false,
      sessionPhaseMessage: (phase) => phase,
      scheduleSucceededIdleHint: vi.fn(),
      getPhase: () => "waiting_final_result",
      setRecording,
      setPhase,
      setErrorCode,
      setLastOutcome: vi.fn(),
      setLastAudioQualityDiagnostic: vi.fn(),
      setAudioLevel: vi.fn(),
      setStatusMessage: vi.fn(),
      clearSensitivePreviews: vi.fn(),
    });

    session.applyAsrFinalText({
      generation: 17,
      text: "",
      error: "Connection timed out",
      error_code: "ASR_CONNECT_TIMEOUT",
      warning: null,
      warning_code: null,
    });

    expect(setRecording).toHaveBeenCalledWith(false);
    expect(setPhase).toHaveBeenCalledWith("failed");
    expect(setErrorCode).toHaveBeenCalledWith("ASR_CONNECT_TIMEOUT");
    expect(notify).toHaveBeenCalledWith("localized:ASR_CONNECT_TIMEOUT", "error");
  });

  it("tracks recovery_text on clipboard write failure and clears it on next recording or success", () => {
    const setRecoveryText = vi.fn<(value: string | null) => void>();

    const session = createSessionController({
      t: (key) => key,
      safeInvoke: async () => null,
      notify: vi.fn(),
      requireAsrAuthGate: () => false,
      userErrorMessage: (code) => `localized:${code}`,
      shouldOpenSettingsForError: () => false,
      scrollToSettingsPanel: vi.fn(),
      settingsPanelForError: () => "",
      isConfigError: () => false,
      sessionPhaseMessage: (phase) => phase,
      scheduleSucceededIdleHint: vi.fn(),
      getPhase: () => "failed",
      setRecording: vi.fn(),
      setPhase: vi.fn(),
      setErrorCode: vi.fn(),
      setLastOutcome: vi.fn(),
      setRecoveryText,
      setLastAudioQualityDiagnostic: vi.fn(),
      setAudioLevel: vi.fn(),
      setStatusMessage: vi.fn(),
      clearSensitivePreviews: vi.fn(),
    });

    session.applyAsrFinalText({
      generation: 20,
      text: "",
      error: "Access is denied",
      error_code: "CLIPBOARD_WRITE_FAILED",
      warning: null,
      warning_code: null,
      recovery_text: "60 秒语音口述的恢复文本",
    });
    expect(setRecoveryText).toHaveBeenLastCalledWith("60 秒语音口述的恢复文本");

    // Next recording clears recovery text.
    session.applyState({ recording: true, phase: "starting", message: "", error_code: null });
    expect(setRecoveryText).toHaveBeenLastCalledWith(null);

    // Hydrating a failed session state also restores recovery text.
    session.applyState({
      recording: false,
      phase: "failed",
      message: "Access is denied",
      error_code: "CLIPBOARD_WRITE_FAILED",
      recovery_text: "二次恢复文本",
    });
    expect(setRecoveryText).toHaveBeenLastCalledWith("二次恢复文本");

    // Successful output clears recovery text.
    session.applyAsrFinalText({
      generation: 21,
      text: "正常输出文本",
      error: null,
      error_code: null,
      warning: null,
      warning_code: null,
    });
    expect(setRecoveryText).toHaveBeenLastCalledWith(null);

    // Rust omits recovery_text (undefined) when None: applyState must still clear stale recovery text.
    session.applyState({
      recording: false,
      phase: "failed",
      message: "Access is denied",
      error_code: "CLIPBOARD_WRITE_FAILED",
      recovery_text: "待清理的恢复文本",
    });
    expect(setRecoveryText).toHaveBeenLastCalledWith("待清理的恢复文本");

    session.applyState({
      recording: false,
      phase: "idle",
      message: "",
      error_code: null,
    });
    expect(setRecoveryText).toHaveBeenLastCalledWith(null);

    // A new non-output error without recovery_text also clears any previous recovery text.
    session.applyAsrFinalText({
      generation: 22,
      text: "",
      error: "Access is denied",
      error_code: "CLIPBOARD_WRITE_FAILED",
      warning: null,
      warning_code: null,
      recovery_text: "旧恢复文本",
    });
    expect(setRecoveryText).toHaveBeenLastCalledWith("旧恢复文本");

    session.applyAsrFinalText({
      generation: 23,
      text: "",
      error: "empty transcript",
      error_code: "EMPTY_TRANSCRIPT",
      warning: null,
      warning_code: null,
    });
    expect(setRecoveryText).toHaveBeenLastCalledWith(null);
  });

  it("ignores stale out-of-order asr-final-text payloads from older generations", () => {
    const setPhase = vi.fn();
    const setLastOutcome = vi.fn<(outcome: LastSessionOutcome) => void>();
    const notify = vi.fn();

    const session = createSessionController({
      t: (key) => key,
      safeInvoke: async () => null,
      notify,
      requireAsrAuthGate: () => false,
      userErrorMessage: (code) => `localized:${code}`,
      shouldOpenSettingsForError: () => false,
      scrollToSettingsPanel: vi.fn(),
      settingsPanelForError: () => "",
      isConfigError: () => false,
      sessionPhaseMessage: (phase) => phase,
      scheduleSucceededIdleHint: vi.fn(),
      getPhase: () => "succeeded",
      setRecording: vi.fn(),
      setPhase,
      setErrorCode: vi.fn(),
      setLastOutcome,
      setLastAudioQualityDiagnostic: vi.fn(),
      setAudioLevel: vi.fn(),
      setStatusMessage: vi.fn(),
      clearSensitivePreviews: vi.fn(),
    });

    session.applyAsrFinalText({
      generation: 30,
      text: "新会话成功文本",
      error: null,
      error_code: null,
      warning: null,
      warning_code: null,
    });
    expect(setLastOutcome).toHaveBeenCalledTimes(1);

    // Out-of-order stale error from an older generation must not overwrite newer state or notify.
    session.applyAsrFinalText({
      generation: 29,
      text: "",
      error: "stale failure",
      error_code: "EMPTY_TRANSCRIPT",
      warning: null,
      warning_code: null,
    });
    // Duplicate delivery for an already-applied generation is also ignored.
    session.applyAsrFinalText({
      generation: 30,
      text: "",
      error: "duplicate failure",
      error_code: "EMPTY_TRANSCRIPT",
      warning: null,
      warning_code: null,
    });
    expect(setPhase).not.toHaveBeenCalled();
    expect(notify).not.toHaveBeenCalled();
    expect(setLastOutcome).toHaveBeenCalledTimes(1);
  });

  it("guards applyState and cross-checks asr-final-text against SessionState generation", () => {
    const setRecording = vi.fn();
    const setPhase = vi.fn();
    const setLastOutcome = vi.fn<(outcome: LastSessionOutcome) => void>();
    const notify = vi.fn();

    const session = createSessionController({
      t: (key) => key,
      safeInvoke: async () => null,
      notify,
      requireAsrAuthGate: () => false,
      userErrorMessage: (code) => `localized:${code}`,
      shouldOpenSettingsForError: () => false,
      scrollToSettingsPanel: vi.fn(),
      settingsPanelForError: () => "",
      isConfigError: () => false,
      sessionPhaseMessage: (phase) => phase,
      scheduleSucceededIdleHint: vi.fn(),
      getPhase: () => "recording",
      setRecording,
      setPhase,
      setErrorCode: vi.fn(),
      setLastOutcome,
      setLastAudioQualityDiagnostic: vi.fn(),
      setAudioLevel: vi.fn(),
      setStatusMessage: vi.fn(),
      clearSensitivePreviews: vi.fn(),
    });

    // Generation 10 starts and advances phases within the same generation.
    expect(
      session.applyState({
        generation: 10,
        recording: true,
        phase: "starting",
        message: "Recording is starting.",
        error_code: null,
      }),
    ).toBe(true);
    expect(
      session.applyState({
        generation: 10,
        recording: true,
        phase: "recording",
        message: "Recording started.",
        error_code: null,
      }),
    ).toBe(true);
    expect(setPhase).toHaveBeenLastCalledWith("recording");

    // Stale SessionState from an older generation is rejected.
    expect(
      session.applyState({
        generation: 9,
        recording: false,
        phase: "failed",
        message: "old failure",
        error_code: "EMPTY_TRANSCRIPT",
      }),
    ).toBe(false);
    expect(setPhase).toHaveBeenLastCalledWith("recording");
    expect(session.isStaleGeneration(9)).toBe(true);
    expect(session.isStaleGeneration(10)).toBe(false);
    expect(session.isStaleGeneration(undefined)).toBe(false);

    // Out-of-order asr-final-text from generation 9 is rejected even though no final text was seen before.
    session.applyAsrFinalText({
      generation: 9,
      text: "",
      error: "stale interrupted failure",
      error_code: "EMPTY_TRANSCRIPT",
      warning: null,
      warning_code: null,
    });
    expect(notify).not.toHaveBeenCalled();
    expect(setPhase).toHaveBeenLastCalledWith("recording");

    // Current generation 10 final text is still accepted.
    session.applyAsrFinalText({
      generation: 10,
      text: "当前会话识别成功",
      error: null,
      error_code: null,
      warning: null,
      warning_code: null,
    });
    expect(setLastOutcome).toHaveBeenCalledTimes(1);
    expect(setLastOutcome.mock.calls[0]?.[0]?.text).toBe("当前会话识别成功");
  });
});
