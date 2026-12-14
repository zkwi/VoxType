import { onMount } from "svelte";
import { browser } from "$app/env";
import { createAutoHotwordsController } from "$lib/app/autoHotwordsController.svelte";
import { createConfigController } from "$lib/app/configController.svelte";
import { createConfirmController } from "$lib/app/confirmController.svelte";
import { createDiagnosticsController } from "$lib/app/diagnosticsController.svelte";
import { createHotkeyCaptureController } from "$lib/app/hotkeyCaptureController.svelte";
import { createLlmAutoAdaptController } from "$lib/app/llmAutoAdaptController.svelte";
import { createNotificationController } from "$lib/app/notificationController.svelte";
import { createOverlayController } from "$lib/app/overlayController.svelte";
import { createPrivacyController } from "$lib/app/privacyController.svelte";
import { createSettingsNavigationController } from "$lib/app/settingsNavigationController.svelte";
import {
  disposeNativeEventController,
  registerNativeEventController,
} from "$lib/app/nativeEventController.svelte";
import { createSessionController } from "$lib/app/sessionController.svelte";
import { createSetupController } from "$lib/app/setupController.svelte";
import { createStatsController } from "$lib/app/statsController.svelte";
import { createUpdateController } from "$lib/app/updateController.svelte";
import { createWindowController } from "$lib/app/windowController.svelte";
import type { SetupStatusItem } from "$lib/components/overview/SetupStatusCard.svelte";
import {
  autoSaveDelayMs,
  chineseTypingCharsPerMinute,
  fallbackConfig,
  fallbackSnapshot,
  micBars,
  overlayColorPresets,
  overlayOpacityPresets,
  setupStatusCacheKey,
} from "$lib/app/defaults";
import { copy, type CopyKey, type Language, type UserErrorDetail } from "$lib/i18n";
import { buildFinalPromptPreview } from "$lib/utils/autoHotwords";
import {
  configSetupMessage as getConfigSetupMessage,
  hasAuth as configHasAuth,
  hasLlmApiConfig as configHasLlmApiConfig,
  isConfigError,
  isConfigErrorCode,
  isSessionErrorState,
  requiresAsrAuth as configRequiresAsrAuth,
  settingsPanelForError,
  settingsPanelForSetupAction,
  shouldOpenSettingsForError,
  userErrorDetail as getUserErrorDetail,
  userErrorMessage as getUserErrorMessage,
} from "$lib/utils/appRouting";
import { actionsForUserError } from "$lib/utils/errorActions";
import {
  DOUBAO_AUTH_MODE_AGENT_PLAN,
  DOUBAO_AUTH_MODE_API_KEY,
  isAliyunAsrProvider,
} from "$lib/utils/asrProvider";
import { clonePlain, configFingerprint } from "$lib/utils/config";
import {
  canEditLoadedConfig,
  configLoadStateForResult,
  shouldProtectUnsavedChanges,
  type ConfigLoadState,
} from "$lib/utils/configPersistence";
import {
  clampAudioLevel,
  micBarHeight as getMicBarHeight,
  micBarOpacity as getMicBarOpacity,
} from "$lib/utils/audioMeter";
import {
  candidateConfidenceLabel,
  dedupeHotwords,
  effectiveHotwords as mergedEffectiveHotwords,
  hotwordCount as countManualHotwords,
  normalizeHotwords,
} from "$lib/utils/hotwords";
import {
  formatFrontendError,
  frontendMode as getFrontendMode,
  hasTauriApi,
  logFrontendError,
  logFrontendEvent,
} from "$lib/utils/frontendDiagnostics";
import { formatHotkey } from "$lib/utils/hotkeys";
import { overlayOpacityLabel } from "$lib/utils/overlayAppearance";
import {
  appendLlmTestRecord,
  readLlmTestHistory,
  saveLlmTestHistory,
  summarizeLlmTestHistory,
  type LlmTestRecord,
} from "$lib/utils/llmTestHistory";
import {
  sessionPhaseMessageKey,
  startsNewRecordingSession,
} from "$lib/utils/sessionState";
import { userFacingInvokeFailure } from "$lib/utils/userFacingErrors";
import { invokeErrorCode, outputWarningText } from "$lib/utils/statusCodes";
import { copyRecoveryTextWithFallback } from "$lib/utils/recoveryClipboard";
import {
  formatHours,
  formatNumber as formatNumberForLanguage,
  formatSavedHours as formatSavedHoursForLanguage,
} from "$lib/utils/stats";
import {
  asrConfigFingerprint as buildAsrConfigFingerprint,
  asrConnectionStatusOk as isAsrConnectionStatusOk,
  asrConnectionStatusText as getAsrConnectionStatusText,
  buildLocalSetupStatus,
  buildSetupStatusItems,
  currentAsrConnectionStatus as getCurrentAsrConnectionStatus,
  formatEnabledTriggers as getEnabledTriggersText,
  localizeSetupWarnings,
  mergeSetupStatusFromConfig,
  pasteMethodLabel as getPasteMethodLabel,
  readCachedSetupStatus,
  setupActionText as getSetupActionText,
  startTriggerHint as getStartTriggerHint,
  type SetupStatus,
} from "$lib/utils/setupStatus";
import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  AppSnapshot,
  AsrConnectionStatus,
  AudioDeviceInfo,
  AudioQualityDiagnostic,
  ConfigMigrationCandidate,
  LastSessionOutcome,
  LlmTestStatusTone,
  LoadedConfig,
  LocalDataStatus,
  PersistConfigOptions,
  ScreenContextTestResult,
  SelectableHotwordCandidate,
  SessionPhase,
  SessionState,
  SoftConfigNoticeKey,
  StatsSnapshot,
  UserErrorAction,
} from "$lib/types/app";

const copyRecentInputCommand = "copy_recent_input_text_to_clipboard";
const configMigrationDismissedPrefix = "voxtype-config-migration-dismissed:";

export function documentLanguageTag(value: Language): string {
  if (value === "zh-TW") return "zh-Hant";
  if (value === "zh-CN") return "zh-Hans";
  return "en";
}

export function interpolateCopy(template: string, values: Record<string, string> = {}) {
  let value = template;
  for (const [name, replacement] of Object.entries(values)) {
    value = value.replaceAll(`{${name}}`, () => replacement);
  }
  return value;
}

export function busyPhaseHintKey(phase: SessionPhase): CopyKey | null {
  switch (phase) {
    case "starting":
      return "sessionStartingHint";
    case "stopping":
      return "sessionStoppingHint";
    case "waiting_final_result":
      return "sessionWaitingFinalHint";
    case "post_editing":
      return "sessionPostEditingHint";
    case "pasting":
      return "sessionPastingHint";
    default:
      return null;
  }
}

export function createVoxTypeController() {

  let snapshot = $state<AppSnapshot>(fallbackSnapshot);
  let config = $state<AppConfig>(clonePlain(fallbackConfig));
  let savedConfigFingerprint = $state(configFingerprint(fallbackConfig));
  let currentConfigFingerprint = $derived(configFingerprint(config));
  let settingsDirty = $derived(currentConfigFingerprint !== savedConfigFingerprint);
  let effectiveHotwordsList = $derived(mergedEffectiveHotwords(config));
  let recording = $state(false);
  let sessionPhase = $state<SessionPhase>("idle");
  let sessionErrorCode = $state<string | null>(null);
  let lastSessionOutcome = $state<LastSessionOutcome>(null);
  let recoveryText = $state<string | null>(null);
  let lastAudioQualityDiagnostic = $state<AudioQualityDiagnostic | null>(null);
  let language = $state<Language>("zh-CN");
  let statusMessage = $state(copy["zh-CN"].bridgeLoading);
  let promptPreviewText = $state("");
  let configExists = $state(true);
  let configLoadState = $state<ConfigLoadState>("not_loaded");
  let configLoaded = $derived(canEditLoadedConfig(configLoadState));
  let audioLevel = $state(0);
  // 隐藏到托盘的主窗口仍会继续渲染；录音时的动画和电平条没人看，却会一直占用 CPU 和 GPU。
  let mainWindowVisible = $state(true);
  // 显示/隐藏事件的累计次数。快照在路上时如果来过事件，事件更新，快照里的可见性就作废。
  let mainWindowVisibilityEvents = 0;
  const initialParams = browser ? new URLSearchParams(window.location.search) : new URLSearchParams();
  let audioDevices = $state<AudioDeviceInfo[]>([]);
  let isOverlay = $state(initialParams.has("overlay"));
  const notifications = createNotificationController({
    t,
    setStatusMessage: (message) => {
      statusMessage = message;
    },
    logError: logFrontendError,
  });
  const stats = createStatsController({
    t,
    getLanguage: () => language,
  });
  const overlay = createOverlayController({
    getConfig: () => config,
    updateUi: (ui) => {
      config.ui = { ...config.ui, ...ui };
    },
    isOverlay: () => isOverlay,
    isRecording: () => recording,
    getAudioLevel: () => audioLevel,
    safeInvoke,
    t,
  });
  let uiCompact = $state(false);
  let setupStatus = $state<SetupStatus | null>(readCachedSetupStatus(browser));
  let testingAsr = $state(false);
  let asrConnectionStatus = $state<AsrConnectionStatus>("missing_auth");
  let asrTestedConfigFingerprint = $state("");
  let testingLlm = $state(false);
  let llmTestStatusMessage = $state("");
  let llmTestStatusTone = $state<LlmTestStatusTone>("idle");
  let llmTestHistory = $state<LlmTestRecord[]>(browser ? readLlmTestHistory(localStorage) : []);
  let llmAutoAdaptTestedFingerprint = $state("");
  let testingScreenContext = $state(false);
  let screenContextTestResult = $state<ScreenContextTestResult | null>(null);
  let validationErrors = $state<Record<string, string>>({});
  const confirmDialog = createConfirmController();
  let llmAutoAdapt: ReturnType<typeof createLlmAutoAdaptController>;
  const autoHotwords = createAutoHotwordsController({
    getConfig: () => config,
    t,
    formatNumber,
    fieldError,
    effectiveHotwords,
    getStatusMessage: () => statusMessage,
    setStatusMessage: (message) => {
      statusMessage = message;
    },
    showActionNotice: notifications.show,
    safeInvoke,
    requestConfirm: confirmDialog.ask,
  });
  const privacy = createPrivacyController({
    t,
    safeInvoke,
    getStatusMessage: () => statusMessage,
    showActionNotice: notifications.show,
    requestConfirm: confirmDialog.ask,
    refreshStats,
    refreshAutoHotwordStatus: autoHotwords.refreshStatus,
  });
  const updates = createUpdateController({
    t,
    safeInvoke,
    canAutoCheck: () => !isOverlay && configExists && config.update.auto_check_on_startup,
    currentVersion: () => snapshot.current_version,
    getStatusMessage: () => statusMessage,
    setStatusMessage: (message) => {
      statusMessage = message;
    },
    showActionNotice: notifications.show,
  });
  const diagnostics = createDiagnosticsController({
    hasTauriApi,
    t,
    setStatusMessage: (message) => {
      statusMessage = message;
    },
    showActionNotice: notifications.show,
    logError: logFrontendError,
  });
  let succeededIdleTimer: number | undefined;
  let setupStatusLoading = $state(false);
  const hotkeyCapture = createHotkeyCaptureController({
    getConfig: () => config,
    t,
    setNativeCapture: async (active) => !hasTauriApi() ||
      (await safeInvoke<boolean>("set_hotkey_capture_active", { active }, true)) === true,
    getValidationErrors: () => validationErrors,
    setValidationErrors: (errors) => {
      validationErrors = errors;
    },
  });
  const settingsNav = createSettingsNavigationController({
    isBrowser: () => browser,
    requiresAsrAuth,
  });
  const configController = createConfigController({
    autoSaveDelayMs,
    t,
    getConfig: () => config,
    getConfigFingerprint: () => currentConfigFingerprint,
    setConfig: (value) => {
      config = value;
    },
    setSavedConfigFingerprint: (fingerprint) => {
      savedConfigFingerprint = fingerprint;
    },
    getSettingsDirty: () => settingsDirty,
    getConfigLoaded: () => configLoaded,
    setConfigExists: (value) => {
      configExists = value;
    },
    setSnapshotHotkey: (hotkey) => {
      snapshot = { ...snapshot, hotkey };
    },
    getValidationErrors: () => validationErrors,
    setValidationErrors: (errors) => {
      validationErrors = errors;
    },
    validateHotkey: hotkeyCapture.validate,
    requireAuthFields,
    syncSetupStatusFromConfig,
    scrollToSettingsPanel: settingsNav.scrollToSettingsPanel,
    focusFirstValidationError: settingsNav.focusFirstValidationError,
    setStatusMessage: (message) => {
      statusMessage = message;
    },
    hasTauriApi,
    canAutoSave: () =>
      configLoaded &&
      hotkeyCapture.isIdle &&
      !isOverlay &&
      hasTauriApi(),
    logFrontendError,
    onConfigSaved: (loaded) => {
      llmAutoAdapt.queueAfterSave(loaded.data);
    },
  });
  const windows = createWindowController({
    getConfig: () => config,
    applyLoadedConfig,
    safeInvoke,
    hasPendingConfigChanges: () => settingsDirty || configController.saving,
    hasConfigSaveError: () => Boolean(configController.lastSaveError),
    flushPendingConfig: configController.flushPendingSave,
    retryFailedSave: configController.retryFailedSave,
    discardUnsavedChanges: configController.discardUnsavedChanges,
  });
  const setup = createSetupController({
    t,
    safeInvoke,
    notify: notifications.show,
    getConfig: () => config,
    getStatusMessage: () => statusMessage,
    setStatusMessage: (message) => {
      statusMessage = message;
    },
    formatNumber,
    requireAuthFields,
    persistConfig,
    asrConfigFingerprint,
    localSetupStatusFromConfig,
    getSetupStatus: () => setupStatus,
    setSetupStatus: applySetupStatus,
    setSetupStatusLoading: (loading) => {
      setupStatusLoading = loading;
    },
    getAudioDevices: () => audioDevices,
    setAudioDevices: (devices) => {
      audioDevices = devices;
    },
    getTestingAsr: () => testingAsr,
    setTestingAsr: (testing) => {
      testingAsr = testing;
    },
    setAsrConnectionStatus: (status) => {
      asrConnectionStatus = status;
    },
    setAsrTestedConfigFingerprint: (fingerprint) => {
      asrTestedConfigFingerprint = fingerprint;
    },
    getTestingLlm: () => testingLlm,
    setTestingLlm: (testing) => {
      testingLlm = testing;
    },
    setLlmTestStatusMessage: (message) => {
      llmTestStatusMessage = message;
    },
    setLlmTestStatusTone: (tone) => {
      llmTestStatusTone = tone;
    },
    recordLlmTestResult: (record) => {
      llmTestHistory = appendLlmTestRecord(llmTestHistory, { ...record, testedAt: Date.now() });
      if (browser) saveLlmTestHistory(localStorage, llmTestHistory);
    },
    getTestingScreenContext: () => testingScreenContext,
    setTestingScreenContext: (testing) => {
      testingScreenContext = testing;
    },
    setScreenContextTestResult: (result) => {
      screenContextTestResult = result;
    },
  });
  llmAutoAdapt = createLlmAutoAdaptController({
    t,
    getConfig: () => config,
    isTesting: () => testingLlm,
    getTestStatusMessage: () => llmTestStatusMessage,
    setTestStatusMessage: (message) => {
      llmTestStatusMessage = message;
    },
    getTestStatusTone: () => llmTestStatusTone,
    setTestStatusTone: (tone) => {
      llmTestStatusTone = tone;
    },
    getTestedFingerprint: () => llmAutoAdaptTestedFingerprint,
    setTestedFingerprint: (fingerprint) => {
      llmAutoAdaptTestedFingerprint = fingerprint;
    },
    runTest: setup.testLlmConfig,
  });
  const session = createSessionController({
    t,
    safeInvoke,
    notify: notifications.show,
    requireAsrAuthGate,
    userErrorMessage,
    shouldOpenSettingsForError,
    scrollToSettingsPanel: settingsNav.scrollToSettingsPanel,
    settingsPanelForError,
    isConfigError,
    sessionPhaseMessage,
    scheduleSucceededIdleHint,
    getPhase: () => sessionPhase,
    setRecording: (value) => {
      recording = value;
    },
    setPhase: (value) => {
      if (startsNewRecordingSession(sessionPhase, value)) {
        notifications.advanceSessionRound();
      }
      sessionPhase = value;
    },
    setErrorCode: (value) => {
      sessionErrorCode = value ?? null;
    },
    setLastOutcome: (value) => {
      lastSessionOutcome = value;
    },
    setRecoveryText: (value) => {
      recoveryText = value;
    },
    setLastAudioQualityDiagnostic: (value) => {
      lastAudioQualityDiagnostic = value;
    },
    setAudioLevel: (value) => {
      audioLevel = value;
    },
    setStatusMessage: (value) => {
      statusMessage = value;
    },
    clearSensitivePreviews,
  });
  onMount(() => {
    const onError = (event: ErrorEvent) => {
      logFrontendError(`${event.message} (${event.filename}:${event.lineno}:${event.colno})`);
    };
    const onUnhandledRejection = (event: PromiseRejectionEvent) => {
      const reason = event.reason instanceof Error ? event.reason.stack || event.reason.message : String(event.reason);
      logFrontendError(`unhandled rejection: ${reason}`);
    };
    window.addEventListener("error", onError);
    window.addEventListener("unhandledrejection", onUnhandledRejection);
    document.getElementById("boot-fallback")?.remove();
    const params = new URLSearchParams(window.location.search);
    isOverlay = params.has("overlay");
    applyDocumentMode();
    refreshMainDensity();
    window.addEventListener("resize", refreshMainDensity);
    logFrontendEvent(
      `mounted mode=${frontendMode()} viewport=${window.innerWidth}x${window.innerHeight} dpr=${window.devicePixelRatio.toFixed(2)} compact=${uiCompact} language=${navigator.language} userAgent=${navigator.userAgent}`,
    );
    const savedLanguage = localStorage.getItem("voxtype-language");
    if (isAppLanguage(savedLanguage)) {
      language = savedLanguage;
      statusMessage = t("bridgeLoading");
      if (!isOverlay) syncTrayLanguage(savedLanguage);
    }
    syncDocumentLanguage(language);
    let unlisteners: ReturnType<typeof registerNativeEventController> = [];
    if (isOverlay) {
      overlay.refreshLanguage();
      void overlay.refreshConfig(true);
      window.addEventListener("resize", overlay.refreshLayout);
      window.addEventListener("storage", syncOverlayLanguage);
      overlay.startPolling();
      if (hasTauriApi()) {
        let overlaySessionGeneration = -1;
        unlisteners = registerNativeEventController({
          overlay: true,
          applySessionState: (state) => {
            if (typeof state.generation === "number" && Number.isFinite(state.generation)) {
              if (state.generation < overlaySessionGeneration) return;
              overlaySessionGeneration = state.generation;
            }
            recording = state.recording;
            sessionPhase = state.phase;
            if (!recording) audioLevel = 0;
          },
          applyAudioLevel: (payload) => {
            audioLevel = clampAudioLevel(payload.level);
          },
          applyOverlayText: overlay.applyPayload,
          applyOverlayConfig: (payload) => overlay.applyConfig(payload.ui),
          applyOverlayVisibility: overlay.applyVisibility,
          beginOverlayDismissal: overlay.beginDismissal,
        });
      }
    } else if (hasTauriApi()) {
      unlisteners = registerNativeEventController({
        overlay: false,
        applySessionState,
        applyAsrFinalText: session.applyAsrFinalText,
        applyOutputWarning: ({ generation, warning, warning_code }) => {
          if (session.isStaleGeneration(generation)) return;
          const localizedWarning = outputWarningText(warning_code, warning, t);
          notifications.show(localizedWarning, "warning");
          if (lastSessionOutcome?.generation === generation && !lastSessionOutcome.warning) {
            lastSessionOutcome = { ...lastSessionOutcome, warning: localizedWarning, warningCode: warning_code };
          }
        },
        applyStats: (payload) => {
          stats.apply(payload);
          if (config.auto_hotwords.enabled) {
            void autoHotwords.refreshStatus();
          }
        },
        applyAudioLevel: (payload) => {
          // 主窗口在托盘里时没人看电平条，跳过更新，避免隐藏的窗口在录音期间持续重绘。
          if (!mainWindowVisible) return;
          audioLevel = clampAudioLevel(payload.level);
        },
        applyAudioQuality: (payload) => {
          lastAudioQualityDiagnostic = payload;
        },
        handleAudioDeviceFallback: (payload) => {
          notifications.show(t("audioDeviceFallbackNotice", { device: payload.selected_name }), "warning");
          void refreshSetupStatus(false);
        },
        showClosePrompt: windows.showClosePrompt,
        showConfigExitGuard: (request) => {
          void windows.handleConfigExitGuard(request);
        },
        handleMainWindowHidden,
        handleMainWindowShown,
        checkForUpdate: () => {
          void updates.check(true);
        },
      });
    }
    if (!isOverlay) {
      window.addEventListener("blur", hotkeyCapture.cancelCapture);
      void bootstrapApp();
    }
    if (unlisteners.length) logFrontendEvent(`listeners registered mode=${frontendMode()}`);
    return () => {
      hotkeyCapture.cancelCapture();
      confirmDialog.dispose();
      notifications.dispose();
      if (succeededIdleTimer !== undefined) window.clearTimeout(succeededIdleTimer);
      configController.dispose();
      overlay.dispose();
      clearDocumentMode();
      window.removeEventListener("resize", refreshMainDensity);
      window.removeEventListener("resize", overlay.refreshLayout);
      window.removeEventListener("storage", syncOverlayLanguage);
      window.removeEventListener("blur", hotkeyCapture.cancelCapture);
      window.removeEventListener("error", onError);
      window.removeEventListener("unhandledrejection", onUnhandledRejection);
      disposeNativeEventController(unlisteners);
    };
  });

  let configExitGuardActive = $derived(
    shouldProtectUnsavedChanges(settingsDirty, configController.lastSaveError, configController.saving),
  );
  let derivedSetupStatusItems = $derived.by((): SetupStatusItem[] => {
    const localStatus = localSetupStatusFromConfig(config);
    return buildSetupStatusItems({
      loading: setupStatusLoading,
      configLoaded,
      config,
      setupStatus,
      localStatus,
      audioDevices,
      asrStatus: currentAsrConnectionStatus(setupStatus ?? localStatus),
      triggerText: formatEnabledTriggers(),
      t,
    });
  });
  let derivedSetupWarningCount = $derived(
    setupStatusLoading && !setupStatus
      ? 0
      : derivedSetupStatusItems.filter((item) => !item.ok && !item.checking).length,
  );
  let localizedSetupWarnings = $derived(
    localizeSetupWarnings(setupStatus?.warnings ?? [], t),
  );
  let llmTestSummary = $derived(summarizeLlmTestHistory(llmTestHistory));

  $effect(() => {
    syncDocumentLanguage(language);
  });

  $effect(() => {
    const fingerprint = currentConfigFingerprint;
    const shouldSave =
      fingerprint !== savedConfigFingerprint &&
      configLoaded &&
      hotkeyCapture.isIdle &&
      !isOverlay &&
      hasTauriApi();

    if (shouldSave) {
      scheduleAutoSaveConfig();
    } else if (fingerprint === savedConfigFingerprint) {
      configController.handleConfigReverted();
    }
  });

  $effect(() => {
    if (isOverlay || !hasTauriApi()) return;
    const active = configExitGuardActive;
    void safeInvoke<void>("set_config_exit_guard", { active }, true);
  });

  function scheduleAutoSaveConfig() {
    configController.scheduleAutoSaveConfig();
  }
  function refreshMainDensity() {
    if (isOverlay) {
      uiCompact = false;
      return;
    }
    uiCompact = window.innerHeight <= 820 || window.innerWidth <= 1260;
  }
  async function bootstrapApp() {
    const startedAt = performance.now();
    logFrontendEvent(`bootstrap started mode=${frontendMode()}`);
    try {
      await loadAll();
      await hydrateSession();
      void updates.maybeAutoCheck();
      void maybeMigrateLegacyConfig();
      logFrontendEvent(
        `bootstrap completed mode=${frontendMode()} elapsed_ms=${Math.round(performance.now() - startedAt)} config_exists=${configExists} recording=${recording}`,
      );
    } catch (error) {
      logFrontendError(`bootstrap failed: ${formatFrontendError(error)}`);
    }
  }
  function frontendMode() {
    return getFrontendMode(isOverlay);
  }
  function applyDocumentMode() {
    const mode = frontendMode();
    document.documentElement.dataset.voxtypeMode = mode;
    document.body.dataset.voxtypeMode = mode;
  }
  function clearDocumentMode() {
    delete document.documentElement.dataset.voxtypeMode;
    delete document.body.dataset.voxtypeMode;
  }
  function t(key: CopyKey, values: Record<string, string> = {}) {
    return interpolateCopy(copy[language][key], values);
  }

  function isAppLanguage(value: string | null): value is Language {
    return value === "zh-CN" || value === "zh-TW" || value === "en";
  }

  function syncDocumentLanguage(value: Language) {
    if (!browser) return;
    const nextLang = documentLanguageTag(value);
    if (document.documentElement.lang !== nextLang) {
      document.documentElement.lang = nextLang;
    }
  }

  function syncOverlayLanguage(event: StorageEvent) {
    if (event.key !== "voxtype-language" || !isAppLanguage(event.newValue)) return;
    language = event.newValue;
    syncDocumentLanguage(event.newValue);
    overlay.refreshLanguage();
  }

  function refreshLocalizedStatusMessage() {
    if (configLoadState === "failed") {
      statusMessage = t("configLoadFailed");
      return;
    }
    if (!configLoaded) {
      statusMessage = hasTauriApi() ? t("bridgeLoading") : t("browserPreview");
      return;
    }
    if (isSessionErrorState(sessionPhase, sessionErrorCode)) {
      statusMessage = userErrorMessage(sessionErrorCode, "");
      return;
    }
    if (sessionPhase !== "idle") {
      statusMessage = sessionPhaseMessage(sessionPhase);
      return;
    }
    if (requiresAsrAuth()) {
      statusMessage = setupRequiredMessage();
      return;
    }
    statusMessage = sessionPhaseMessage("idle");
  }

  function setLanguage(value: string) {
    if (!isAppLanguage(value) || value === language) return;
    language = value;
    syncDocumentLanguage(value);
    localStorage.setItem("voxtype-language", value);
    syncTrayLanguage(value);
    refreshLocalizedStatusMessage();
    configController.refreshLocalizedErrors();
  }

  function syncTrayLanguage(value: Language) {
    void safeInvoke<void>("set_tray_language", { language: value }, true);
  }

  async function safeInvoke<T>(command: string, args?: Record<string, unknown>, quiet = false): Promise<T | null> {
    if (!hasTauriApi()) {
      if (!quiet) statusMessage = t("browserPreview");
      return null;
    }
    try {
      return await invoke<T>(command, args);
    } catch (error) {
      const errorCode = invokeErrorCode(command);
      if (!quiet) {
        statusMessage = errorCode
          ? userErrorMessage(errorCode, "")
          : userFacingInvokeFailure(command, error, t("operationFailedGeneric"), t);
      }
      logFrontendError(`invoke failed command=${command}: ${formatFrontendError(error)}`);
      return null;
    }
  }

  function migrationDismissedKey(candidate: ConfigMigrationCandidate) {
    return `${configMigrationDismissedPrefix}${candidate.source_path}->${candidate.target_path}`;
  }

  async function maybeMigrateLegacyConfig() {
    if (!browser || isOverlay || !hasTauriApi()) return;
    const candidate = await safeInvoke<ConfigMigrationCandidate | null>(
      "get_config_migration_candidate",
      undefined,
      true,
    );
    if (!candidate) return;
    const dismissedKey = migrationDismissedKey(candidate);
    if (localStorage.getItem(dismissedKey) === "1") return;
    const confirmed = await confirmDialog.ask({
      title: t("configMigrationTitle"),
      body: t("configMigrationConfirm", {
        source: candidate.source_path,
        target: candidate.target_path,
      }),
      confirmLabel: t("configMigrationConfirmAction"),
      cancelLabel: t("closePromptCancel"),
      tone: "primary",
    });
    if (!confirmed) {
      localStorage.setItem(dismissedKey, "1");
      return;
    }
    const migrated = await safeInvoke<LoadedConfig>(
      "migrate_config_to_default_path",
      undefined,
      true,
    );
    if (migrated) {
      localStorage.removeItem(dismissedKey);
      configLoadState = configLoadStateForResult(migrated);
      applyLoadedConfig(migrated);
      snapshot = { ...snapshot, hotkey: migrated.data.hotkey };
      syncSetupStatusFromConfig(migrated.data);
      void refreshSetupStatus(false);
      void autoHotwords.refreshStatus();
      void privacy.refreshStatus();
      notifications.show(t("configMigrationCompleted"), "success");
    } else {
      notifications.show(t("operationFailedGeneric"), "error");
    }
  }

  async function toggleRecordingFromUi() {
    await session.toggleRecordingFromUi(recording);
  }

  async function copyLastOutcomeText(text: string) {
    if (!text) return false;
    if (!hasTauriApi()) {
      statusMessage = t("browserPreview");
      notifications.show(statusMessage, "error");
      return false;
    }
    try {
      await invoke(copyRecentInputCommand, { text });
      statusMessage = t("lastOutcomeCopied");
      notifications.show(statusMessage, "success");
      return true;
    } catch (error) {
      statusMessage = userFacingInvokeFailure(copyRecentInputCommand, error, t("operationFailedGeneric"), t);
      logFrontendError(`copy last outcome text failed: ${formatFrontendError(error)}`);
      notifications.show(statusMessage, "error");
      return false;
    }
  }

  async function copyRecoveryText() {
    if (!recoveryText) return false;
    const copied = await copyRecoveryTextWithFallback({
      text: recoveryText,
      tryBackendCopy: hasTauriApi()
        ? async () => (await invoke<boolean | unknown>("copy_recovery_text")) !== false
        : undefined,
      tryBrowserCopy: browser && navigator.clipboard?.writeText
        ? (value) => navigator.clipboard.writeText(value)
        : undefined,
      onError: (stage, error) => {
        logFrontendError(`copy recovery text via ${stage} failed: ${formatFrontendError(error)}`);
      },
    });
    if (copied) {
      notifications.show(t("recoveryTextCopied"), "success");
      return true;
    }
    notifications.show(t("recoveryTextCopyFailed"), "error");
    return false;
  }

  async function clearRecoveryText() {
    recoveryText = null;
    if (hasTauriApi()) {
      await safeInvoke<void>("clear_recovery_text", undefined, true);
    }
  }

  function isSessionBusy() {
    return session.isBusy(sessionPhase);
  }

  function rememberSetupStatus(status: SetupStatus) {
    if (!browser || isOverlay) return;
    try {
      localStorage.setItem(setupStatusCacheKey, JSON.stringify(status));
    } catch {
      // 本地缓存只用于首屏体验，失败不影响真实检查。
    }
  }

  function applySetupStatus(status: SetupStatus) {
    setupStatus = status;
    setupStatusLoading = false;
    rememberSetupStatus(status);
  }

  function localSetupStatusFromConfig(configValue: AppConfig, devices = audioDevices): SetupStatus {
    return buildLocalSetupStatus(configValue, devices, setupStatus?.warnings ?? []);
  }

  function applyLoadedConfig(loaded: LoadedConfig) {
    configController.applyLoadedConfig(loaded);
    llmAutoAdapt.markLoaded(loaded.data);
  }

  async function loadAll() {
    logFrontendEvent(`loadAll started mode=${frontendMode()}`);
    if (!setupStatus) setupStatusLoading = true;
    const visibilityEventsBeforeLoad = mainWindowVisibilityEvents;
    const [snapshotResult, configResult, statsResult, devicesResult, setupResult, localDataResult] = await Promise.all([
      safeInvoke<AppSnapshot>("get_app_snapshot"),
      loadAppConfig(),
      safeInvoke<StatsSnapshot>("get_usage_stats"),
      safeInvoke<AudioDeviceInfo[]>("list_audio_input_devices"),
      safeInvoke<SetupStatus>("get_setup_status"),
      safeInvoke<LocalDataStatus>("get_local_data_status"),
    ]);
    await autoHotwords.refreshStatus();
    const loadedAny = Boolean(snapshotResult || configResult || statsResult || devicesResult || setupResult);
    if (snapshotResult) {
      snapshot = snapshotResult;
      // 自启动隐藏后，用户可能在首屏加载期间就从托盘打开主窗口；这时不能用旧快照把它盖回"隐藏"。
      if (mainWindowVisibilityEvents === visibilityEventsBeforeLoad) {
        mainWindowVisible = snapshotResult.main_window_visible ?? true;
      }
    }
    if (configResult) {
      applyLoadedConfig(configResult);
      const setupMessage = configSetupMessage(configResult);
      if (setupMessage) {
        statusMessage = setupMessage;
        if (requiresAsrAuth(configResult.data, configResult.exists)) {
          settingsNav.showApiConfigIntro();
        }
      }
    }
    if (statsResult) stats.apply(statsResult);
    if (localDataResult) privacy.apply(localDataResult);
    if (devicesResult) audioDevices = devicesResult;
    if (setupResult) {
      applySetupStatus(setupResult);
    } else if (!setupStatus && configResult) {
      setupStatus = localSetupStatusFromConfig(configResult.data, devicesResult ?? audioDevices);
    }
    setupStatusLoading = false;
    if (
      configLoadState !== "failed" &&
      (snapshotResult || configResult || statsResult) &&
      !configSetupMessage(configResult)
    ) {
      statusMessage = t("bridgeConnected");
    }
    logFrontendEvent(
      `loadAll completed mode=${frontendMode()} snapshot=${Boolean(snapshotResult)} config_loaded=${Boolean(configResult)} config_exists=${configResult?.exists ?? false} stats_records=${statsResult?.history.length ?? 0} audio_devices=${devicesResult?.length ?? 0} setup_ready=${setupResult?.ready ?? false} auto_hotword_entries=${autoHotwords.status?.entry_count ?? 0}`,
    );
    return loadedAny;
  }

  async function loadAppConfig() {
    if (!hasTauriApi()) {
      configLoadState = "missing";
      return null;
    }
    try {
      const loaded = await invoke<LoadedConfig>("load_app_config");
      configLoadState = configLoadStateForResult(loaded);
      return loaded;
    } catch (error) {
      configLoadState = "failed";
      statusMessage = t("configLoadFailed");
      logFrontendError(`load config failed: ${formatFrontendError(error)}`);
      if (!isOverlay) {
        notifications.show(statusMessage, "error", {
          label: t("configLoadRetry"),
          icon: "retry",
          tone: "error",
          onClick: retryLoadConfig,
        });
      }
      return null;
    }
  }

  async function retryLoadConfig() {
    const loaded = await loadAppConfig();
    if (!loaded) return;
    applyLoadedConfig(loaded);
    statusMessage = t("configLoadSucceeded");
    notifications.show(statusMessage, "success");
  }
  async function hydrateSession() {
    logFrontendEvent(`hydrateSession started mode=${frontendMode()}`);
    const result = await safeInvoke<SessionState>("get_session_state");
    if (result) applySessionState(result);
    logFrontendEvent(
      `hydrateSession completed mode=${frontendMode()} state_loaded=${Boolean(result)} recording=${result?.recording ?? false}`,
    );
  }

  function applySessionState(state: SessionState) {
    const nextPhase = state.phase ?? (state.recording ? "recording" : "idle");
    const timerBefore = succeededIdleTimer;
    if (!session.applyState(state)) return;
    if (nextPhase !== "succeeded" && timerBefore !== undefined && succeededIdleTimer === timerBefore) {
      window.clearTimeout(succeededIdleTimer);
      succeededIdleTimer = undefined;
    }
  }
  function scheduleSucceededIdleHint() {
    if (succeededIdleTimer !== undefined) window.clearTimeout(succeededIdleTimer);
    succeededIdleTimer = window.setTimeout(() => {
      if (sessionPhase !== "succeeded") return;
      sessionPhase = "idle";
      statusMessage = sessionPhaseMessage("idle");
      succeededIdleTimer = undefined;
    }, 2000);
  }
  function sessionPhaseMessage(phase: SessionPhase) {
    return t(sessionPhaseMessageKey(phase), { hotkey: startTriggerText() });
  }
  function startTriggerText() {
    return getStartTriggerHint(config, snapshot.hotkey, t, formatHotkey);
  }

  async function refreshStats() {
    const result = await safeInvoke<StatsSnapshot>("get_usage_stats", undefined, true);
    if (result) stats.apply(result);
  }

  async function persistConfig(options: PersistConfigOptions = {}) {
    return configController.persistConfig(options);
  }
  function fieldError(field: string) {
    return configController.fieldError(field);
  }
  function syncSetupStatusFromConfig(nextConfig: AppConfig) {
    const currentStatus = setupStatus ?? localSetupStatusFromConfig(nextConfig);
    applySetupStatus(mergeSetupStatusFromConfig(nextConfig, currentStatus));
  }
  function authFieldErrors() {
    const errors: Record<string, string> = {};
    if (isAliyunAsrProvider(config)) {
      if (!config.aliyun_asr.api_key.trim()) errors["aliyun_asr.api_key"] = t("requiredField");
      if (!config.aliyun_asr.model.trim()) errors["aliyun_asr.model"] = t("requiredField");
      if (!config.aliyun_asr.workspace_id.trim() && !config.aliyun_asr.websocket_url.trim()) {
        errors["aliyun_asr.workspace_id"] = t("aliyunWorkspaceOrUrlRequired");
      }
    } else {
      if (config.auth.mode === DOUBAO_AUTH_MODE_API_KEY) {
        if (!config.auth.console_api_key.trim()) {
          errors["auth.console_api_key"] = t("requiredField");
        }
      } else if (config.auth.mode === DOUBAO_AUTH_MODE_AGENT_PLAN) {
        if (!config.auth.api_key.trim()) errors["auth.api_key"] = t("requiredField");
      } else {
        if (!config.auth.app_key.trim()) errors["auth.app_key"] = t("requiredField");
        if (!config.auth.access_key.trim()) errors["auth.access_key"] = t("requiredField");
      }
    }
    return errors;
  }
  function clearAuthFieldErrors() {
    const next = { ...validationErrors };
    delete next["auth.app_key"];
    delete next["auth.access_key"];
    delete next["auth.api_key"];
    delete next["auth.console_api_key"];
    delete next["auth.mode"];
    delete next["auth.resource_id"];
    delete next["asr.provider"];
    delete next["aliyun_asr.api_key"];
    delete next["aliyun_asr.workspace_id"];
    delete next["aliyun_asr.websocket_url"];
    delete next["aliyun_asr.region"];
    delete next["aliyun_asr.model"];
    delete next["aliyun_asr.language_hint"];
    delete next["aliyun_asr.max_sentence_silence"];
    validationErrors = next;
  }
  function requireAuthFields(showNotice = true, focusTarget = true) {
    const errors = authFieldErrors();
    if (Object.keys(errors).length === 0) {
      clearAuthFieldErrors();
      return true;
    }
    validationErrors = { ...validationErrors, ...errors };
    statusMessage = authGateMessage();
    if (focusTarget) settingsNav.focusAsrAuthSettings();
    if (showNotice) notifications.show(statusMessage, "warning");
    return false;
  }
  async function testAsrConfig() {
    await setup.testAsrConfig();
  }
  async function testLlmConfig() {
    await llmAutoAdapt.testManually();
  }
  async function testScreenContext() {
    await setup.testScreenContext();
  }
  function clearSensitivePreviews() {
    lastSessionOutcome = null;
    screenContextTestResult = null;
  }
  function handleMainWindowHidden() {
    mainWindowVisibilityEvents += 1;
    mainWindowVisible = false;
    hotkeyCapture.cancelCapture();
    // 字幕窗也会收到这个事件，但它的电平条仍在显示，不能清零。
    if (!isOverlay) audioLevel = 0;
    clearSensitivePreviews();
  }
  function handleMainWindowShown() {
    mainWindowVisibilityEvents += 1;
    mainWindowVisible = true;
  }
  function clearLastOutcome() {
    lastSessionOutcome = null;
  }
  function clearScreenContextPreview() {
    screenContextTestResult = null;
  }
  function optionEnabledNotice(key: SoftConfigNoticeKey, enabled: boolean) {
    if (!enabled) return "";
    if (key === "middle_mouse_enabled" || key === "right_alt_enabled" || key === "right_ctrl_enabled") {
      return t("extraTriggerEnabledNotice");
    }
    if (key === "enable_recent_context") return t("recentContextEnabledNotice");
    return "";
  }
  function maybeShowOptionEnabledNotice(key: SoftConfigNoticeKey, enabled: boolean) {
    const notice = optionEnabledNotice(key, enabled);
    if (notice) notifications.show(notice, "info");
  }
  function micBarHeight(index: number) {
    return getMicBarHeight(recording, audioLevel, index);
  }
  function micBarOpacity(index: number) {
    return getMicBarOpacity(recording, audioLevel, index);
  }
  function currentAudioDevice() {
    if (audioDevices.length === 0) return null;
    const configuredName = config.audio.input_device_name?.trim();
    if (config.audio.input_device !== null && config.audio.input_device !== undefined) {
      const configured = audioDevices.find((device) => device.index === config.audio.input_device);
      if (configured && (!configuredName || configured.name.trim().toLowerCase() === configuredName.toLowerCase())) {
        return configured;
      }
    }
    if (configuredName) {
      const configured = audioDevices.filter((device) => device.name.trim().toLowerCase() === configuredName.toLowerCase());
      if (configured.length === 1) return configured[0];
      return audioDevices.find((device) => device.is_default) ?? audioDevices[0];
    }
    return audioDevices.find((device) => device.is_default) ?? audioDevices[0];
  }
  async function refreshSetupStatus(showLoading = true) {
    await setup.refreshSetupStatus(showLoading);
  }
  async function refreshAudioDevices() {
    if (setupStatusLoading) return;
    const refreshed = await setup.refreshSetupStatus();
    notifications.show(
      t(refreshed ? "audioDevicesRefreshed" : "audioDevicesRefreshFailed"),
      refreshed ? "success" : "error",
    );
  }
  function setupIsReady() {
    if (setupStatusLoading && !setupStatus) return false;
    const status = setupStatus ?? localSetupStatusFromConfig(config);
    const baseReady = status.ready;
    return baseReady && currentAsrConnectionStatus(status) !== "tested_failed";
  }
  function setupActionText(action: string) {
    return getSetupActionText(action, t);
  }
  function openRecordingTroubleshooting() {
    settingsNav.scrollToSettingsPanel("settings-recording-troubleshooting");
  }
  function handleSetupAction(action: string) {
    if (action === "audio") void refreshSetupStatus();
    if (action === "privacy") {
      settingsNav.selectSection("Privacy");
      void privacy.refreshStatus();
      return;
    }
    settingsNav.scrollToSettingsPanel(settingsPanelForSetupAction(action));
  }
  function pasteMethodLabel(value: string) {
    return getPasteMethodLabel(value, t);
  }
  function asrConfigFingerprint(configValue = config) {
    return buildAsrConfigFingerprint(configValue);
  }
  function currentAsrConnectionStatus(status: SetupStatus | null = null): AsrConnectionStatus {
    return getCurrentAsrConnectionStatus({
      status,
      authReady: hasAuth(),
      testingAsr,
      currentFingerprint: asrConfigFingerprint(),
      testedFingerprint: asrTestedConfigFingerprint,
      asrConnectionStatus,
    });
  }
  function asrConnectionStatusText(status: AsrConnectionStatus) {
    return getAsrConnectionStatusText(status, t);
  }
  function asrConnectionStatusOk(status: AsrConnectionStatus) {
    return isAsrConnectionStatusOk(status);
  }
  function formatEnabledTriggers() {
    return getEnabledTriggersText(config, snapshot.hotkey, t, formatHotkey);
  }
  function micStatusText() {
    const device = currentAudioDevice();
    if (!device) return !configLoaded && setupStatus?.has_audio_device ? t("setupMicDetected") : t("micUnavailable");
    return recording
      ? t("micMonitoring", { device: device.name })
      : t("micConnected", { device: device.name });
  }
  function sidebarMicStatusText() {
    return currentAudioDevice() || (!configLoaded && setupStatus?.has_audio_device)
      ? t("sidebarMicConnected")
      : t("sidebarMicUnavailable");
  }
  function updateHotwords(value: string) {
    config.context.hotwords = normalizeHotwords(value);
  }

  function effectiveHotwords() {
    return effectiveHotwordsList;
  }

  function hotwordCount() {
    return countManualHotwords(config);
  }

  function tidyHotwords() {
    config.context.hotwords = dedupeHotwords(config.context.hotwords);
    notifications.show(t("hotwordsTidied"), "success");
  }

  let clearingHotwords = false;

  async function clearHotwords() {
    if (hotwordCount() === 0 || clearingHotwords) return;
    if (browser) {
      clearingHotwords = true;
      let confirmed = false;
      try {
        confirmed = await confirmDialog.ask({
          title: t("clearHotwords"),
          body: t("clearHotwordsConfirm"),
          confirmLabel: t("confirmClearAction"),
          cancelLabel: t("closePromptCancel"),
          tone: "danger",
        });
      } finally {
        clearingHotwords = false;
      }
      if (!confirmed) return;
    }
    config.context.hotwords = [];
    notifications.show(t("hotwordsCleared"), "success");
  }

  function updatePromptContext(value: string) {
    config.context.prompt_context = value
      .split("\n")
      .map((text) => text.trim())
      .filter(Boolean)
      .map((text) => ({ text }));
  }

  function restoreDefaultLlmPrompt() {
    config.llm_post_edit.system_prompt = fallbackConfig.llm_post_edit.system_prompt;
    config.llm_post_edit.user_prompt_template = fallbackConfig.llm_post_edit.user_prompt_template;
    notifications.show(t("defaultPromptRestored"), "success");
  }

  function previewFinalPrompt() {
    const sampleText = t("promptPreviewSampleText");
    promptPreviewText = buildFinalPromptPreview(config, sampleText, effectiveHotwords(), {
      dictionary: t("promptPreviewUserDictionary"),
      dictionaryPurpose: t("promptPreviewUserDictionaryPurpose"),
      dictionaryEnd: t("promptPreviewUserDictionaryEnd"),
      context: t("promptPreviewContextTitle"),
      contextPurpose: t("promptPreviewContextPurpose"),
      contextEnd: t("promptPreviewContextEnd"),
      recentContext: t("promptPreviewRecentContextTitle"),
      recentContextPurpose: t("promptPreviewRecentContextPurpose"),
      recentContextEnd: t("promptPreviewRecentContextEnd"),
      recentContextPlaceholder: t("promptPreviewRecentContextPlaceholder"),
      screenOcrContext: t("promptPreviewScreenOcrTitle"),
      screenOcrPurpose: t("promptPreviewScreenOcrPurpose"),
      screenOcrEnd: t("promptPreviewScreenOcrEnd"),
      screenOcrPlaceholder: t("promptPreviewScreenOcrPlaceholder"),
      screenScreenshotContext: t("promptPreviewScreenScreenshotTitle"),
      screenScreenshotPurpose: t("promptPreviewScreenScreenshotPurpose"),
      screenScreenshotEnd: t("promptPreviewScreenScreenshotEnd"),
      screenScreenshotPlaceholder: t("promptPreviewScreenScreenshotPlaceholder"),
      referenceRules: t("promptPreviewReferenceRules"),
      systemPrompt: t("systemPrompt"),
      userPromptTemplate: t("userPromptTemplate"),
      empty: t("promptPreviewEmpty"),
      summaryTitle: t("promptPreviewSummaryTitle"),
      sceneContextSummary: t("promptPreviewSceneContextSummary"),
      recentContextPolicyDisabled: t("promptPreviewRecentContextPolicyDisabled"),
      recentContextPolicyEnabled: t("promptPreviewRecentContextPolicyEnabled"),
      recentContextPolicyNeedsLocal: t("promptPreviewRecentContextPolicyNeedsLocal"),
      screenScreenshotPolicyEnabled: t("promptPreviewScreenScreenshotPolicyEnabled"),
      screenOcrPolicyEnabled: t("promptPreviewScreenOcrPolicyEnabled"),
      screenOcrPolicyDisabled: t("promptPreviewScreenOcrPolicyDisabled"),
      actualPromptTitle: t("promptPreviewActualPromptTitle"),
    });
  }

  function closePromptPreview() {
    promptPreviewText = "";
  }

  async function copyPromptPreview() {
    if (!browser || !promptPreviewText) return;
    try {
      await navigator.clipboard.writeText(promptPreviewText);
      notifications.show(t("promptPreviewCopied"), "success");
    } catch (err) {
      logFrontendError(`copy prompt preview failed: ${formatFrontendError(err)}`);
      notifications.show(t("operationFailedGeneric"), "error");
    }
  }

  function setInputDevice(value: string | number | null) {
    if (value === null || value === "") {
      config.audio.input_device = null;
      config.audio.input_device_name = null;
      return;
    }
    const index = Number(value);
    const device = audioDevices.find((item) => item.index === index);
    config.audio.input_device = index;
    config.audio.input_device_name = device?.name ?? null;
  }

  function formatNumber(value: number) {
    return formatNumberForLanguage(value, language);
  }
  function inputStatus(): "idle" | "listening" | "error" {
    if (isSessionErrorState(sessionPhase, sessionErrorCode)) return "error";
    return recording || isSessionBusy() ? "listening" : "idle";
  }
  function inputStatusLabel() {
    const status = inputStatus();
    if (status === "error") {
      return isConfigErrorCode(sessionErrorCode) || requiresAsrAuth() ? t("setupRequired") : t("inputError");
    }
    if (sessionPhase === "starting") return t("sessionStarting");
    if (sessionPhase === "stopping") return t("sessionStopping");
    if (sessionPhase === "waiting_final_result") return t("sessionWaitingFinal");
    if (sessionPhase === "post_editing") return t("sessionPostEditing");
    if (sessionPhase === "pasting") return t("sessionPasting");
    if (sessionPhase === "succeeded") return t("lastOutcomeSuccessTitle");
    return recording ? t("recordingPreview") : t("idle");
  }
  function inputStatusDesc() {
    const status = inputStatus();
    if (status === "error") return statusMessage;
    const hintKey = busyPhaseHintKey(sessionPhase);
    if (hintKey) return t(hintKey, { hotkey: startTriggerText() });
    return sessionPhaseMessage(sessionPhase);
  }
  function configSaveState() {
    return configController.configSaveState(isOverlay);
  }
  function formatSavedHours(hours: number) {
    return formatSavedHoursForLanguage(hours, t);
  }
  function hasAuth(configValue = config) {
    return configHasAuth(configValue);
  }
  function hasLlmApiConfig(configValue = config) {
    return configHasLlmApiConfig(configValue);
  }
  function llmApiStatusText() {
    return hasLlmApiConfig() ? t("llmApiConfigured") : t("llmApiMissing");
  }
  function llmTestStatusText() {
    return llmAutoAdapt.statusText();
  }
  function requiresAsrAuth(configValue?: AppConfig, exists?: boolean) {
    return configRequiresAsrAuth({
      configLoaded,
      setupStatus,
      config,
      configExists,
      targetConfig: configValue,
      targetExists: exists,
    });
  }
  function authGateMessage() {
    return !configExists ? t("setupMissingFile") : t("authGateNotice");
  }
  function setupRequiredMessage() {
    return !configExists ? t("setupMissingFile") : t("setupMissingAuth");
  }
  function requireAsrAuthGate(showNotice = true) {
    if (!requiresAsrAuth()) return false;
    statusMessage = authGateMessage();
    settingsNav.focusAsrAuthSettings();
    if (showNotice) notifications.show(statusMessage, "warning");
    return true;
  }
  function configSetupMessage(loaded: LoadedConfig | null) {
    return getConfigSetupMessage(loaded, t);
  }
  function userErrorDetail(code: string | null | undefined, fallback = ""): UserErrorDetail {
    return getUserErrorDetail(code, fallback, language, t);
  }
  function userErrorMessage(code: string | null | undefined, fallback = "") {
    return getUserErrorMessage(code, fallback, language, t);
  }
  function activeUserErrorDetail() {
    if (inputStatus() !== "error") return null;
    return userErrorDetail(sessionErrorCode, statusMessage);
  }
  function activeUserErrorActions() {
    if (inputStatus() !== "error") return [];
    if (requiresAsrAuth() || isConfigErrorCode(sessionErrorCode)) return actionsForUserError("ASR_AUTH_MISSING");
    return actionsForUserError(sessionErrorCode);
  }
  function handleUserErrorAction(action: UserErrorAction) {
    switch (action) {
      case "retry_recording":
        if (!isSessionBusy() && !requiresAsrAuth()) void toggleRecordingFromUi();
        break;
      case "open_api_config":
        settingsNav.scrollToSettingsPanel("settings-auth");
        break;
      case "open_options": {
        const panel = settingsPanelForError(statusMessage, sessionErrorCode);
        if (panel === "settings-audio") settingsNav.scrollToSettingsPanel(panel);
        else settingsNav.selectSection("Options");
        break;
      }
      case "open_setup_guide":
        void openSetupGuide();
        break;
      case "copy_diagnostic_report":
        void diagnostics.copyReport();
        break;
      case "open_log":
        void diagnostics.openLog();
        break;
    }
  }
  function appShellProps() {
    return {
      uiCompact,
      windowHidden: !mainWindowVisible,
      selectedSection: settingsNav.selectedSection,
      language,
      recording,
      sessionBusy: isSessionBusy(),
      configSaveState: configSaveState(),
      configSaveError: configController.lastSaveError,
      inputStatus: inputStatus(),
      inputStatusLabel: inputStatusLabel(),
      micBars,
      requiresAsrAuth: requiresAsrAuth(),
      t,
      micStatusText,
      sidebarMicStatusText,
      micBarHeight,
      micBarOpacity,
      onSelectSection: settingsNav.selectSection,
      onOpenMicrophoneSettings: () => settingsNav.scrollToSettingsPanel("settings-audio"),
      onSetLanguage: setLanguage,
      onHideToTray: windows.hideToTrayFromTitlebar,
      onRequestClose: windows.requestClose,
      onRetrySave: () => {
        void configController.retryFailedSave();
      },
      onMinimize: windows.minimize,
      onToggleMaximize: windows.toggleMaximize,
    };
  }
  function appContentProps() {
    return {
      selectedSection: settingsNav.selectedSection,
      requestedPanel: settingsNav.requestedPanel,
      language,
      onSetLanguage: setLanguage,
      stats: stats.snapshot,
      t,
      uiCompact,
      recording,
      saving: configController.saving,
      inputStatus: inputStatus(),
      inputStatusLabel: inputStatusLabel(),
      inputStatusDesc: inputStatusDesc(),
      requiresAsrAuth: requiresAsrAuth(),
      setupRequiredMessage,
      activeErrorCode: sessionErrorCode,
      activeErrorDetail: activeUserErrorDetail(),
      activeErrorActions: activeUserErrorActions(),
      lastSessionOutcome,
      recoveryText,
      lastAudioQualityDiagnostic,
      sessionBusy: isSessionBusy(),
      snapshotHotkey: snapshot.hotkey,
      startTriggerText: startTriggerText(),
      chineseTypingCharsPerMinute,
      configExists,
      setupChecking: setupStatusLoading && !setupStatus,
      setupStatusReady: setupIsReady(),
      setupStatusItems: derivedSetupStatusItems,
      setupWarnings: localizedSetupWarnings,
      setupWarningCount: derivedSetupWarningCount,
      testingAsr,
      testingLlm,
      testingScreenContext,
      screenContextTestResult,
      hotkeyCaptureState: hotkeyCapture.state,
      hotkeyValidationMessage: hotkeyCapture.validationMessage,
      overlayColorPresets,
      overlayOpacityPresets,
      audioDevices,
      refreshingAudioDevices: setupStatusLoading,
      updateStatus: updates.status,
      checkingUpdate: updates.checking,
      installingUpdate: updates.installing,
      openingLog: diagnostics.openingLog,
      copyingDiagnosticReport: diagnostics.copyingReport,
      generatingAutoHotwords: autoHotwords.generating,
      clearingAutoHotwordHistory: autoHotwords.clearingHistory,
      refreshingAutoHotwordStatus: autoHotwords.refreshingStatus,
      autoHotwordError: autoHotwords.error,
      showAutoHotwordDetails: autoHotwords.showDetails(),
      hasLlmApiConfig: hasLlmApiConfig(),
      hotwordCount: hotwordCount(),
      effectiveHotwordCount: effectiveHotwordsList.length,
      acceptedAutoHotwordCount: autoHotwords.acceptedCount(),
      selectedAutoHotwordCount: autoHotwords.selectedCount(),
      autoHotwordStatusText: autoHotwords.statusText(),
      llmApiStatusText: llmApiStatusText(),
      llmTestStatusText: llmTestStatusText(),
      llmTestStatusTone: llmAutoAdapt.statusTone(),
      llmTestSummary,
      fieldError,
      candidateConfidenceLabel,
      formatHotkey,
      formatNumber,
      formatHours,
      formatSavedHours,
      weeklySavedHours: stats.weeklySavedHours,
      usageTipText: stats.usageTipText,
      weeklyActivityText: stats.weeklyActivityText,
      setupActionText,
      overlayBackgroundRgb: overlay.backgroundRgb,
      overlayOpacity: overlay.opacity,
      overlayTextColor: overlay.textColor,
      overlayPresetActive: overlay.presetActive,
      overlayOpacityPresetActive: overlay.opacityPresetActive,
      overlayOpacityLabel,
      updatePanelTitle: updates.panelTitle,
      updatePanelDescription: updates.panelDescription,
      updateMetaText: updates.metaText,
      historySummaryCards: stats.historySummaryCards,
      recentSevenDayDisplayRows: stats.recentSevenDayDisplayRows,
      historyHasData: stats.hasData(),
      privacyStatus: privacy.status,
      privacyRefreshing: privacy.refreshing,
      privacyClearingRecentContext: privacy.clearingRecentContext,
      privacyClearingAutoHotwordHistory: privacy.clearingAutoHotwordHistory,
      privacyClearingUsageStats: privacy.clearingUsageStats,
      onOpenSettings: openSettings,
      onOpenSetupGuide: openSetupGuide,
      onOpenRecordingTroubleshooting: openRecordingTroubleshooting,
      onUserErrorAction: handleUserErrorAction,
      onCopyLastOutcomeText: copyLastOutcomeText,
      onClearLastOutcome: clearLastOutcome,
      onCopyRecoveryText: copyRecoveryText,
      onClearRecoveryText: clearRecoveryText,
      onToggleRecording: toggleRecordingFromUi,
      onSelectSection: settingsNav.selectSection,
      onUpdateHotwords: updateHotwords,
      onTidyHotwords: tidyHotwords,
      onClearHotwords: clearHotwords,
      onUpdatePromptContext: updatePromptContext,
      onOptionEnabledNotice: maybeShowOptionEnabledNotice,
      onRestoreDefaultPrompt: restoreDefaultLlmPrompt,
      onPreviewFinalPrompt: previewFinalPrompt,
      onOpenLlmApiSettings: settingsNav.openLlmApiSettings,
      onGenerateAutoHotwords: autoHotwords.generate,
      onClearAutoHotwordHistory: autoHotwords.clearHistory,
      onRefreshAutoHotwordStatus: autoHotwords.refreshStatus,
      onUpdateAcceptedAutoHotwords: autoHotwords.updateAccepted,
      onTidyAcceptedAutoHotwords: autoHotwords.tidyAccepted,
      onClearAcceptedAutoHotwords: autoHotwords.clearAccepted,
      onApplySelectedAutoHotwords: autoHotwords.applySelected,
      onScrollToSettingsPanel: settingsNav.scrollToSettingsPanel,
      onRefreshSetupStatus: refreshSetupStatus,
      onSetupAction: handleSetupAction,
      onOpenDoubaoAsrDocs: openDoubaoAsrDocs,
      onOpenAliyunAsrDocs: openAliyunAsrDocs,
      onTestAsrConfig: testAsrConfig,
      onAsrAuthChange: clearAuthFieldErrors,
      onTestLlmConfig: testLlmConfig,
      onLlmThinkingStrategyChange: llmAutoAdapt.markManualStrategyChange,
      onTestScreenContext: testScreenContext,
      onClearScreenContextPreview: clearScreenContextPreview,
      onHotkeyKeydown: hotkeyCapture.handleKeydown,
      onBeginHotkeyCapture: hotkeyCapture.beginCapture,
      onCancelHotkeyCapture: hotkeyCapture.cancelCapture,
      onRefreshAudioDevices: refreshAudioDevices,
      onApplyOverlayPreset: overlay.applyPreset,
      onApplyOverlayOpacity: overlay.applyOpacity,
      onSetInputDevice: setInputDevice,
      onCheckUpdate: updates.check,
      onDownloadLatestUpdate: updates.downloadLatest,
      onOpenLog: diagnostics.openLog,
      onCopyDiagnosticReport: diagnostics.copyReport,
      onRefreshPrivacyStatus: privacy.refreshStatus,
      onOpenRecentContextSettings: () => settingsNav.scrollToSettingsPanel("settings-prompt-context"),
      onOpenAutoHotwordSettings: () => settingsNav.scrollToSettingsPanel("settings-auto-hotwords"),
      onOpenScreenContextSettings: () => settingsNav.scrollToSettingsPanel("settings-screen-context"),
      onOpenOutputSettings: () => settingsNav.scrollToSettingsPanel("settings-basic-output"),
      onClearPrivacyRecentContext: privacy.clearRecentContext,
      onClearPrivacyAutoHotwordHistory: privacy.clearAutoHotwordHistory,
      onClearPrivacyUsageStats: privacy.clearUsageStats,
    };
  }
  function openSettings() {
    settingsNav.scrollToSettingsPanel("settings-auth");
  }
  async function openSetupGuide() {
    await safeInvoke<void>("open_setup_guide");
  }
  async function openDoubaoAsrDocs() {
    await safeInvoke<void>("open_doubao_asr_docs", { mode: config.auth.mode });
  }
  async function openAliyunAsrDocs() {
    await safeInvoke<void>("open_aliyun_asr_docs");
  }

  return {
    get isOverlay() { return isOverlay; },
    get recording() { return recording; },
    get overlayMode() { return overlay.mode; },
    get overlayFontSize() { return overlay.fontSize; },
    get overlayDisplayLines() { return overlay.displayLines; },
    get overlayTextElement() { return overlay.textElement; },
    set overlayTextElement(value: HTMLDivElement | null) { overlay.textElement = value; },
    get overlayRootStyle() { return overlay.rootStyle; },
    get overlayPhase() { return sessionPhase; },
    get overlayVisible() { return overlay.visible; },
    get overlayDismissing() { return overlay.dismissing; },
    get actionNotice() { return notifications.message; },
    get actionNoticeKind() { return notifications.kind; },
    get actionNoticeActionLabel() { return notifications.actionLabel; },
    get actionNoticeActionBusyLabel() { return notifications.actionBusyLabel; },
    get actionNoticeActionBusy() { return notifications.actionBusy; },
    get actionNoticeActionIcon() { return notifications.actionIcon; },
    get actionNoticeActionTone() { return notifications.actionTone; },
    get actionNoticeCloseLabel() { return t("noticeClose"); },
    get closePromptVisible() { return windows.closePromptVisible; },
    get saveFailurePromptVisible() { return windows.saveFailurePromptVisible; },
    get saveFailurePromptTitle() { return t("saveFailurePromptTitle"); },
    get saveFailurePromptBody() { return t("saveFailurePromptBody"); },
    get saveFailurePromptError() { return configController.lastSaveError; },
    get saveFailureRetryLabel() { return configController.saving ? t("settingsSaving") : t("saveFailureRetry"); },
    get saveFailureDiscardLabel() { return t("saveFailureDiscard"); },
    get saveFailureCancelLabel() { return t("saveFailureCancel"); },
    get configEditable() { return canEditLoadedConfig(configLoadState); },
    get savingConfig() { return configController.saving; },
    get closePromptTitle() {
      return windows.closePromptBehavior === "ask_every_time"
        ? t("closePromptAskTitle")
        : t("closePromptTitle");
    },
    get closePromptBody() {
      return windows.closePromptBehavior === "ask_every_time"
        ? t("closePromptAskBody")
        : t("closePromptBody");
    },
    get closePromptGotItLabel() {
      return windows.closePromptBehavior === "ask_every_time"
        ? t("closePromptGotIt")
        : t("closePromptHideThisTime");
    },
    get closePromptDontShowAgainLabel() { return t("closePromptDontShowAgain"); },
    get closePromptEmphasizeDontShowAgain() { return windows.closePromptBehavior === "close_to_tray"; },
    get closePromptExitLabel() { return t("closePromptExit"); },
    get closePromptCancelLabel() { return t("closePromptCancel"); },
    get confirmDialogVisible() { return confirmDialog.visible; },
    get confirmDialogRequestId() { return confirmDialog.requestId; },
    get confirmDialogTitle() { return confirmDialog.title; },
    get confirmDialogBody() { return confirmDialog.body; },
    get confirmDialogConfirmLabel() { return confirmDialog.confirmLabel; },
    get confirmDialogCancelLabel() { return confirmDialog.cancelLabel; },
    get confirmDialogTone() { return confirmDialog.tone; },
    get promptPreviewVisible() { return Boolean(promptPreviewText); },
    get promptPreviewTitle() { return t("promptPreviewDialogTitle"); },
    get promptPreviewText() { return promptPreviewText; },
    get promptPreviewCopyLabel() { return t("promptPreviewCopy"); },
    get promptPreviewCloseLabel() { return t("windowClose"); },
    get config() { return config; },
    set config(value: AppConfig) { config = value; },
    get autoHotwordCandidates() { return autoHotwords.candidates; },
    set autoHotwordCandidates(value: SelectableHotwordCandidate[]) { autoHotwords.candidates = value; },
    appShellProps,
    appContentProps,
    runActionNoticeAction: notifications.runAction,
    closeActionNotice: notifications.clear,
    overlayMeterBarScale: overlay.meterBarScale,
    closeWindowWithoutFuturePrompt: windows.closeWithoutFuturePrompt,
    exitFromClosePrompt: windows.exitFromPrompt,
    confirmClosePrompt: windows.confirmClosePrompt,
    cancelClosePrompt: windows.cancelClosePrompt,
    retrySaveAndContinue: windows.retrySaveAndContinue,
    discardAndContinue: windows.discardAndContinue,
    cancelSaveFailurePrompt: windows.cancelSaveFailurePrompt,
    confirmActionDialog: confirmDialog.confirm,
    cancelActionDialog: confirmDialog.cancel,
    closePromptPreview,
    copyPromptPreview,
  };
}
