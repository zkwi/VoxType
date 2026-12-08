import type { ConfirmRequest } from "$lib/app/confirmController.svelte";
import type { CopyKey } from "$lib/i18n";
import type { ConnectionTestResult, LocalDataStatus } from "$lib/types/app";

type SafeInvoke = <T>(
  command: string,
  args?: Record<string, unknown>,
  quiet?: boolean,
) => Promise<T | null>;

type NoticeKind = "success" | "info" | "warning" | "error";

type PrivacyControllerOptions = {
  t: (key: CopyKey, values?: Record<string, string>) => string;
  safeInvoke: SafeInvoke;
  getStatusMessage: () => string;
  showActionNotice: (message: string, kind: NoticeKind) => void;
  requestConfirm?: (request: ConfirmRequest) => Promise<boolean>;
  refreshStats: () => Promise<void>;
  refreshAutoHotwordStatus: () => Promise<void>;
};

export function createPrivacyController(options: PrivacyControllerOptions) {
  let status = $state<LocalDataStatus | null>(null);
  let refreshing = $state(false);
  let clearingRecentContext = $state(false);
  let clearingAutoHotwordHistory = $state(false);
  let clearingUsageStats = $state(false);
  let confirmingRecentContext = false;
  let confirmingAutoHotwordHistory = false;
  let confirmingUsageStats = false;

  function apply(nextStatus: LocalDataStatus) {
    status = nextStatus;
  }

  async function refreshStatus(showFeedback = false) {
    if (refreshing) return;
    refreshing = true;
    try {
      const result = await options.safeInvoke<LocalDataStatus>("get_local_data_status", undefined, true);
      if (result) {
        status = result;
        if (showFeedback) options.showActionNotice(options.t("statusRefreshed"), "success");
      } else if (showFeedback) {
        options.showActionNotice(options.t("statusRefreshFailed"), "error");
      }
    } finally {
      refreshing = false;
    }
  }

  async function clearRecentContext() {
    if (clearingRecentContext || confirmingRecentContext) return;
    if (options.requestConfirm) {
      confirmingRecentContext = true;
      let confirmed = false;
      try {
        confirmed = await options.requestConfirm({
          title: options.t("privacyClearRecentContextTitle"),
          body: options.t("privacyClearRecentContextConfirm"),
          confirmLabel: options.t("confirmClearAction"),
          cancelLabel: options.t("closePromptCancel"),
          tone: "danger",
        });
      } finally {
        confirmingRecentContext = false;
      }
      if (!confirmed) return;
    }
    clearingRecentContext = true;
    try {
      const result = await options.safeInvoke<ConnectionTestResult>("clear_recent_context", undefined, false);
      if (result) {
        options.showActionNotice(options.t("privacyRecentContextCleared"), "success");
        await refreshStatus();
      } else if (options.getStatusMessage()) {
        options.showActionNotice(options.getStatusMessage(), "error");
      }
    } finally {
      clearingRecentContext = false;
    }
  }

  async function clearAutoHotwordHistory() {
    if (clearingAutoHotwordHistory || confirmingAutoHotwordHistory) return;
    if (options.requestConfirm) {
      confirmingAutoHotwordHistory = true;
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
        confirmingAutoHotwordHistory = false;
      }
      if (!confirmed) return;
    }
    clearingAutoHotwordHistory = true;
    try {
      const result = await options.safeInvoke<ConnectionTestResult>("clear_hotword_history", undefined, false);
      if (result) {
        options.showActionNotice(options.t("autoHotwordsHistoryCleared"), "success");
        await Promise.all([options.refreshAutoHotwordStatus(), refreshStatus()]);
      } else if (options.getStatusMessage()) {
        options.showActionNotice(options.getStatusMessage(), "error");
      }
    } finally {
      clearingAutoHotwordHistory = false;
    }
  }

  async function clearUsageStats() {
    if (clearingUsageStats || confirmingUsageStats) return;
    if (options.requestConfirm) {
      confirmingUsageStats = true;
      let confirmed = false;
      try {
        confirmed = await options.requestConfirm({
          title: options.t("privacyClearUsageStatsTitle"),
          body: options.t("privacyClearUsageStatsConfirm"),
          confirmLabel: options.t("confirmClearAction"),
          cancelLabel: options.t("closePromptCancel"),
          tone: "danger",
        });
      } finally {
        confirmingUsageStats = false;
      }
      if (!confirmed) return;
    }
    clearingUsageStats = true;
    try {
      const result = await options.safeInvoke<ConnectionTestResult>("clear_usage_stats", undefined, false);
      if (result) {
        options.showActionNotice(options.t("privacyUsageStatsCleared"), "success");
        await Promise.all([options.refreshStats(), refreshStatus()]);
      } else if (options.getStatusMessage()) {
        options.showActionNotice(options.getStatusMessage(), "error");
      }
    } finally {
      clearingUsageStats = false;
    }
  }

  return {
    get status() { return status; },
    get refreshing() { return refreshing; },
    get clearingRecentContext() { return clearingRecentContext; },
    get clearingAutoHotwordHistory() { return clearingAutoHotwordHistory; },
    get clearingUsageStats() { return clearingUsageStats; },
    apply,
    refreshStatus,
    clearRecentContext,
    clearAutoHotwordHistory,
    clearUsageStats,
  };
}
