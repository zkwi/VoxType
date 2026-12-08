<script lang="ts">
  import ApiConfigSection from "$lib/components/pages/ApiConfigSection.svelte";
  import HotwordsSection from "$lib/components/pages/HotwordsSection.svelte";
  import HomeSection from "$lib/components/pages/HomeSection.svelte";
  import HistorySection, {
    type HistoryDayRow,
    type HistorySummaryCard,
  } from "$lib/components/pages/HistorySection.svelte";
  import OptionsSection from "$lib/components/pages/OptionsSection.svelte";
  import PrivacySection from "$lib/components/pages/PrivacySection.svelte";
  import type { SetupStatusItem, SetupStatusWarning } from "$lib/components/overview/SetupStatusCard.svelte";
  import type { CopyKey, Language, UserErrorDetail } from "$lib/i18n";
  import type { LlmTestSummary } from "$lib/utils/llmTestHistory";
  import type {
    AppConfig,
    AudioDeviceInfo,
    AudioQualityDiagnostic,
    HotkeyCaptureState,
    LastSessionOutcome,
    LlmTestStatusTone,
    LocalDataStatus,
    ScreenContextTestResult,
    Section,
    SelectableHotwordCandidate,
    SoftConfigNoticeKey,
    StatsSnapshot,
    UpdateStatus,
    UserErrorAction,
  } from "$lib/types/app";

  type Translate = (key: CopyKey, values?: Record<string, string>) => string;

  type Props = {
    selectedSection: Section;
    requestedPanel: { id: string } | null;
    language: Language;
    onSetLanguage: (value: string) => void;
    config: AppConfig;
    stats: StatsSnapshot;
    autoHotwordCandidates: SelectableHotwordCandidate[];
    t: Translate;
    uiCompact: boolean;
    recording: boolean;
    saving: boolean;
    inputStatus: "idle" | "listening" | "error";
    inputStatusLabel: string;
    inputStatusDesc: string;
    requiresAsrAuth: boolean;
    setupRequiredMessage: () => string;
    activeErrorCode: string | null;
    activeErrorDetail: UserErrorDetail | null;
    activeErrorActions: UserErrorAction[];
    lastSessionOutcome: LastSessionOutcome;
    recoveryText: string | null;
    lastAudioQualityDiagnostic: AudioQualityDiagnostic | null;
    sessionBusy: boolean;
    snapshotHotkey: string;
    startTriggerText: string;
    chineseTypingCharsPerMinute: number;
    configExists: boolean;
    setupChecking: boolean;
    setupStatusReady: boolean;
    setupStatusItems: SetupStatusItem[];
    setupWarnings: SetupStatusWarning[];
    setupWarningCount: number;
    testingAsr: boolean;
    testingLlm: boolean;
    testingScreenContext: boolean;
    screenContextTestResult: ScreenContextTestResult | null;
    hotkeyCaptureState: HotkeyCaptureState;
    hotkeyValidationMessage: string;
    overlayColorPresets: Array<{ label: CopyKey; background: string; text: string }>;
    overlayOpacityPresets: readonly number[];
    audioDevices: AudioDeviceInfo[];
    refreshingAudioDevices: boolean;
    updateStatus: UpdateStatus | null;
    checkingUpdate: boolean;
    installingUpdate: boolean;
    openingLog: boolean;
    copyingDiagnosticReport: boolean;
    generatingAutoHotwords: boolean;
    clearingAutoHotwordHistory: boolean;
    refreshingAutoHotwordStatus: boolean;
    autoHotwordError: string;
    showAutoHotwordDetails: boolean;
    hasLlmApiConfig: boolean;
    hotwordCount: number;
    effectiveHotwordCount: number;
    acceptedAutoHotwordCount: number;
    selectedAutoHotwordCount: number;
    autoHotwordStatusText: string;
    llmApiStatusText: string;
    llmTestStatusText: string;
    llmTestStatusTone: LlmTestStatusTone;
    llmTestSummary: LlmTestSummary;
    fieldError: (field: string) => string;
    candidateConfidenceLabel: (confidence: number) => string;
    formatHotkey: (value: string) => string;
    formatNumber: (value: number) => string;
    formatHours: (seconds: number) => string;
    formatSavedHours: (hours: number) => string;
    weeklySavedHours: () => number;
    usageTipText: () => string;
    weeklyActivityText: () => string;
    setupActionText: (action: string) => string;
    overlayBackgroundRgb: () => string;
    overlayOpacity: () => number;
    overlayTextColor: () => string;
    overlayPresetActive: (background: string, text: string) => boolean;
    overlayOpacityPresetActive: (value: number) => boolean;
    overlayOpacityLabel: (value: number) => string;
    updatePanelTitle: () => string;
    updatePanelDescription: () => string;
    updateMetaText: () => string;
    historySummaryCards: () => HistorySummaryCard[];
    recentSevenDayDisplayRows: () => HistoryDayRow[];
    historyHasData: boolean;
    privacyStatus: LocalDataStatus | null;
    privacyRefreshing: boolean;
    privacyClearingRecentContext: boolean;
    privacyClearingAutoHotwordHistory: boolean;
    privacyClearingUsageStats: boolean;
    onOpenSettings: () => void;
    onOpenSetupGuide: () => void;
    onOpenRecordingTroubleshooting: () => void;
    onUserErrorAction: (action: UserErrorAction) => void;
    onCopyLastOutcomeText: (text: string) => Promise<boolean>;
    onClearLastOutcome: () => void;
    onCopyRecoveryText: () => Promise<boolean>;
    onClearRecoveryText: () => void | Promise<void>;
    onToggleRecording: () => void;
    onSelectSection: (section: Section) => void;
    onUpdateHotwords: (value: string) => void;
    onTidyHotwords: () => void;
    onClearHotwords: () => void | Promise<void>;
    onUpdatePromptContext: (value: string) => void;
    onOptionEnabledNotice: (key: SoftConfigNoticeKey, enabled: boolean) => void;
    onRestoreDefaultPrompt: () => void;
    onPreviewFinalPrompt: () => void;
    onOpenLlmApiSettings: () => void;
    onGenerateAutoHotwords: () => void;
    onClearAutoHotwordHistory: () => void | Promise<void>;
    onRefreshAutoHotwordStatus: (showFeedback?: boolean) => void | Promise<void>;
    onUpdateAcceptedAutoHotwords: (value: string) => void;
    onTidyAcceptedAutoHotwords: () => void;
    onClearAcceptedAutoHotwords: () => void | Promise<void>;
    onApplySelectedAutoHotwords: () => void;
    onScrollToSettingsPanel: (id: string) => void;
    onRefreshSetupStatus: () => void;
    onSetupAction: (action: string) => void;
    onOpenDoubaoAsrDocs: () => void;
    onOpenAliyunAsrDocs: () => void;
    onTestAsrConfig: () => void;
    onAsrAuthChange: () => void;
    onTestLlmConfig: () => void;
    onLlmThinkingStrategyChange?: (strategy: string) => void;
    onTestScreenContext: () => void;
    onClearScreenContextPreview: () => void;
    onHotkeyKeydown: (event: KeyboardEvent) => void;
    onBeginHotkeyCapture: () => void;
    onCancelHotkeyCapture: () => void;
    onRefreshAudioDevices: () => void;
    onApplyOverlayPreset: (background: string, text: string) => void;
    onApplyOverlayOpacity: (value: number) => void;
    onSetInputDevice: (value: string | number | null) => void;
    onCheckUpdate: (manual?: boolean) => void;
    onDownloadLatestUpdate: () => void;
    onOpenLog: () => void;
    onCopyDiagnosticReport: () => void;
    onRefreshPrivacyStatus: (showFeedback?: boolean) => void | Promise<void>;
    onOpenRecentContextSettings: () => void;
    onOpenAutoHotwordSettings: () => void;
    onOpenScreenContextSettings: () => void;
    onOpenOutputSettings: () => void;
    onClearPrivacyRecentContext: () => void;
    onClearPrivacyAutoHotwordHistory: () => void;
    onClearPrivacyUsageStats: () => void;
  };

  let {
    selectedSection,
    requestedPanel,
    language,
    onSetLanguage,
    config = $bindable<AppConfig>(),
    stats,
    autoHotwordCandidates = $bindable<SelectableHotwordCandidate[]>(),
    t,
    uiCompact,
    recording,
    saving,
    inputStatus,
    inputStatusLabel,
    inputStatusDesc,
    requiresAsrAuth,
    setupRequiredMessage,
    activeErrorCode,
    activeErrorDetail,
    activeErrorActions,
    lastSessionOutcome,
    recoveryText,
    lastAudioQualityDiagnostic,
    sessionBusy,
    snapshotHotkey,
    startTriggerText,
    chineseTypingCharsPerMinute,
    configExists,
    setupChecking,
    setupStatusReady,
    setupStatusItems,
    setupWarnings,
    setupWarningCount,
    testingAsr,
    testingLlm,
    testingScreenContext,
    screenContextTestResult,
    hotkeyCaptureState,
    hotkeyValidationMessage,
    overlayColorPresets,
    overlayOpacityPresets,
    audioDevices,
    refreshingAudioDevices,
    updateStatus,
    checkingUpdate,
    installingUpdate,
    openingLog,
    copyingDiagnosticReport,
    generatingAutoHotwords,
    clearingAutoHotwordHistory,
    refreshingAutoHotwordStatus,
    autoHotwordError,
    showAutoHotwordDetails,
    hasLlmApiConfig,
    hotwordCount,
    effectiveHotwordCount,
    acceptedAutoHotwordCount,
    selectedAutoHotwordCount,
    autoHotwordStatusText,
    llmApiStatusText,
    llmTestStatusText,
    llmTestStatusTone,
    llmTestSummary,
    fieldError,
    candidateConfidenceLabel,
    formatHotkey,
    formatNumber,
    formatHours,
    formatSavedHours,
    weeklySavedHours,
    usageTipText,
    weeklyActivityText,
    setupActionText,
    overlayBackgroundRgb,
    overlayOpacity,
    overlayTextColor,
    overlayPresetActive,
    overlayOpacityPresetActive,
    overlayOpacityLabel,
    updatePanelTitle,
    updatePanelDescription,
    updateMetaText,
    historySummaryCards,
    recentSevenDayDisplayRows,
    historyHasData,
    privacyStatus,
    privacyRefreshing,
    privacyClearingRecentContext,
    privacyClearingAutoHotwordHistory,
    privacyClearingUsageStats,
    onOpenSettings,
    onOpenSetupGuide,
    onOpenRecordingTroubleshooting,
    onUserErrorAction,
    onCopyLastOutcomeText,
    onClearLastOutcome,
    onCopyRecoveryText,
    onClearRecoveryText,
    onToggleRecording,
    onSelectSection,
    onUpdateHotwords,
    onTidyHotwords,
    onClearHotwords,
    onUpdatePromptContext,
    onOptionEnabledNotice,
    onRestoreDefaultPrompt,
    onPreviewFinalPrompt,
    onOpenLlmApiSettings,
    onGenerateAutoHotwords,
    onClearAutoHotwordHistory,
    onRefreshAutoHotwordStatus,
    onUpdateAcceptedAutoHotwords,
    onTidyAcceptedAutoHotwords,
    onClearAcceptedAutoHotwords,
    onApplySelectedAutoHotwords,
    onScrollToSettingsPanel,
    onRefreshSetupStatus,
    onSetupAction,
    onOpenDoubaoAsrDocs,
    onOpenAliyunAsrDocs,
    onTestAsrConfig,
    onAsrAuthChange,
    onTestLlmConfig,
    onLlmThinkingStrategyChange,
    onTestScreenContext,
    onClearScreenContextPreview,
    onHotkeyKeydown,
    onBeginHotkeyCapture,
    onCancelHotkeyCapture,
    onRefreshAudioDevices,
    onApplyOverlayPreset,
    onApplyOverlayOpacity,
    onSetInputDevice,
    onCheckUpdate,
    onDownloadLatestUpdate,
    onOpenLog,
    onCopyDiagnosticReport,
    onRefreshPrivacyStatus,
    onOpenRecentContextSettings,
    onOpenAutoHotwordSettings,
    onOpenScreenContextSettings,
    onOpenOutputSettings,
    onClearPrivacyRecentContext,
    onClearPrivacyAutoHotwordHistory,
    onClearPrivacyUsageStats,
  }: Props = $props();
</script>

{#if selectedSection === "Home"}
  <HomeSection
    {config}
    {stats}
    {t}
    {uiCompact}
    {recording}
    {saving}
    {inputStatus}
    {inputStatusLabel}
    {inputStatusDesc}
    {requiresAsrAuth}
    setupRequiredMessage={setupRequiredMessage()}
    {activeErrorCode}
    {activeErrorDetail}
    {activeErrorActions}
    {lastSessionOutcome}
    {recoveryText}
    {lastAudioQualityDiagnostic}
    {onCopyLastOutcomeText}
    {onClearLastOutcome}
    {onCopyRecoveryText}
    {onClearRecoveryText}
    {sessionBusy}
    {snapshotHotkey}
    {effectiveHotwordCount}
    {hasLlmApiConfig}
    {chineseTypingCharsPerMinute}
    {formatHotkey}
    {formatNumber}
    {formatHours}
    {formatSavedHours}
    {weeklySavedHours}
    {usageTipText}
    {weeklyActivityText}
    onOpenSettings={onOpenSettings}
    onOpenSetupGuide={onOpenSetupGuide}
    onOpenRecordingTroubleshooting={onOpenRecordingTroubleshooting}
    onUserErrorAction={onUserErrorAction}
    onToggleRecording={onToggleRecording}
    onSelectSection={onSelectSection}
    {onScrollToSettingsPanel}
  />
{:else if selectedSection === "Hotwords"}
  <HotwordsSection
    bind:config
    bind:autoHotwordCandidates
    {t}
    {requestedPanel}
    {testingScreenContext}
    {screenContextTestResult}
    {onTestScreenContext}
    {onClearScreenContextPreview}
    {onScrollToSettingsPanel}
    {generatingAutoHotwords}
    {clearingAutoHotwordHistory}
    {refreshingAutoHotwordStatus}
    {autoHotwordError}
    {showAutoHotwordDetails}
    {hasLlmApiConfig}
    {hotwordCount}
    {acceptedAutoHotwordCount}
    {selectedAutoHotwordCount}
    {autoHotwordStatusText}
    {formatNumber}
    {fieldError}
    {candidateConfidenceLabel}
    onUpdateHotwords={onUpdateHotwords}
    onTidyHotwords={onTidyHotwords}
    onClearHotwords={onClearHotwords}
    onUpdatePromptContext={onUpdatePromptContext}
    onOptionEnabledNotice={onOptionEnabledNotice}
    onRestoreDefaultPrompt={onRestoreDefaultPrompt}
    onPreviewFinalPrompt={onPreviewFinalPrompt}
    onOpenLlmApiSettings={onOpenLlmApiSettings}
    onGenerateAutoHotwords={onGenerateAutoHotwords}
    onClearAutoHotwordHistory={onClearAutoHotwordHistory}
    onRefreshAutoHotwordStatus={onRefreshAutoHotwordStatus}
    onUpdateAcceptedAutoHotwords={onUpdateAcceptedAutoHotwords}
    onTidyAcceptedAutoHotwords={onTidyAcceptedAutoHotwords}
    onClearAcceptedAutoHotwords={onClearAcceptedAutoHotwords}
    onApplySelectedAutoHotwords={onApplySelectedAutoHotwords}
  />
{:else if selectedSection === "ApiConfig"}
  <ApiConfigSection
    bind:config
    {t}
    {requestedPanel}
    {configExists}
    {setupChecking}
    {setupStatusReady}
    {setupStatusItems}
    {setupWarnings}
    {setupWarningCount}
    {startTriggerText}
    {requiresAsrAuth}
    {testingAsr}
    {testingLlm}
    {hasLlmApiConfig}
    {llmApiStatusText}
    {llmTestStatusText}
    {llmTestStatusTone}
    {llmTestSummary}
    {fieldError}
    {setupRequiredMessage}
    {setupActionText}
    {formatNumber}
    onScrollToSettingsPanel={onScrollToSettingsPanel}
    onOpenSetupGuide={onOpenSetupGuide}
    onOpenDoubaoAsrDocs={onOpenDoubaoAsrDocs}
    onOpenAliyunAsrDocs={onOpenAliyunAsrDocs}
    onRefreshSetupStatus={onRefreshSetupStatus}
    onSetupAction={onSetupAction}
    onTestAsrConfig={onTestAsrConfig}
    {onAsrAuthChange}
    onTestLlmConfig={onTestLlmConfig}
    {onLlmThinkingStrategyChange}
  />
{:else if selectedSection === "Options"}
  <OptionsSection
    bind:config
    {t}
    {language}
    {onSetLanguage}
    {requestedPanel}
    {hotkeyCaptureState}
    {hotkeyValidationMessage}
    {overlayColorPresets}
    {overlayOpacityPresets}
    {audioDevices}
    {refreshingAudioDevices}
    {updateStatus}
    {checkingUpdate}
    {installingUpdate}
    {openingLog}
    {copyingDiagnosticReport}
    {fieldError}
    {formatHotkey}
    {overlayBackgroundRgb}
    {overlayOpacity}
    {overlayTextColor}
    {overlayPresetActive}
    {overlayOpacityPresetActive}
    {overlayOpacityLabel}
    {updatePanelTitle}
    {updatePanelDescription}
    {updateMetaText}
    onHotkeyKeydown={onHotkeyKeydown}
    onBeginHotkeyCapture={onBeginHotkeyCapture}
    {onCancelHotkeyCapture}
    {onRefreshAudioDevices}
    onOptionEnabledNotice={onOptionEnabledNotice}
    onApplyOverlayPreset={onApplyOverlayPreset}
    onApplyOverlayOpacity={onApplyOverlayOpacity}
    onSetInputDevice={onSetInputDevice}
    onCheckUpdate={onCheckUpdate}
    onDownloadLatestUpdate={onDownloadLatestUpdate}
    onOpenLog={onOpenLog}
    onCopyDiagnosticReport={onCopyDiagnosticReport}
    onScrollToSettingsPanel={onScrollToSettingsPanel}
  />
{:else if selectedSection === "Privacy"}
  <PrivacySection
    bind:config
    {t}
    {formatNumber}
    status={privacyStatus}
    refreshingStatus={privacyRefreshing}
    clearingRecentContext={privacyClearingRecentContext}
    clearingAutoHotwordHistory={privacyClearingAutoHotwordHistory}
    clearingUsageStats={privacyClearingUsageStats}
    {hasLlmApiConfig}
    onRefreshStatus={onRefreshPrivacyStatus}
    onOpenLlmApiSettings={onOpenLlmApiSettings}
    onOpenRecentContextSettings={onOpenRecentContextSettings}
    onOpenAutoHotwordSettings={onOpenAutoHotwordSettings}
    onOpenScreenContextSettings={onOpenScreenContextSettings}
    onOpenOutputSettings={onOpenOutputSettings}
    onClearRecentContext={onClearPrivacyRecentContext}
    onClearAutoHotwordHistory={onClearPrivacyAutoHotwordHistory}
    onClearUsageStats={onClearPrivacyUsageStats}
  />
{:else if selectedSection === "History"}
  <HistorySection
    summaryCards={historySummaryCards()}
    dayRows={recentSevenDayDisplayRows()}
    hasData={historyHasData}
    emptyTitle={t("historyEmptyTitle")}
    emptyDescription={t("historyEmptyDescription", { hotkey: startTriggerText })}
    byDayTitle={t("byDay")}
    byDayDescription={t("lastSevenDays")}
    dateColumnLabel={t("dateColumn")}
    inputCharsLabel={t("dailyInputChars")}
    voiceDurationLabel={t("voiceDuration")}
    averageSpeedLabel={t("averageInputSpeed")}
    savedTimeLabel={t("dailySavedTime")}
  />
{/if}
