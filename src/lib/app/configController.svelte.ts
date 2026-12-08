import { invoke } from "@tauri-apps/api/core";
import type { CopyKey } from "$lib/i18n";
import type {
  AppConfig,
  ConfigSaveError,
  ConfigValidationError,
  LoadedConfig,
  PersistConfigOptions,
} from "$lib/types/app";
import { clonePlain, configFingerprint, validationErrorMap } from "$lib/utils/config";
import { configSaveState as resolveConfigSaveState, type ConfigSaveState } from "$lib/utils/configPersistence";
import { localizeConfigSaveError, validateLocalConfigFields } from "$lib/utils/configValidation";
import { formatFrontendError } from "$lib/utils/frontendDiagnostics";

type ConfigControllerOptions = {
  autoSaveDelayMs: number;
  t: (key: CopyKey, values?: Record<string, string>) => string;
  getConfig: () => AppConfig;
  getConfigFingerprint?: () => string;
  setConfig: (config: AppConfig) => void;
  setSavedConfigFingerprint: (fingerprint: string) => void;
  getSettingsDirty: () => boolean;
  getConfigLoaded: () => boolean;
  setConfigExists: (value: boolean) => void;
  setSnapshotHotkey: (hotkey: string) => void;
  getValidationErrors: () => Record<string, string>;
  setValidationErrors: (errors: Record<string, string>) => void;
  validateHotkey: (hotkey: string) => string;
  requireAuthFields: (showNotice: boolean, focusTarget: boolean) => boolean;
  syncSetupStatusFromConfig: (config: AppConfig) => void;
  scrollToSettingsPanel: (panelId: string) => void;
  focusFirstValidationError: (errors: ConfigValidationError[]) => void;
  setStatusMessage: (message: string) => void;
  hasTauriApi: () => boolean;
  canAutoSave: () => boolean;
  logFrontendError: (message: string) => void;
  onConfigSaved?: (loaded: LoadedConfig) => void;
};

export function createConfigController(options: ConfigControllerOptions) {
  let saving = $state(false);
  let configSavedRecently = $state(false);
  let lastSaveError = $state("");
  let lastSaveErrorFingerprint = $state("");
  let lastRawSaveError: unknown = null;
  let lastPersistedConfig = clonePlain(options.getConfig());
  let autoSaveTimer: ReturnType<typeof setTimeout> | undefined;
  let configSavedIndicatorTimer: ReturnType<typeof setTimeout> | undefined;
  let inFlightSavePromise: Promise<LoadedConfig | null> | null = null;
  let inFlightFlushPromise: Promise<boolean> | null = null;
  let activeSaveError = $derived(
    lastSaveError && options.getSettingsDirty() && currentConfigFingerprint() === lastSaveErrorFingerprint
      ? lastSaveError
      : "",
  );

  function currentConfigFingerprint() {
    return options.getConfigFingerprint ? options.getConfigFingerprint() : configFingerprint(options.getConfig());
  }

  function clearAutoSaveTimer() {
    if (autoSaveTimer !== undefined) globalThis.clearTimeout(autoSaveTimer);
    autoSaveTimer = undefined;
  }

  function clearConfigSavedIndicatorTimer() {
    if (configSavedIndicatorTimer !== undefined) globalThis.clearTimeout(configSavedIndicatorTimer);
    configSavedIndicatorTimer = undefined;
  }

  function markConfigSavedRecently() {
    clearConfigSavedIndicatorTimer();
    configSavedRecently = true;
    configSavedIndicatorTimer = globalThis.setTimeout(() => {
      configSavedRecently = false;
      configSavedIndicatorTimer = undefined;
    }, 2400);
  }

  function applyLoadedConfig(loaded: LoadedConfig) {
    lastPersistedConfig = clonePlain(loaded.data);
    clearSaveError();
    options.setConfig(loaded.data);
    options.setSavedConfigFingerprint(configFingerprint(loaded.data));
    options.setConfigExists(loaded.exists);
  }

  function scheduleAutoSaveConfig() {
    if (!options.canAutoSave()) return;
    clearAutoSaveTimer();
    autoSaveTimer = globalThis.setTimeout(() => {
      autoSaveTimer = undefined;
      void autoSaveConfig();
    }, options.autoSaveDelayMs);
  }

  async function autoSaveConfig() {
    if (!options.canAutoSave() || !options.getSettingsDirty()) return;
    if (saving) {
      scheduleAutoSaveConfig();
      return;
    }
    await persistConfig({ enforceAuth: false, focusErrors: false });
  }

  async function persistConfig(saveOptions: PersistConfigOptions = {}) {
    const { enforceAuth = true, focusErrors = true } = saveOptions;
    if (saving) return null;
    const configToSave = clonePlain(options.getConfig());
    const saveFingerprint = configFingerprint(configToSave);
    saving = true;
    const savePromise = (async (): Promise<LoadedConfig | null> => {
      try {
        options.setValidationErrors({});
        lastRawSaveError = null;
        const hotkeyError = options.validateHotkey(configToSave.hotkey);
        if (hotkeyError) {
          markSaveError(hotkeyError, saveFingerprint);
          options.setValidationErrors({ hotkey: hotkeyError });
          options.setStatusMessage(hotkeyError);
          if (focusErrors) options.scrollToSettingsPanel("settings-output");
          return null;
        }
        const localErrors = validateLocalConfigFields(configToSave, lastPersistedConfig, options.t);
        if (localErrors.length > 0) {
          const summary = options.t("validationFailed");
          markSaveError(summary, saveFingerprint);
          options.setValidationErrors(validationErrorMap(localErrors));
          if (focusErrors) options.focusFirstValidationError(localErrors);
          options.setStatusMessage(summary);
          return null;
        }
        if (enforceAuth && !options.requireAuthFields(focusErrors, focusErrors)) {
          markSaveError(options.t("validationFailed"), saveFingerprint);
          return null;
        }
        if (!options.hasTauriApi()) {
          options.setStatusMessage(options.t("browserPreview"));
          return null;
        }
        const result = await invoke<LoadedConfig>("save_app_config", { config: configToSave });
        if (result) {
          lastPersistedConfig = clonePlain(result.data);
          clearSaveError();
          const resultFingerprint = configFingerprint(result.data);
          const currentFingerprint = currentConfigFingerprint();
          options.setSavedConfigFingerprint(resultFingerprint);
          if (currentFingerprint === saveFingerprint) options.setConfig(result.data);
          options.setSnapshotHotkey(result.data.hotkey);
          options.syncSetupStatusFromConfig(result.data);
          options.setConfigExists(result.exists);
          options.setStatusMessage(options.t("configSaved"));
          markConfigSavedRecently();
          options.onConfigSaved?.(result);
        }
        return result;
      } catch (error) {
        lastRawSaveError = error;
        const saveError = parseConfigSaveError(error);
        markSaveError(saveError.message || options.t("validationFailed"), saveFingerprint);
        const errors = saveError.errors ?? [];
        options.setValidationErrors(validationErrorMap(errors));
        if (focusErrors) options.focusFirstValidationError(errors);
        options.setStatusMessage(saveError.message || options.t("validationFailed"));
        options.logFrontendError(`save config failed: ${formatFrontendError(error)}`);
        return null;
      } finally {
        saving = false;
      }
    })().finally(() => {
      if (inFlightSavePromise === savePromise) {
        inFlightSavePromise = null;
      }
    });
    inFlightSavePromise = savePromise;
    return savePromise;
  }

  function parseConfigSaveError(error: unknown): ConfigSaveError {
    return localizeConfigSaveError(error, options.t);
  }

  function flushPendingSave(): Promise<boolean> {
    if (inFlightFlushPromise) return inFlightFlushPromise;
    const flushPromise = (async (): Promise<boolean> => {
      clearAutoSaveTimer();
      while (inFlightSavePromise) {
        await inFlightSavePromise;
      }
      if (!options.getConfigLoaded() || !options.hasTauriApi()) return true;
      if (!options.getSettingsDirty()) return !activeSaveError;
      const saved = await persistConfig({ enforceAuth: false, focusErrors: false });
      return Boolean(saved) && !options.getSettingsDirty();
    })().finally(() => {
      if (inFlightFlushPromise === flushPromise) {
        inFlightFlushPromise = null;
      }
    });
    inFlightFlushPromise = flushPromise;
    return flushPromise;
  }

  function refreshLocalizedErrors() {
    if (!activeSaveError && Object.keys(options.getValidationErrors()).length === 0) return;
    const current = options.getConfig();
    const fingerprint = currentConfigFingerprint();
    const hotkeyError = options.validateHotkey(current.hotkey);
    if (hotkeyError) {
      markSaveError(hotkeyError, fingerprint);
      options.setValidationErrors({ hotkey: hotkeyError });
      return;
    }
    const localErrors = validateLocalConfigFields(current, lastPersistedConfig, options.t);
    if (localErrors.length > 0) {
      markSaveError(options.t("validationFailed"), fingerprint);
      options.setValidationErrors(validationErrorMap(localErrors));
      return;
    }
    if (lastRawSaveError !== null) {
      const localized = localizeConfigSaveError(lastRawSaveError, options.t);
      markSaveError(localized.message || options.t("validationFailed"), fingerprint);
      options.setValidationErrors(validationErrorMap(localized.errors ?? []));
    }
  }

  function fieldError(field: string) {
    return options.getValidationErrors()[field] ?? "";
  }

  function configSaveState(isOverlay: boolean): ConfigSaveState {
    if (!options.getConfigLoaded() || !options.hasTauriApi() || isOverlay) return "idle";
    return resolveConfigSaveState({
      loaded: true,
      dirty: options.getSettingsDirty(),
      saving,
      savedRecently: configSavedRecently,
      lastSaveError: activeSaveError,
    });
  }

  function markSaveError(message: string, fingerprint: string) {
    lastSaveError = message;
    lastSaveErrorFingerprint = fingerprint;
    clearConfigSavedIndicatorTimer();
    configSavedRecently = false;
  }

  function clearSaveError() {
    lastSaveError = "";
    lastSaveErrorFingerprint = "";
    lastRawSaveError = null;
  }

  function handleConfigReverted() {
    clearAutoSaveTimer();
    if (!lastSaveError) return;
    clearSaveError();
    options.setValidationErrors({});
  }

  async function retryFailedSave() {
    return persistConfig({ enforceAuth: false, focusErrors: true });
  }

  function discardUnsavedChanges() {
    clearAutoSaveTimer();
    clearSaveError();
    options.setValidationErrors({});
    options.setConfig(clonePlain(lastPersistedConfig));
    options.setSavedConfigFingerprint(configFingerprint(lastPersistedConfig));
  }

  function dispose() {
    clearAutoSaveTimer();
    clearConfigSavedIndicatorTimer();
  }

  return {
    get saving() { return saving; },
    get configSavedRecently() { return configSavedRecently; },
    get lastSaveError() { return activeSaveError; },
    applyLoadedConfig,
    scheduleAutoSaveConfig,
    handleConfigReverted,
    persistConfig,
    flushPendingSave,
    refreshLocalizedErrors,
    retryFailedSave,
    discardUnsavedChanges,
    fieldError,
    configSaveState,
    dispose,
  };
}
