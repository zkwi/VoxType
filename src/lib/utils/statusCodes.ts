import type { CopyKey, UserErrorCode } from "$lib/i18n";

type Translate = (key: CopyKey) => string;

const overlayStatusKeys: Record<string, CopyKey | undefined> = {
  starting: "overlayStatusStarting",
  recording: "overlayStatusRecording",
  post_editing: "overlayStatusPostEditing",
  empty: "overlayStatusEmpty",
  EMPTY_TRANSCRIPT: "overlayStatusEmpty",
  ASR_EMPTY_RESULT: "overlayStatusEmpty",
  paste_failed: "overlayStatusPasteFailed",
  PASTE_FAILED: "overlayStatusPasteFailed",
  CLIPBOARD_WRITE_FAILED: "overlayStatusClipboardWriteFailed",
  CLIPBOARD_NON_RESTORABLE: "clipboardNonRestorableWarning",
  CLIPBOARD_RESTORE_FAILED: "clipboardRestoreFailedWarning",
  MIC_DEVICE_NOT_FOUND: "overlayStatusMicMissing",
  MIC_START_FAILED: "overlayStatusMicStartFailed",
  MIC_STREAM_FAILED: "overlayStatusMicDisconnected",
  CONFIG_MISSING: "overlayStatusAsrAuthFailed",
  ASR_AUTH_MISSING: "overlayStatusAsrAuthFailed",
  ASR_AUTH_FAILED: "overlayStatusAsrAuthFailed",
  ASR_CONNECT_TIMEOUT: "overlayStatusAsrConnectTimeout",
  ASR_CONNECT_FAILED: "overlayStatusAsrConnectFailed",
  ASR_FINAL_TIMEOUT: "overlayStatusAsrFinalTimeout",
  ASR_CONNECTION_CLOSED: "overlayStatusAsrConnectionClosed",
  ASR_NO_AUDIO: "overlayStatusAsrNoAudio",
  ASR_NETWORK_FAILED: "overlayStatusAsrNetworkFailed",
  ASR_SERVICE_FAILED: "overlayStatusAsrServiceFailed",
};

const outputWarningKeys: Record<string, CopyKey | undefined> = {
  CLIPBOARD_NON_RESTORABLE: "clipboardNonRestorableWarning",
  CLIPBOARD_RESTORE_FAILED: "clipboardRestoreFailedWarning",
};

const overlayProgressStatusCodes = new Set(["starting", "recording", "post_editing"]);

export function isOverlayErrorStatusCode(statusCode: string | null | undefined): boolean {
  if (!statusCode) return false;
  if (overlayProgressStatusCodes.has(statusCode)) return false;
  return (
    statusCode in overlayStatusKeys ||
    statusCode.startsWith("MIC_") ||
    statusCode.startsWith("ASR_") ||
    statusCode.startsWith("CLIPBOARD_") ||
    statusCode.startsWith("PASTE_") ||
    statusCode.startsWith("CONFIG_") ||
    statusCode.endsWith("_FAILED") ||
    statusCode.endsWith("_TIMEOUT") ||
    statusCode.endsWith("_MISSING") ||
    statusCode.endsWith("_CLOSED")
  );
}

export function overlayStatusText(
  statusCode: string | null | undefined,
  fallbackText: string,
  t: Translate,
) {
  const key = statusCode ? overlayStatusKeys[statusCode] : undefined;
  return key ? t(key) : fallbackText;
}

export function outputWarningText(
  warningCode: string | null | undefined,
  fallbackWarning: string,
  t: Translate,
) {
  const key = warningCode ? outputWarningKeys[warningCode] : undefined;
  return key ? t(key) : fallbackWarning;
}

export function invokeErrorCode(command: string): UserErrorCode | null {
  if (command === "check_for_update") return "UPDATE_CHECK_FAILED";
  if (command === "download_and_install_update") return "UPDATE_DOWNLOAD_FAILED";
  return null;
}
