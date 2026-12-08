<script lang="ts">
  import { untrack } from "svelte";
  import { syncMultilineDraft } from "$lib/app/autoHotwordsController.svelte";
  import ActionPanel from "$lib/components/common/ActionPanel.svelte";
  import SettingsJumpNav from "$lib/components/common/SettingsJumpNav.svelte";
  import AdvancedSettings from "$lib/components/common/AdvancedSettings.svelte";
  import SettingTags from "$lib/components/common/SettingTags.svelte";
  import type { AppConfig, ScreenContextTestResult, SelectableHotwordCandidate } from "$lib/types/app";
  import type { CopyKey } from "$lib/i18n";
  import {
    screenContextOcrWarningText,
    screenContextScreenshotWarningText,
  } from "$lib/utils/screenContextWarnings";
  import { AlertCircle, Check, FileText, Info, ScanText, Sparkles, Trash2 } from "lucide-svelte";

  type Translate = (key: CopyKey, values?: Record<string, string>) => string;

  const contextJumpTargets = [
    { id: "settings-hotwords", label: "hotwordsCommonTitle" },
    { id: "settings-auto-hotwords", label: "autoHotwordsTitle" },
    { id: "settings-screen-context", label: "screenContextTitle" },
    { id: "settings-prompt-context", label: "sceneContext" },
    { id: "settings-llm-prompt", label: "polishingPromptTitle" },
  ] as const;

  type Props = {
    config: AppConfig;
    autoHotwordCandidates: SelectableHotwordCandidate[];
    t: Translate;
    requestedPanel: { id: string } | null;
    testingScreenContext: boolean;
    screenContextTestResult: ScreenContextTestResult | null;
    onTestScreenContext: () => void;
    onClearScreenContextPreview: () => void;
    onScrollToSettingsPanel: (id: string) => void;
    generatingAutoHotwords: boolean;
    clearingAutoHotwordHistory: boolean;
    refreshingAutoHotwordStatus: boolean;
    autoHotwordError: string;
    showAutoHotwordDetails: boolean;
    hasLlmApiConfig: boolean;
    hotwordCount: number;
    acceptedAutoHotwordCount: number;
    selectedAutoHotwordCount: number;
    autoHotwordStatusText: string;
    formatNumber: (value: number) => string;
    fieldError: (field: string) => string;
    candidateConfidenceLabel: (confidence: number) => string;
    onUpdateHotwords: (value: string) => void;
    onTidyHotwords: () => void;
    onClearHotwords: () => void | Promise<void>;
    onUpdatePromptContext: (value: string) => void;
    onOptionEnabledNotice: (key: "enable_recent_context", enabled: boolean) => void;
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
  };

  let {
    config = $bindable<AppConfig>(),
    autoHotwordCandidates = $bindable<SelectableHotwordCandidate[]>(),
    t,
    requestedPanel,
    testingScreenContext,
    screenContextTestResult,
    onTestScreenContext,
    onClearScreenContextPreview,
    onScrollToSettingsPanel,
    generatingAutoHotwords,
    clearingAutoHotwordHistory,
    refreshingAutoHotwordStatus,
    autoHotwordError,
    showAutoHotwordDetails,
    hasLlmApiConfig,
    hotwordCount,
    acceptedAutoHotwordCount,
    selectedAutoHotwordCount,
    autoHotwordStatusText,
    formatNumber,
    fieldError,
    candidateConfidenceLabel,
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
  }: Props = $props();

  let showPromptAdvanced = $state(false);
  let showScreenContextAdvanced = $state(false);
  let hotwordsDraft = $state("");
  let acceptedAutoHotwordsDraft = $state("");
  let promptContextDraft = $state("");

  $effect.pre(() => {
    const externalItems = config.context.hotwords;
    const currentDraft = untrack(() => hotwordsDraft);
    const nextDraft = syncMultilineDraft(currentDraft, externalItems);
    if (nextDraft !== currentDraft) hotwordsDraft = nextDraft;
  });

  $effect.pre(() => {
    const externalItems = config.auto_hotwords.accepted_hotwords;
    const currentDraft = untrack(() => acceptedAutoHotwordsDraft);
    const nextDraft = syncMultilineDraft(currentDraft, externalItems);
    if (nextDraft !== currentDraft) acceptedAutoHotwordsDraft = nextDraft;
  });

  $effect.pre(() => {
    const externalItems = config.context.prompt_context.map((item) => item.text);
    const currentDraft = untrack(() => promptContextDraft);
    const nextDraft = syncMultilineDraft(currentDraft, externalItems);
    if (nextDraft !== currentDraft) promptContextDraft = nextDraft;
  });

  function handleHotwordsInput(value: string) {
    hotwordsDraft = value;
    onUpdateHotwords(value);
  }

  function handleTidyHotwords() {
    onTidyHotwords();
    hotwordsDraft = config.context.hotwords.join("\n");
  }

  async function handleClearHotwords() {
    const previous = config.context.hotwords;
    await onClearHotwords();
    if (config.context.hotwords !== previous) {
      hotwordsDraft = config.context.hotwords.join("\n");
    }
  }

  function handleAcceptedAutoHotwordsInput(value: string) {
    acceptedAutoHotwordsDraft = value;
    onUpdateAcceptedAutoHotwords(value);
  }

  function handleTidyAcceptedAutoHotwords() {
    onTidyAcceptedAutoHotwords();
    acceptedAutoHotwordsDraft = config.auto_hotwords.accepted_hotwords.join("\n");
  }

  async function handleClearAcceptedAutoHotwords() {
    const previous = config.auto_hotwords.accepted_hotwords;
    await onClearAcceptedAutoHotwords();
    if (config.auto_hotwords.accepted_hotwords !== previous) {
      acceptedAutoHotwordsDraft = config.auto_hotwords.accepted_hotwords.join("\n");
    }
  }

  function handleApplySelectedAutoHotwords() {
    const previous = config.auto_hotwords.accepted_hotwords;
    onApplySelectedAutoHotwords();
    if (config.auto_hotwords.accepted_hotwords !== previous) {
      acceptedAutoHotwordsDraft = config.auto_hotwords.accepted_hotwords.join("\n");
    }
  }

  function handlePromptContextInput(value: string) {
    promptContextDraft = value;
    onUpdatePromptContext(value);
  }

  $effect(() => {
    if (requestedPanel?.id === "settings-llm-prompt") showPromptAdvanced = true;
  });
  let promptAdvancedHasError = $derived(Boolean(
    fieldError("llm_post_edit.system_prompt") ||
      fieldError("llm_post_edit.user_prompt_template"),
  ));
  let promptBudgetHasError = $derived(Boolean(
    fieldError("llm_post_edit.screen_context_max_chars") ||
      fieldError("llm_post_edit.screen_context_max_lines") ||
      fieldError("llm_post_edit.recent_context_max_chars") ||
      fieldError("llm_post_edit.reference_hotwords_limit"),
  ));
  let promptAdvancedExpanded = $derived(showPromptAdvanced || promptAdvancedHasError || promptBudgetHasError);
  let screenContextOcrWarning = $derived(
    screenContextTestResult ? screenContextOcrWarningText(screenContextTestResult, t) : null,
  );
  let screenContextScreenshotWarning = $derived(
    screenContextTestResult ? screenContextScreenshotWarningText(screenContextTestResult, t) : null,
  );
</script>

<section class="settings-stack">
  <div class="settings-group-heading">
    <h3>{t("overviewVocabulary")}</h3>
    <p>{t("hotwordsPageDescription")}</p>
  </div>
  <SettingsJumpNav targets={contextJumpTargets} {t} onJump={onScrollToSettingsPanel} />
  <section class="settings-group">
    <div class="settings-group-heading"><h3>{t("vocabularyGroupTitle")}</h3></div>
    <div id="settings-hotwords" class="form-panel">
      <div class="section-heading with-actions">
        <div class="section-heading-copy">
          <h3>{t("hotwordsCommonTitle")}</h3>
          <p>{t("hotwordsCommonDescription")}</p>
          <SettingTags tags={[t("tagSentToService")]} />
        </div>
        <div class="settings-inline-actions">
          <button class="test-button" type="button" disabled={hotwordCount === 0} onclick={handleTidyHotwords}><Sparkles size={16} />{t("tidyHotwords")}</button>
          <button class="test-button" type="button" disabled={hotwordCount === 0} onclick={handleClearHotwords}><Trash2 size={16} />{t("clearHotwords")}</button>
        </div>
      </div>
      <p class="field-hint">{t(hotwordCount === 1 ? "customHotwordCountOne" : "customHotwordCount", { count: formatNumber(hotwordCount) })}</p>
      <label><span>{t("customHotwords")}</span><textarea value={hotwordsDraft} oninput={(event) => handleHotwordsInput(event.currentTarget.value)}></textarea></label>
      <p class="field-hint">{t("hotwordsPrivacyHint")}</p>
    </div>
    <div id="settings-auto-hotwords" class="form-panel auto-hotwords-panel">
      <div class="section-heading with-actions">
        <div class="section-heading-copy">
          <h3>{t("autoHotwordsTitle")}</h3>
          <p>{t("autoHotwordsDescription")}</p>
          <SettingTags tags={[t("tagOptional"), t("tagLocalOnly"), t("tagSentToService")]} />
        </div>
        <div class="settings-inline-actions">
          {#if showAutoHotwordDetails}
            <button class="test-button" type="button" onclick={onGenerateAutoHotwords} disabled={generatingAutoHotwords || !hasLlmApiConfig || !config.auto_hotwords.enabled}>
              <Sparkles size={16} />{generatingAutoHotwords ? t("autoHotwordsGenerating") : t("autoHotwordsGenerate")}
            </button>
            <button class="test-button" type="button" onclick={onClearAutoHotwordHistory} disabled={clearingAutoHotwordHistory}>
              <Trash2 size={16} />{clearingAutoHotwordHistory ? t("autoHotwordsClearing") : t("autoHotwordsClearHistory")}
            </button>
          {/if}
        </div>
      </div>
      <div class="toggle-grid">
        <label class="check"><input type="checkbox" bind:checked={config.auto_hotwords.enabled} />{t("autoHotwordsEnabled")}</label>
      </div>
      <p class="field-hint">{t("autoHotwordsPrivacyHint")}</p>
      {#if showAutoHotwordDetails && !hasLlmApiConfig}
        <div class="inline-warning">
          <AlertCircle size={16} />
          <span>{t("autoHotwordsNeedsLlmApi")}</span>
          <button class="link-button" type="button" onclick={onOpenLlmApiSettings}>{t("goApiConfig")}</button>
        </div>
      {/if}
      {#if showAutoHotwordDetails}
        <div class="auto-hotword-list-editor">
          <div class="auto-hotword-list-head">
            <div>
              <strong>{t("autoHotwordsAcceptedTitle", { count: formatNumber(acceptedAutoHotwordCount) })}</strong>
              <span>{t("autoHotwordsAcceptedDescription")}</span>
            </div>
            <div class="settings-inline-actions">
              <button class="test-button" type="button" disabled={acceptedAutoHotwordCount === 0} onclick={handleTidyAcceptedAutoHotwords}><Sparkles size={16} />{t("tidyHotwords")}</button>
              <button class="test-button" type="button" disabled={acceptedAutoHotwordCount === 0} onclick={handleClearAcceptedAutoHotwords}><Trash2 size={16} />{t("autoHotwordsAcceptedClear")}</button>
            </div>
          </div>
          <label>
            <span>{t("autoHotwordsAcceptedList")}</span>
            <textarea value={acceptedAutoHotwordsDraft} oninput={(event) => handleAcceptedAutoHotwordsInput(event.currentTarget.value)}></textarea>
          </label>
          <p class="field-hint">{t("autoHotwordsAcceptedHint")}</p>
        </div>
        <div class="auto-hotword-status">
          <Info size={16} />
          <span>{autoHotwordStatusText}</span>
          <button
            class="link-button"
            type="button"
            disabled={refreshingAutoHotwordStatus}
            onclick={() => onRefreshAutoHotwordStatus(true)}
          >
            {refreshingAutoHotwordStatus ? t("refreshingStatus") : t("refreshStatus")}
          </button>
        </div>
        {#if autoHotwordError}
          <p class="field-error">{autoHotwordError}</p>
        {/if}
        {#if autoHotwordCandidates.length > 0}
          <div class="auto-hotword-candidates">
            <div class="candidate-list-head">
              <strong>{t("autoHotwordsCandidatesTitle", { count: formatNumber(autoHotwordCandidates.length) })}</strong>
              <button class="test-button" type="button" onclick={handleApplySelectedAutoHotwords}>
                <Check size={16} />{t("autoHotwordsApplySelected", { count: formatNumber(selectedAutoHotwordCount) })}
              </button>
            </div>
            {#each autoHotwordCandidates as candidate}
              <label class="candidate-row">
                <input type="checkbox" bind:checked={candidate.selected} />
                <span class="candidate-copy">
                  <strong>{candidate.word}</strong>
                  <small>{candidate.category || t("autoHotwordsUnknownCategory")} · {candidateConfidenceLabel(candidate.confidence)} · {t(candidate.source_count === 1 ? "autoHotwordsSourceCountOne" : "autoHotwordsSourceCount", { count: formatNumber(candidate.source_count) })}</small>
                  <span>{candidate.reason}</span>
                </span>
              </label>
            {/each}
          </div>
        {/if}
      {/if}
    </div>
  </section>
  <section class="settings-group">
    <div class="settings-group-heading"><h3>{t("contextGroupTitle")}</h3></div>
    <div id="settings-screen-context" class="form-panel">
      <div class="section-heading">
        <div class="section-heading-copy">
          <h3>{t("screenContextTitle")}</h3>
          <p>{t("screenContextDescription")}</p>
          <SettingTags tags={[t("tagOptional"), t("tagPrivacySensitive"), t("tagSentToService")]} />
        </div>
      </div>
      <div class="toggle-grid">
        <label class="check">
          <input type="checkbox" bind:checked={config.screen_context.enabled} />
          <span class="check-copy">
            <span>{t("enableScreenContext")}</span>
            <small>
              {t(
                config.screen_context.llm_mode === "ocr"
                  ? "screenContextSentToServiceOcr"
                  : "screenContextSentToServiceScreenshot",
              )}
            </small>
          </span>
        </label>
      </div>
      <div class="form-grid">
        <label class:field-invalid={Boolean(fieldError("screen_context.capture_scope"))}>
          <span>{t("screenContextScope")}</span>
          <select data-config-field="screen_context.capture_scope" aria-invalid={Boolean(fieldError("screen_context.capture_scope"))}
            bind:value={config.screen_context.capture_scope}
            disabled={!config.screen_context.enabled && !fieldError("screen_context.capture_scope")}>
            <option value="screen">{t("screenContextScopeScreen")}</option>
            <option value="window">{t("screenContextScopeWindow")}</option>
          </select>
          {#if fieldError("screen_context.capture_scope")}<small class="field-error">{fieldError("screen_context.capture_scope")}</small>{/if}
        </label>
        <label class:field-invalid={Boolean(fieldError("screen_context.llm_mode"))}>
          <span>{t("screenContextLlmMode")}</span>
          <select data-config-field="screen_context.llm_mode" aria-invalid={Boolean(fieldError("screen_context.llm_mode"))}
            bind:value={config.screen_context.llm_mode}
            disabled={!config.screen_context.enabled && !fieldError("screen_context.llm_mode")}>
            <option value="screenshot">{t("screenContextLlmModeScreenshot")}</option>
            <option value="ocr">{t("screenContextLlmModeOcr")}</option>
          </select>
          {#if fieldError("screen_context.llm_mode")}<small class="field-error">{fieldError("screen_context.llm_mode")}</small>{/if}
        </label>
      </div>
      {#if config.screen_context.enabled && config.screen_context.llm_mode !== "ocr" && (!config.llm_post_edit.enabled || !hasLlmApiConfig)}
        <div class="inline-info-banner">
          <Info size={16} />
          <span>{t("screenContextScreenshotNeedsLlmHint")}</span>
          <button type="button" class="link-button" onclick={onOpenLlmApiSettings}>
            {t("goApiConfig")}
          </button>
        </div>
      {/if}
      <p class="field-hint">{t("screenContextPrivacyHint")}</p>
      <AdvancedSettings
        title={t("screenContextAdvanced")}
        description={t("screenContextMaxCharsHint")}
        expanded={showScreenContextAdvanced || Boolean(fieldError("screen_context.max_chars"))}
        onToggle={() => (showScreenContextAdvanced = !showScreenContextAdvanced)}
      >
        <label class:field-invalid={Boolean(fieldError("screen_context.max_chars"))}>
          <span>{t("screenContextMaxChars")}</span>
          <input
            type="number"
            min="100"
            max="4000"
            step="1"
            data-config-field="screen_context.max_chars"
            aria-invalid={Boolean(fieldError("screen_context.max_chars"))}
            aria-describedby={fieldError("screen_context.max_chars") ? "setting-screen-context-max-chars-error" : undefined}
            bind:value={config.screen_context.max_chars}
          />
          {#if fieldError("screen_context.max_chars")}<small id="setting-screen-context-max-chars-error" class="field-error">{fieldError("screen_context.max_chars")}</small>{/if}
        </label>
      </AdvancedSettings>
      <ActionPanel
        title={t("screenContextTestTitle")}
        description={t("screenContextTestDescription")}
        meta={screenContextTestResult
          ? screenContextTestResult.llm_mode !== "ocr" &&
            screenContextTestResult.screenshot_data_url &&
            typeof screenContextTestResult.screenshot_width === "number" &&
            typeof screenContextTestResult.screenshot_height === "number" &&
            typeof screenContextTestResult.screenshot_bytes === "number"
            ? t("screenContextTestMetaWithScreenshot", {
                size: `${screenContextTestResult.screenshot_width}×${screenContextTestResult.screenshot_height}`,
                kb: formatNumber(Math.max(1, Math.round(screenContextTestResult.screenshot_bytes / 1024))),
                chars: formatNumber(screenContextTestResult.text_chars),
                ms: formatNumber(screenContextTestResult.elapsed_ms),
                lang: screenContextTestResult.selected_language ?? "-",
              })
            : t("screenContextTestMeta", {
                chars: formatNumber(screenContextTestResult.text_chars),
                ms: formatNumber(screenContextTestResult.elapsed_ms),
                lang: screenContextTestResult.selected_language ?? "-",
              })
          : ""}
      >
        {#snippet actions()}
          <button type="button" onclick={onTestScreenContext} disabled={testingScreenContext}>
            <ScanText size={16} />{testingScreenContext ? t("testingScreenContext") : t("testScreenContext")}
          </button>
        {/snippet}
      </ActionPanel>
      {#if screenContextTestResult}
        <div
          class="ocr-preview"
          class:empty={!screenContextTestResult.text.trim() && !screenContextTestResult.screenshot_data_url}
        >
          <div class="ocr-preview-head">
            <strong>
              {screenContextTestResult.screenshot_data_url
                ? t("screenContextScreenshotPreviewTitle")
                : (screenContextOcrWarning ?? t("screenContextRecognizedText"))}
            </strong>
            <button type="button" class="link-button" onclick={onClearScreenContextPreview}>
              <Trash2 size={14} />{t("clearPreview")}
            </button>
          </div>
          <p>{t("screenContextPreviewSensitive")}</p>
          {#if screenContextTestResult.screenshot_data_url}
            <div class="screenshot-preview">
              <div class="screenshot-preview-meta">
                <span>{screenContextTestResult.screenshot_width}×{screenContextTestResult.screenshot_height}</span>
                {#if typeof screenContextTestResult.screenshot_bytes === "number"}
                  <span>{Math.max(1, Math.round(screenContextTestResult.screenshot_bytes / 1024))} KB</span>
                {/if}
                <span>{screenContextTestResult.screenshot_mime === "image/png" ? "PNG" : "JPEG"}</span>
              </div>
              <img src={screenContextTestResult.screenshot_data_url} alt={t("screenContextScreenshotPreviewAlt")} />
              {#if screenContextScreenshotWarning}
                <small class="screenshot-warning">{screenContextScreenshotWarning}</small>
              {/if}
            </div>
            <div class="ocr-subhead">
              <strong>{screenContextOcrWarning ?? t("screenContextRecognizedText")}</strong>
            </div>
          {:else if screenContextScreenshotWarning}
            <small class="screenshot-warning">{screenContextScreenshotWarning}</small>
          {/if}
          <pre>{screenContextTestResult.text || t("screenContextNoText")}</pre>
        </div>
      {/if}
    </div>
    <div id="settings-prompt-context" class="form-panel">
      <div class="section-heading">
        <div class="section-heading-copy">
          <h3>{t("sceneContext")}</h3>
          <p>{t("sceneContextDescription")}</p>
          <SettingTags tags={[t("tagLocalOnly"), t("tagPrivacySensitive")]} />
        </div>
      </div>
      <label><span>{t("promptContext")}</span><textarea value={promptContextDraft} oninput={(event) => handlePromptContextInput(event.currentTarget.value)}></textarea></label>
      <div class="toggle-grid">
        <label class="check"><input type="checkbox" bind:checked={config.context.enable_recent_context} onchange={(event) => onOptionEnabledNotice("enable_recent_context", event.currentTarget.checked)} />{t("useRecentContext")}</label>
        <label class="check"><input type="checkbox" bind:checked={config.llm_post_edit.use_recent_context} />{t("useRecentContextForLlm")}</label>
      </div>
      <p class="field-hint">{t("recentContextHint")}</p>
      <p class="field-hint">{t("recentContextForLlmHint")}</p>
      {#if config.llm_post_edit.use_recent_context && !config.context.enable_recent_context}
        <div class="inline-warning">
          <AlertCircle size={16} />
          <span>{t("recentContextForLlmNeedsRecentContext")}</span>
        </div>
      {/if}
    </div>
  </section>
  <section class="settings-group">
    <div class="settings-group-heading"><h3>{t("polishingRulesGroupTitle")}</h3></div>
    <div id="settings-llm-prompt" class="form-panel">
      <div class="section-heading with-actions">
        <div class="section-heading-copy">
          <h3>{t("polishingPromptTitle")}</h3>
          <p>{t("polishingPromptDescription")}</p>
          <SettingTags tags={[t("tagOptional")]} />
          {#if !config.llm_post_edit.enabled}
            <p class="field-hint">{t("polishingPromptInactiveHint")}</p>
          {/if}
        </div>
        <div class="settings-inline-actions">
          <button class="test-button" type="button" onclick={onOpenLlmApiSettings}>{t("goApiConfig")}</button>
          <button class="test-button" type="button" onclick={onRestoreDefaultPrompt}><Sparkles size={16} />{t("restoreDefaultPrompt")}</button>
          <button class="test-button" type="button" onclick={onPreviewFinalPrompt}><FileText size={16} />{t("previewFinalPrompt")}</button>
        </div>
      </div>
      <AdvancedSettings
        title={t("promptAdvancedSettings")}
        description={t("promptAdvancedSettingsHint")}
        expanded={promptAdvancedExpanded}
        onToggle={() => (showPromptAdvanced = !showPromptAdvanced)}
      >
        <label class:field-invalid={Boolean(fieldError("llm_post_edit.system_prompt"))}>
          <span>{t("systemPrompt")}</span>
          <textarea data-config-field="llm_post_edit.system_prompt" aria-invalid={Boolean(fieldError("llm_post_edit.system_prompt"))} aria-describedby={fieldError("llm_post_edit.system_prompt") ? "setting-llm-system-prompt-error" : undefined} bind:value={config.llm_post_edit.system_prompt}></textarea>
          {#if fieldError("llm_post_edit.system_prompt")}<small id="setting-llm-system-prompt-error" class="field-error">{fieldError("llm_post_edit.system_prompt")}</small>{/if}
        </label>
        <label class:field-invalid={Boolean(fieldError("llm_post_edit.user_prompt_template"))}>
          <span>{t("userPromptTemplate")}</span>
          <textarea
            data-config-field="llm_post_edit.user_prompt_template"
            aria-invalid={Boolean(fieldError("llm_post_edit.user_prompt_template"))}
            aria-describedby={fieldError("llm_post_edit.user_prompt_template") ? "setting-llm-user-prompt-template-error" : undefined}
            bind:value={config.llm_post_edit.user_prompt_template}
          ></textarea>
          {#if fieldError("llm_post_edit.user_prompt_template")}<small id="setting-llm-user-prompt-template-error" class="field-error">{fieldError("llm_post_edit.user_prompt_template")}</small>{/if}
        </label>
        {#if promptBudgetHasError}
          <div class="inline-warning">
            <AlertCircle size={16} />
            <span>{t("llmBudgetRepairHint")}</span>
          </div>
          <div class="form-grid">
            <label class:field-invalid={Boolean(fieldError("llm_post_edit.screen_context_max_chars"))}>
              <span>{t("llmScreenContextMaxChars")}</span>
              <input type="number" min="0" max="2000" step="1" data-config-field="llm_post_edit.screen_context_max_chars" bind:value={config.llm_post_edit.screen_context_max_chars} />
              {#if fieldError("llm_post_edit.screen_context_max_chars")}<small class="field-error">{fieldError("llm_post_edit.screen_context_max_chars")}</small>{/if}
            </label>
            <label class:field-invalid={Boolean(fieldError("llm_post_edit.screen_context_max_lines"))}>
              <span>{t("llmScreenContextMaxLines")}</span>
              <input type="number" min="0" max="100" step="1" data-config-field="llm_post_edit.screen_context_max_lines" bind:value={config.llm_post_edit.screen_context_max_lines} />
              {#if fieldError("llm_post_edit.screen_context_max_lines")}<small class="field-error">{fieldError("llm_post_edit.screen_context_max_lines")}</small>{/if}
            </label>
            <label class:field-invalid={Boolean(fieldError("llm_post_edit.recent_context_max_chars"))}>
              <span>{t("llmRecentContextMaxChars")}</span>
              <input type="number" min="0" max="2000" step="1" data-config-field="llm_post_edit.recent_context_max_chars" bind:value={config.llm_post_edit.recent_context_max_chars} />
              {#if fieldError("llm_post_edit.recent_context_max_chars")}<small class="field-error">{fieldError("llm_post_edit.recent_context_max_chars")}</small>{/if}
            </label>
            <label class:field-invalid={Boolean(fieldError("llm_post_edit.reference_hotwords_limit"))}>
              <span>{t("llmReferenceHotwordsLimit")}</span>
              <input type="number" min="0" max="500" step="1" data-config-field="llm_post_edit.reference_hotwords_limit" bind:value={config.llm_post_edit.reference_hotwords_limit} />
              {#if fieldError("llm_post_edit.reference_hotwords_limit")}<small class="field-error">{fieldError("llm_post_edit.reference_hotwords_limit")}</small>{/if}
            </label>
          </div>
        {/if}
      </AdvancedSettings>
    </div>
  </section>
</section>

<style>
  .ocr-preview {
    display: grid;
    gap: 8px;
    min-width: 0;
    padding: 12px;
    background: #f8fbff;
    border: 1px solid var(--border);
    border-radius: 12px;
  }

  .ocr-preview.empty {
    background: #fff8ed;
  }

  .ocr-preview strong {
    color: var(--text-main);
    font-size: 13px;
    font-weight: 800;
  }

  .ocr-preview-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .ocr-preview-head .link-button {
    flex: 0 0 auto;
    min-height: 30px;
    padding: 0 10px;
    border-radius: 999px;
    font-size: 12px;
  }

  .ocr-preview p {
    margin: 0;
    color: var(--text-muted);
    font-size: 12px;
    line-height: 1.5;
  }

  .ocr-preview pre {
    max-height: 168px;
    margin: 0;
    overflow: auto;
    color: var(--text-secondary);
    font-family: inherit;
    font-size: 12px;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .inline-info-banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 10px;
    min-width: 0;
    padding: 10px 12px;
    color: var(--text-secondary);
    background: #f8fbff;
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 13px;
    line-height: 1.45;
  }

  .inline-info-banner :global(svg) {
    flex: 0 0 auto;
    color: var(--primary);
  }

  .inline-info-banner span {
    flex: 1 1 240px;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .screenshot-preview {
    display: grid;
    gap: 8px;
    min-width: 0;
    padding: 10px;
    background: #ffffff;
    border: 1px solid var(--border);
    border-radius: 10px;
  }

  .screenshot-preview-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .screenshot-preview-meta span {
    display: inline-flex;
    align-items: center;
    padding: 2px 8px;
    color: var(--text-secondary);
    background: #f1f5f9;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: 11px;
    font-weight: 700;
  }

  .screenshot-preview img {
    display: block;
    width: 100%;
    max-height: 240px;
    object-fit: contain;
    background: #f8fafc;
    border: 1px solid var(--border);
    border-radius: 8px;
  }

  .screenshot-warning {
    color: #8a4b00;
    font-size: 12px;
    line-height: 1.4;
  }

  .ocr-subhead {
    padding-top: 2px;
  }

  .inline-warning {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 10px 12px;
    color: #8a4b00;
    background: #fffaf3;
    border: 1px solid #f4d7ad;
    border-radius: 10px;
    font-size: 13px;
    line-height: 1.45;
  }

  .inline-warning :global(svg) {
    flex: 0 0 auto;
  }

  .auto-hotword-list-editor {
    display: grid;
    gap: 12px;
    padding: 14px;
    background: #fbfdff;
    border: 1px solid var(--border);
    border-radius: 10px;
  }

  .auto-hotword-list-head,
  .candidate-list-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
  }

  .auto-hotword-list-head > div:first-child {
    display: grid;
    gap: 4px;
    min-width: 0;
  }

  .auto-hotword-list-head strong,
  .candidate-list-head strong {
    color: var(--text-main);
    font-size: 14px;
    font-weight: 800;
  }

  .auto-hotword-list-head span {
    color: var(--text-secondary);
    font-size: 12px;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }

  .auto-hotword-status {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 10px 12px;
    color: var(--text-secondary);
    background: #f8fbff;
    border: 1px solid var(--border);
    border-radius: 8px;
    font-size: 13px;
    line-height: 1.4;
  }

  .auto-hotword-status :global(svg) {
    flex: 0 0 auto;
    color: var(--primary);
  }

  .auto-hotword-status span,
  .candidate-copy strong,
  .candidate-copy small,
  .candidate-copy span {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .auto-hotword-candidates {
    display: grid;
    gap: 10px;
  }

  .candidate-row {
    display: grid !important;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: start;
    gap: 10px;
    padding: 12px;
    background: #ffffff;
    border: 1px solid var(--border);
    border-radius: 8px;
    cursor: pointer;
  }

  .candidate-row:hover {
    border-color: rgba(47, 128, 237, 0.4);
    background: #f8fbff;
  }

  .candidate-row input {
    width: 16px;
    height: 16px;
    margin-top: 2px;
  }

  .candidate-copy {
    display: grid;
    gap: 4px;
    min-width: 0;
  }

  .candidate-copy strong {
    color: var(--text-main);
    font-size: 14px;
  }

  .candidate-copy small {
    color: var(--text-muted);
    font-size: 12px;
    line-height: 1.35;
  }

  .candidate-copy span {
    color: var(--text-secondary);
    font-size: 13px;
    line-height: 1.4;
  }
</style>
