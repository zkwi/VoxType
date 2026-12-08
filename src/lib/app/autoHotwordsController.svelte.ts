import type { ConfirmRequest } from "$lib/app/confirmController.svelte";
import type { CopyKey } from "$lib/i18n";
import type {
  AppConfig,
  AutoHotwordStatus,
  ConnectionTestResult,
  HotwordGenerationResult,
  SelectableHotwordCandidate,
} from "$lib/types/app";
import {
  applySelectedAutoHotwords as mergeSelectedAutoHotwords,
  autoHotwordStatusText as formatAutoHotwordStatusText,
  mapGeneratedHotwordCandidates,
  showAutoHotwordDetails as shouldShowAutoHotwordDetails,
} from "$lib/utils/autoHotwords";
import { acceptedAutoHotwordCount as countAcceptedAutoHotwords, dedupeHotwords, normalizeHotwords } from "$lib/utils/hotwords";
import { clonePlain } from "$lib/utils/config";

export function syncMultilineDraft(currentDraft: string, externalItems: string[]): string {
  const externalText = externalItems.join("\n");
  const normalizedDraft = normalizeHotwords(currentDraft).join("\n");
  return normalizedDraft === externalText ? currentDraft : externalText;
}

type SafeInvoke = <T>(
  command: string,
  args?: Record<string, unknown>,
  quiet?: boolean,
) => Promise<T | null>;

type NoticeKind = "success" | "info" | "warning" | "error";

type AutoHotwordsControllerOptions = {
  getConfig: () => AppConfig;
  t: (key: CopyKey, values?: Record<string, string>) => string;
  formatNumber?: (value: number) => string;
  fieldError: (field: string) => string;
  effectiveHotwords: () => string[];
  getStatusMessage: () => string;
  setStatusMessage: (message: string) => void;
  showActionNotice: (message: string, kind: NoticeKind) => void;
  safeInvoke: SafeInvoke;
  requestConfirm?: (request: ConfirmRequest) => Promise<boolean>;
};

export function createAutoHotwordsController(options: AutoHotwordsControllerOptions) {
  let status = $state<AutoHotwordStatus | null>(null);
  let refreshingStatus = $state(false);
  let generating = $state(false);
  let clearingHistory = $state(false);
  let confirmingClearHistory = false;
  let confirmingClearAccepted = false;
  let candidates = $state<SelectableHotwordCandidate[]>([]);
  let error = $state("");
  const formatCount = (value: number) => (options.formatNumber ? options.formatNumber(value) : String(value));

  function acceptedCount() {
    return countAcceptedAutoHotwords(options.getConfig());
  }

  function selectedCount() {
    return candidates.filter((item) => item.selected).length;
  }

  function showDetails() {
    return shouldShowAutoHotwordDetails(options.getConfig(), options.fieldError);
  }

  function statusText() {
    return formatAutoHotwordStatusText(status, options.t, formatCount);
  }

  async function refreshStatus(showFeedback = false) {
    if (refreshingStatus) return;
    refreshingStatus = true;
    try {
      const result = await options.safeInvoke<AutoHotwordStatus>("get_auto_hotword_status", undefined, true);
      if (result) {
        status = result;
        if (showFeedback) options.showActionNotice(options.t("statusRefreshed"), "success");
      } else if (showFeedback) {
        options.showActionNotice(options.t("statusRefreshFailed"), "error");
      }
    } finally {
      refreshingStatus = false;
    }
  }

  async function generate() {
    if (generating) return;
    generating = true;
    error = "";
    try {
      const result = await options.safeInvoke<HotwordGenerationResult>(
        "generate_hotword_candidates",
        { config: clonePlain(options.getConfig()) },
        false,
      );

      if (!result) {
        error = options.getStatusMessage();
        return;
      }

      candidates = mapGeneratedHotwordCandidates(result.candidates);
      const count = result.candidates.length;
      const baseMessage = options.t(
        count === 1 ? "autoHotwordsGeneratedOne" : "autoHotwordsGenerated",
        { count: formatCount(count) },
      );
      const warning = result.warning?.trim();
      const message = warning ? `${baseMessage} ${warning}` : baseMessage;
      options.setStatusMessage(message);
      options.showActionNotice(message, warning || count === 0 ? "warning" : "success");
    } finally {
      generating = false;
    }
  }

  async function clearHistory() {
    if (clearingHistory || confirmingClearHistory) return;
    if (options.requestConfirm) {
      confirmingClearHistory = true;
      let confirmed = false;
      try {
        confirmed = await options.requestConfirm({
          title: options.t("autoHotwordsClearHistory"),
          body: options.t("autoHotwordsClearConfirm"),
          confirmLabel: options.t("confirmClearAction"),
          cancelLabel: options.t("closePromptCancel"),
          tone: "danger",
        });
      } finally {
        confirmingClearHistory = false;
      }
      if (!confirmed) return;
    }
    clearingHistory = true;
    error = "";
    try {
      const result = await options.safeInvoke<ConnectionTestResult>("clear_hotword_history", undefined, false);
      if (result) {
        options.showActionNotice(options.t("autoHotwordsHistoryCleared"), "success");
        candidates = [];
        await refreshStatus();
      } else {
        error = options.getStatusMessage();
      }
    } finally {
      clearingHistory = false;
    }
  }

  function applySelected() {
    if (selectedCount() === 0) {
      options.showActionNotice(options.t("autoHotwordsNoSelection"), "warning");
      return;
    }

    const config = options.getConfig();
    const { added, acceptedHotwords } = mergeSelectedAutoHotwords(
      config,
      candidates,
      options.effectiveHotwords(),
    );
    config.auto_hotwords.accepted_hotwords = acceptedHotwords;
    const message = options.t(
      added === 1 ? "autoHotwordsAppliedOne" : "autoHotwordsApplied",
      { count: formatCount(added) },
    );
    options.setStatusMessage(message);
    options.showActionNotice(message, added > 0 ? "success" : "warning");
  }

  function updateAccepted(value: string) {
    options.getConfig().auto_hotwords.accepted_hotwords = normalizeHotwords(value);
  }

  function tidyAccepted() {
    const config = options.getConfig();
    config.auto_hotwords.accepted_hotwords = dedupeHotwords(config.auto_hotwords.accepted_hotwords);
    options.showActionNotice(options.t("autoHotwordsAcceptedTidied"), "success");
  }

  async function clearAccepted() {
    if (acceptedCount() === 0 || confirmingClearAccepted) return;
    if (options.requestConfirm) {
      confirmingClearAccepted = true;
      let confirmed = false;
      try {
        confirmed = await options.requestConfirm({
          title: options.t("autoHotwordsAcceptedClear"),
          body: options.t("autoHotwordsAcceptedClearConfirm"),
          confirmLabel: options.t("confirmClearAction"),
          cancelLabel: options.t("closePromptCancel"),
          tone: "danger",
        });
      } finally {
        confirmingClearAccepted = false;
      }
      if (!confirmed) return;
    }
    options.getConfig().auto_hotwords.accepted_hotwords = [];
    options.showActionNotice(options.t("autoHotwordsAcceptedCleared"), "success");
  }

  return {
    get status() { return status; },
    get refreshingStatus() { return refreshingStatus; },
    get generating() { return generating; },
    get clearingHistory() { return clearingHistory; },
    get candidates() { return candidates; },
    set candidates(value: SelectableHotwordCandidate[]) { candidates = value; },
    get error() { return error; },
    acceptedCount,
    selectedCount,
    showDetails,
    statusText,
    refreshStatus,
    generate,
    clearHistory,
    applySelected,
    updateAccepted,
    tidyAccepted,
    clearAccepted,
  };
}
