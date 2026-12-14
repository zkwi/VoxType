import type { CopyKey, Language, UserErrorDetail } from "$lib/i18n";
import { userErrorDetails } from "$lib/i18n";
import type { AppConfig, LoadedConfig, Section, SessionPhase } from "$lib/types/app";
import type { SetupStatus } from "$lib/utils/setupStatus";
import { hasAsrProviderConfig } from "$lib/utils/asrProvider";
import { hasLlmAdapterTestConfig } from "$lib/utils/llmConfig";

type Translate = (key: CopyKey, values?: Record<string, string>) => string;

export function hasAuth(config: AppConfig) {
  return hasAsrProviderConfig(config);
}

export function hasLlmApiConfig(config: AppConfig) {
  return hasLlmAdapterTestConfig(config);
}

export function requiresAsrAuth(params: {
  configLoaded: boolean;
  setupStatus: SetupStatus | null;
  config: AppConfig;
  configExists: boolean;
  targetConfig?: AppConfig;
  targetExists?: boolean;
}) {
  if (params.targetConfig === undefined && params.targetExists === undefined && !params.configLoaded) {
    return params.setupStatus ? params.setupStatus.missing_auth : false;
  }
  const config = params.targetConfig ?? params.config;
  const exists = params.targetExists ?? params.configExists;
  return !exists || !hasAuth(config);
}

export function configSetupMessage(loaded: LoadedConfig | null, t: Translate) {
  if (!loaded) return "";
  if (!loaded.exists) return t("setupMissingFile");
  if (!hasAuth(loaded.data)) return t("setupMissingAuth");
  return "";
}

export function sectionForSettingsPanel(targetId: string): Section {
  if (
    targetId === "settings-hotwords" ||
    targetId === "settings-auto-hotwords" ||
    targetId === "settings-screen-context" ||
    targetId === "settings-prompt-context" ||
    targetId === "settings-llm-prompt"
  ) {
    return "Hotwords";
  }
  if (targetId === "settings-auth" || targetId === "settings-asr-language" || targetId === "settings-llm-api") {
    return "ApiConfig";
  }
  return "Options";
}

export function settingsPanelForSetupAction(action: string) {
  if (action === "asr_auth") return "settings-auth";
  if (action === "audio") return "settings-audio";
  if (action === "typing") return "settings-basic-output";
  return "settings-output";
}

export function isConfigErrorCode(code: string | null | undefined) {
  return code === "CONFIG_MISSING" || code === "ASR_AUTH_MISSING";
}

export function isLlmConfigErrorCode(code: string | null | undefined) {
  return Boolean(code?.startsWith("LLM_"));
}

export function isSessionErrorState(phase: SessionPhase, errorCode?: string | null) {
  return phase === "failed" || Boolean(errorCode);
}

export function shouldShowSetupAlert(params: {
  requiresAsrAuth: boolean;
  inputStatus: "idle" | "listening" | "error";
  hasActiveErrorDetail: boolean;
  errorCode: string | null | undefined;
}) {
  if (!params.requiresAsrAuth) return false;
  if (
    params.inputStatus === "error" &&
    params.hasActiveErrorDetail &&
    isConfigErrorCode(params.errorCode)
  ) {
    return false;
  }
  return true;
}

export function isConfigError(message: string, code?: string | null) {
  if (isConfigErrorCode(code)) return true;
  if (code) return false;
  return (
    message.includes("ASR 未配置") ||
    message.includes("config.toml") ||
    message.includes("app_key") ||
    message.includes("access_key") ||
    message.includes("豆包 ASR 认证") ||
    message.includes("豆包 ASR Key") ||
    message.includes("阿里云 ASR") ||
    message.includes("阿里雲 ASR") ||
    message.includes("Workspace ID") ||
    message.includes("Doubao ASR") ||
    message.includes("App Key") ||
    message.includes("Access Key") ||
    message.includes("Resource ID")
  );
}

export function isLlmConfigError(message: string, code?: string | null) {
  if (isLlmConfigErrorCode(code)) return true;
  if (code) return false;
  const lower = message.toLowerCase();
  return (
    message.includes("大模型") ||
    message.includes("LLM") ||
    message.includes("Base URL") ||
    message.includes("llm_post_edit.") ||
    lower.includes("ai polishing") ||
    lower.includes("thinking adapter") ||
    lower.includes("thinking strategy")
  );
}

export function userErrorDetail(
  code: string | null | undefined,
  fallback: string,
  language: Language,
  t: Translate,
): UserErrorDetail {
  const matchedDetail = code ? userErrorDetails[language][code] : undefined;
  if (matchedDetail) return matchedDetail;
  if (isConfigError(fallback, code)) return userErrorDetails[language].ASR_AUTH_MISSING;
  if (fallback.includes("剪贴板") || fallback.includes("剪貼簿") || fallback.toLowerCase().includes("clipboard")) {
    return userErrorDetails[language].CLIPBOARD_WRITE_FAILED;
  }
  if (fallback.includes("麦克风") || fallback.includes("麥克風") || fallback.toLowerCase().includes("microphone")) {
    return userErrorDetails[language].MIC_START_FAILED;
  }
  return {
    title: t("inputError"),
    cause: t("genericErrorCause"),
    action: t("genericErrorAction"),
  };
}

export function userErrorMessage(
  code: string | null | undefined,
  fallback: string,
  language: Language,
  t: Translate,
) {
  const detail = userErrorDetail(code, fallback, language, t);
  const separator = language === "en" ? ". " : "。";
  return `${detail.title}${separator}${detail.action}`;
}

export function shouldOpenSettingsForError(message: string, code?: string | null) {
  return (
    code === "CONFIG_MISSING" ||
    code === "ASR_AUTH_MISSING" ||
    code === "MIC_DEVICE_NOT_FOUND" ||
    code === "MIC_STREAM_FAILED" ||
    isConfigError(message, code) ||
    isLlmConfigError(message, code)
  );
}

export function settingsPanelForError(message: string, code?: string | null) {
  if (
    code === "MIC_DEVICE_NOT_FOUND" ||
    code === "MIC_START_FAILED" ||
    code === "ASR_NO_AUDIO" ||
    code === "MIC_STREAM_FAILED" ||
    (!code && (message.includes("麦克风") || message.includes("麥克風") || message.toLowerCase().includes("microphone")))
  ) {
    return "settings-audio";
  }
  if (isLlmConfigError(message, code)) {
    return "settings-llm-api";
  }
  return "settings-auth";
}
