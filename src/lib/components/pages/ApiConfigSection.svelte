<script lang="ts">
  import AdvancedSettings from "$lib/components/common/AdvancedSettings.svelte";
  import SecretInput from "$lib/components/common/SecretInput.svelte";
  import SettingTags from "$lib/components/common/SettingTags.svelte";
  import SettingsJumpNav from "$lib/components/common/SettingsJumpNav.svelte";
  import SetupStatusCard, {
    type SetupStatusItem,
    type SetupStatusWarning,
  } from "$lib/components/overview/SetupStatusCard.svelte";
  import type { CopyKey } from "$lib/i18n";
  import type { AppConfig, LlmTestStatusTone } from "$lib/types/app";
  import type { LlmTestSummary } from "$lib/utils/llmTestHistory";
  import { matchingPolishPreset, polishPresets } from "$lib/utils/polishPresets";
  import {
    ASR_PROVIDER_ALIYUN_FUN,
    ASR_PROVIDER_DOUBAO,
    DOUBAO_AUTH_MODE_AGENT_PLAN,
    DOUBAO_AUTH_MODE_API_KEY,
    DOUBAO_AUTH_MODE_APP_ACCESS,
    DOUBAO_SEED_ASR_2_RESOURCE_ID,
  } from "$lib/utils/asrProvider";
  import { Activity, AlertCircle, CheckCircle2, ExternalLink, ShieldCheck } from "lucide-svelte";

  type Translate = (key: CopyKey, values?: Record<string, string>) => string;
  const concurrentResourceId = "volc.seedasr.sauc.concurrent";
  const serviceJumpTargets = [
    { id: "settings-auth", label: "asrProviderAuthTitle" },
    { id: "settings-llm-api", label: "overviewLlm" },
  ] as const;

  const asrLanguageOptions: Array<{ value: string; labelKey: CopyKey }> = [
    { value: "", labelKey: "asrLanguageAuto" },
    { value: "en-US", labelKey: "asrLanguageEnUS" },
    { value: "ja-JP", labelKey: "asrLanguageJaJP" },
    { value: "id-ID", labelKey: "asrLanguageIdID" },
    { value: "es-MX", labelKey: "asrLanguageEsMX" },
    { value: "pt-BR", labelKey: "asrLanguagePtBR" },
    { value: "de-DE", labelKey: "asrLanguageDeDE" },
    { value: "fr-FR", labelKey: "asrLanguageFrFR" },
    { value: "ko-KR", labelKey: "asrLanguageKoKR" },
    { value: "fil-PH", labelKey: "asrLanguageFilPH" },
    { value: "ms-MY", labelKey: "asrLanguageMsMY" },
    { value: "th-TH", labelKey: "asrLanguageThTH" },
    { value: "ar-SA", labelKey: "asrLanguageArSA" },
    { value: "it-IT", labelKey: "asrLanguageItIT" },
    { value: "bn-BD", labelKey: "asrLanguageBnBD" },
    { value: "el-GR", labelKey: "asrLanguageElGR" },
    { value: "nl-NL", labelKey: "asrLanguageNlNL" },
    { value: "ru-RU", labelKey: "asrLanguageRuRU" },
    { value: "tr-TR", labelKey: "asrLanguageTrTR" },
    { value: "vi-VN", labelKey: "asrLanguageViVN" },
    { value: "pl-PL", labelKey: "asrLanguagePlPL" },
    { value: "ro-RO", labelKey: "asrLanguageRoRO" },
    { value: "ne-NP", labelKey: "asrLanguageNeNP" },
    { value: "uk-UA", labelKey: "asrLanguageUkUA" },
    { value: "yue-CN", labelKey: "asrLanguageYueCN" },
  ];

  const llmThinkingStrategyOptions: Array<{ value: string; labelKey: CopyKey }> = [
    { value: "auto", labelKey: "llmThinkingStrategyAuto" },
    { value: "dashscope_enable_thinking", labelKey: "llmThinkingStrategyDashscope" },
    { value: "thinking_disabled", labelKey: "llmThinkingStrategyDisabledObject" },
    { value: "openrouter_reasoning_none", labelKey: "llmThinkingStrategyOpenRouterNone" },
    { value: "openrouter_reasoning_low", labelKey: "llmThinkingStrategyOpenRouterLow" },
    { value: "openrouter_reasoning_minimal", labelKey: "llmThinkingStrategyOpenRouterMinimal" },
    { value: "omit", labelKey: "llmThinkingStrategyOmit" },
  ];

  const aliyunLanguageOptions: Array<{ value: string; labelKey: CopyKey }> = [
    { value: "", labelKey: "aliyunLanguageAuto" },
    { value: "zh", labelKey: "aliyunLanguageZh" },
    { value: "en", labelKey: "aliyunLanguageEn" },
    { value: "ja", labelKey: "aliyunLanguageJa" },
    { value: "ko", labelKey: "aliyunLanguageKo" },
    { value: "yue", labelKey: "aliyunLanguageYue" },
  ];

  const aliyunRegionOptions: Array<{ value: string; labelKey: CopyKey }> = [
    { value: "cn-beijing", labelKey: "aliyunRegionCnBeijing" },
    { value: "ap-southeast-1", labelKey: "aliyunRegionSingapore" },
  ];

  type Props = {
    config: AppConfig;
    t: Translate;
    requestedPanel: { id: string } | null;
    configExists: boolean;
    setupChecking: boolean;
    setupStatusReady: boolean;
    setupStatusItems: SetupStatusItem[];
    setupWarnings: SetupStatusWarning[];
    setupWarningCount: number;
    startTriggerText: string;
    requiresAsrAuth: boolean;
    testingAsr: boolean;
    testingLlm: boolean;
    hasLlmApiConfig: boolean;
    llmApiStatusText: string;
    llmTestStatusText: string;
    llmTestStatusTone?: LlmTestStatusTone;
    llmTestSummary: LlmTestSummary;
    fieldError: (field: string) => string;
    setupRequiredMessage: () => string;
    setupActionText: (action: string) => string;
    formatNumber: (value: number) => string;
    onScrollToSettingsPanel: (id: string) => void;
    onOpenSetupGuide: () => void;
    onOpenDoubaoAsrDocs: () => void;
    onOpenAliyunAsrDocs: () => void;
    onRefreshSetupStatus: () => void;
    onSetupAction: (action: string) => void;
    onTestAsrConfig: () => void;
    onAsrAuthChange: () => void;
    onTestLlmConfig: () => void;
    onLlmThinkingStrategyChange?: (strategy: string) => void;
  };

  let {
    config = $bindable<AppConfig>(),
    t,
    requestedPanel,
    configExists,
    setupChecking,
    setupStatusReady,
    setupStatusItems,
    setupWarnings,
    setupWarningCount,
    startTriggerText,
    requiresAsrAuth,
    testingAsr,
    testingLlm,
    hasLlmApiConfig,
    llmApiStatusText,
    llmTestStatusText,
    llmTestStatusTone = "idle",
    llmTestSummary,
    fieldError,
    setupRequiredMessage,
    setupActionText,
    formatNumber,
    onScrollToSettingsPanel,
    onOpenSetupGuide,
    onOpenDoubaoAsrDocs,
    onOpenAliyunAsrDocs,
    onRefreshSetupStatus,
    onSetupAction,
    onTestAsrConfig,
    onAsrAuthChange,
    onTestLlmConfig,
    onLlmThinkingStrategyChange,
  }: Props = $props();

  let showAsrAdvanced = $state(false);
  let showLlmAdvanced = $state(false);
  let activePolishPreset = $derived(matchingPolishPreset(config.llm_post_edit));

  $effect(() => {
    if (requestedPanel?.id === "settings-asr-language") showAsrAdvanced = true;
  });

  function applyPolishPreset(preset: (typeof polishPresets)[number]) {
    config.llm_post_edit.system_prompt = preset.system_prompt;
    config.llm_post_edit.user_prompt_template = preset.user_prompt_template;
  }
  let asrAdvancedHasError = $derived(Boolean(
    fieldError("aliyun_asr.region") ||
      fieldError("aliyun_asr.model") ||
      fieldError("aliyun_asr.websocket_url") ||
      fieldError("aliyun_asr.language_hint") ||
      fieldError("request.language") ||
      fieldError("auth.resource_id"),
  ));
  let llmAdvancedHasError = $derived(Boolean(fieldError("llm_post_edit.thinking_strategy")));
  let asrAdvancedExpanded = $derived(showAsrAdvanced || asrAdvancedHasError);
  let llmAdvancedExpanded = $derived(showLlmAdvanced || llmAdvancedHasError);

  function updateDoubaoAuthMode(event: Event) {
    const mode = (event.currentTarget as HTMLSelectElement).value;
    config.auth.mode = mode;
    if (mode === DOUBAO_AUTH_MODE_AGENT_PLAN || !config.auth.resource_id.trim()) {
      config.auth.resource_id = DOUBAO_SEED_ASR_2_RESOURCE_ID;
    }
    onAsrAuthChange();
  }
</script>

<section class="settings-stack">
  {#if requiresAsrAuth}
    <section class="auth-gate-card" aria-live="polite">
      <div class="auth-gate-copy">
        <strong>{t("apiOnboardingTitle")}</strong>
        <p>{!configExists ? t("setupMissingFile") : t("apiOnboardingDescription")}</p>
        <ol class="starter-steps" aria-label={t("apiOnboardingStepsLabel")}>
          <li>
            <span>1</span>
            <div>
              <strong>{t("apiOnboardingStepKeysTitle")}</strong>
              <small>{t("apiOnboardingStepKeysDescription")}</small>
            </div>
          </li>
          <li>
            <span>2</span>
            <div>
              <strong>{t("apiOnboardingStepTestTitle")}</strong>
              <small>{t("apiOnboardingStepTestDescription")}</small>
            </div>
          </li>
          <li>
            <span>3</span>
            <div>
              <strong>{t("apiOnboardingStepStartTitle")}</strong>
              <small>{t("apiOnboardingStepStartDescription", { hotkey: startTriggerText })}</small>
            </div>
          </li>
        </ol>
      </div>
      <div class="setup-actions">
        <button type="button" onclick={() => onScrollToSettingsPanel("settings-auth")}>{t("apiOnboardingPrimaryCta")}</button>
        <button type="button" class="secondary" onclick={onOpenSetupGuide}>{t("setupGuideCta")}</button>
      </div>
    </section>
  {/if}
  <div class="settings-group-heading">
    <h3>{t("navApiConfig")}</h3>
    <p>{t("apiConfigPageDescription")}</p>
  </div>
  <SetupStatusCard
    ready={setupStatusReady}
    checking={setupChecking}
    items={setupStatusItems}
    warnings={setupWarnings}
    texts={{
      title: t("setupHealthTitle"),
      pendingTitle: t(setupWarningCount === 1 ? "setupHealthPendingTitleOne" : "setupHealthPendingTitle", {
        count: formatNumber(setupWarningCount),
      }),
      pendingDescription: t("setupHealthPendingDescription"),
      checkingTitle: t("setupHealthCheckingTitle"),
      checkingDescription: t("setupHealthCheckingDescription"),
      readyTitle: t("setupHealthReadyTitle"),
      readyDescription: t("setupHealthReadyDescription", { hotkey: startTriggerText }),
      refresh: t("refreshSetup"),
      showDetails: t("setupShowDetails"),
      hideDetails: t("setupHideDetails"),
      warningSummary: (count: number) => t("setupWarningSummary", { count: formatNumber(count) }),
      actionText: setupActionText,
    }}
    onAction={onSetupAction}
    onRefresh={onRefreshSetupStatus}
  />
  <SettingsJumpNav targets={serviceJumpTargets} {t} onJump={onScrollToSettingsPanel} />
  <section class="settings-group">
    <div class="settings-group-heading">
      <h3>{t("speechRecognitionApiTitle")}</h3>
      <p>{t("speechRecognitionApiDescription")}</p>
    </div>
    <div id="settings-auth" class="form-panel">
      <div class="section-heading with-actions">
        <div class="section-heading-copy">
          <h3>{t("asrProviderAuthTitle")}</h3>
          <p>{config.asr.provider === ASR_PROVIDER_ALIYUN_FUN ? t("aliyunAuthRequiredHint") : t("doubaoAuthRequiredHint")}</p>
          <SettingTags tags={[{ label: t("tagRequired"), tone: "required" }, t("tagSentToService")]} />
          {#if requiresAsrAuth}
            <p class="setup-note">{setupRequiredMessage()}</p>
            <button class="link-button" type="button" onclick={onOpenSetupGuide}>{t("setupGuideCta")}</button>
          {/if}
        </div>
        <div class="settings-inline-actions">
          <button
            class="link-button"
            type="button"
            onclick={config.asr.provider === ASR_PROVIDER_ALIYUN_FUN ? onOpenAliyunAsrDocs : onOpenDoubaoAsrDocs}
          >
            <ExternalLink size={16} />{config.asr.provider === ASR_PROVIDER_ALIYUN_FUN ? t("aliyunDocsCta") : t("doubaoDocsCta")}
          </button>
          <button class="test-button" type="button" onclick={onTestAsrConfig} disabled={testingAsr}>
            <ShieldCheck size={16} />{testingAsr ? t("testingAsrConnection") : t("testAsrConnection")}
          </button>
        </div>
      </div>
      <div class="form-grid">
        <label class:field-invalid={Boolean(fieldError("asr.provider"))}>
          <span>{t("asrProviderSelect")}</span>
          <select
            data-config-field="asr.provider"
            aria-invalid={Boolean(fieldError("asr.provider"))}
            bind:value={config.asr.provider}
            onchange={onAsrAuthChange}
          >
            <option value={ASR_PROVIDER_DOUBAO}>{t("asrProviderDoubao")}</option>
            <option value={ASR_PROVIDER_ALIYUN_FUN}>{t("asrProviderAliyun")}</option>
          </select>
          {#if fieldError("asr.provider")}<small class="field-error">{fieldError("asr.provider")}</small>{/if}
          <small class="field-hint">{t("asrProviderHint")}</small>
        </label>
        {#if config.asr.provider === ASR_PROVIDER_ALIYUN_FUN}
          <SecretInput
            id="setting-aliyun-api-key"
            configField="aliyun_asr.api_key"
            bind:value={config.aliyun_asr.api_key}
            label="API Key"
            hint={t("aliyunApiKeyHint")}
            error={fieldError("aliyun_asr.api_key")}
            showLabel={t("showApiKey")}
            hideLabel={t("hideApiKey")}
            copyLabel={t("copyApiKey")}
            copiedLabel={t("apiKeyCopied")}
            copyFailedLabel={t("apiKeyCopyFailed")}
          />
          <label class:field-invalid={Boolean(fieldError("aliyun_asr.workspace_id"))}>
            <span>Workspace ID</span>
            <input id="setting-aliyun-workspace-id" data-config-field="aliyun_asr.workspace_id" aria-invalid={Boolean(fieldError("aliyun_asr.workspace_id"))} aria-describedby={fieldError("aliyun_asr.workspace_id") ? "setting-aliyun-workspace-id-error setting-aliyun-workspace-id-hint" : "setting-aliyun-workspace-id-hint"} autocomplete="off" bind:value={config.aliyun_asr.workspace_id} />
            {#if fieldError("aliyun_asr.workspace_id")}<small id="setting-aliyun-workspace-id-error" class="field-error">{fieldError("aliyun_asr.workspace_id")}</small>{/if}
            <small id="setting-aliyun-workspace-id-hint" class="field-hint">{t("aliyunWorkspaceHint")}</small>
          </label>
        {:else}
          <label class:field-invalid={Boolean(fieldError("auth.mode"))}>
            <span>{t("doubaoAuthMode")}</span>
            <select
              data-config-field="auth.mode"
              aria-invalid={Boolean(fieldError("auth.mode"))}
              value={config.auth.mode}
              onchange={updateDoubaoAuthMode}
            >
              <option value={DOUBAO_AUTH_MODE_API_KEY}>{t("doubaoAuthModeApiKey")}</option>
              <option value={DOUBAO_AUTH_MODE_APP_ACCESS}>{t("doubaoAuthModeAppAccess")}</option>
              <option value={DOUBAO_AUTH_MODE_AGENT_PLAN}>{t("doubaoAuthModeAgentPlan")}</option>
            </select>
            {#if fieldError("auth.mode")}<small class="field-error">{fieldError("auth.mode")}</small>{/if}
            <small class="field-hint">{t("doubaoAuthModeHint")}</small>
          </label>
          {#if config.auth.mode === DOUBAO_AUTH_MODE_API_KEY}
            <SecretInput
              id="setting-doubao-console-api-key"
              configField="auth.console_api_key"
              bind:value={config.auth.console_api_key}
              label={t("doubaoConsoleApiKey")}
              hint={t("doubaoConsoleApiKeyHint")}
              error={fieldError("auth.console_api_key")}
              showLabel={t("showApiKey")}
              hideLabel={t("hideApiKey")}
              copyLabel={t("copyApiKey")}
              copiedLabel={t("apiKeyCopied")}
              copyFailedLabel={t("apiKeyCopyFailed")}
            />
          {:else if config.auth.mode === DOUBAO_AUTH_MODE_AGENT_PLAN}
            <SecretInput
              id="setting-doubao-agent-plan-api-key"
              configField="auth.api_key"
              bind:value={config.auth.api_key}
              label={t("agentPlanApiKey")}
              hint={t("agentPlanApiKeyHint")}
              error={fieldError("auth.api_key")}
              showLabel={t("showApiKey")}
              hideLabel={t("hideApiKey")}
              copyLabel={t("copyApiKey")}
              copiedLabel={t("apiKeyCopied")}
              copyFailedLabel={t("apiKeyCopyFailed")}
            />
          {:else}
            <label class:field-invalid={Boolean(fieldError("auth.app_key"))}>
              <span>{t("appKey")}</span>
              <input id="setting-doubao-app-key" data-config-field="auth.app_key" aria-invalid={Boolean(fieldError("auth.app_key"))} aria-describedby={fieldError("auth.app_key") ? "setting-doubao-app-key-error" : undefined} autocomplete="off" bind:value={config.auth.app_key} />
              {#if fieldError("auth.app_key")}<small id="setting-doubao-app-key-error" class="field-error">{fieldError("auth.app_key")}</small>{/if}
            </label>
            <SecretInput
              id="setting-doubao-access-key"
              configField="auth.access_key"
              bind:value={config.auth.access_key}
              label={t("accessKey")}
              error={fieldError("auth.access_key")}
              showLabel={t("showApiKey")}
              hideLabel={t("hideApiKey")}
              copyLabel={t("copyApiKey")}
              copiedLabel={t("apiKeyCopied")}
              copyFailedLabel={t("apiKeyCopyFailed")}
            />
          {/if}
        {/if}
      </div>
      <AdvancedSettings
        title={t("asrAdvancedSettings")}
        description={t("asrAdvancedSettingsHint")}
        expanded={asrAdvancedExpanded}
        panelId="settings-asr-language"
        onToggle={() => (showAsrAdvanced = !showAsrAdvanced)}
      >
        {#if fieldError("auth.resource_id") && (config.asr.provider === ASR_PROVIDER_ALIYUN_FUN || config.auth.mode === DOUBAO_AUTH_MODE_AGENT_PLAN)}
          <p data-config-field="auth.resource_id" tabindex="-1" class="field-error">{fieldError("auth.resource_id")}</p>
        {/if}
        <div class="form-grid">
          {#if config.asr.provider === ASR_PROVIDER_ALIYUN_FUN}
            <label class:field-invalid={Boolean(fieldError("aliyun_asr.region"))}>
              <span>{t("aliyunRegion")}</span>
              <select data-config-field="aliyun_asr.region" aria-invalid={Boolean(fieldError("aliyun_asr.region"))} bind:value={config.aliyun_asr.region}>
                {#each aliyunRegionOptions as option}
                  <option value={option.value}>{t(option.labelKey)}</option>
                {/each}
              </select>
              {#if fieldError("aliyun_asr.region")}<small class="field-error">{fieldError("aliyun_asr.region")}</small>{/if}
            </label>
            <label class:field-invalid={Boolean(fieldError("aliyun_asr.model"))}>
              <span>{t("model")}</span>
              <input id="setting-aliyun-model" data-config-field="aliyun_asr.model" aria-invalid={Boolean(fieldError("aliyun_asr.model"))} aria-describedby={fieldError("aliyun_asr.model") ? "setting-aliyun-model-error setting-aliyun-model-hint" : "setting-aliyun-model-hint"} autocomplete="off" bind:value={config.aliyun_asr.model} />
              {#if fieldError("aliyun_asr.model")}<small id="setting-aliyun-model-error" class="field-error">{fieldError("aliyun_asr.model")}</small>{/if}
              <small id="setting-aliyun-model-hint" class="field-hint">{t("aliyunModelHint")}</small>
            </label>
            <label class:field-invalid={Boolean(fieldError("aliyun_asr.websocket_url"))}>
              <span>{t("aliyunWebsocketUrl")}</span>
              <input data-config-field="aliyun_asr.websocket_url" aria-invalid={Boolean(fieldError("aliyun_asr.websocket_url"))} autocomplete="off" bind:value={config.aliyun_asr.websocket_url} />
              {#if fieldError("aliyun_asr.websocket_url")}<small class="field-error">{fieldError("aliyun_asr.websocket_url")}</small>{/if}
              <small class="field-hint">{t("aliyunWebsocketUrlHint")}</small>
            </label>
            <label class:field-invalid={Boolean(fieldError("aliyun_asr.language_hint"))}>
              <span>{t("aliyunInputLanguage")}</span>
              <select data-config-field="aliyun_asr.language_hint" aria-invalid={Boolean(fieldError("aliyun_asr.language_hint"))} bind:value={config.aliyun_asr.language_hint}>
                {#each aliyunLanguageOptions as option}
                  <option value={option.value}>{t(option.labelKey)}</option>
                {/each}
              </select>
              {#if fieldError("aliyun_asr.language_hint")}<small class="field-error">{fieldError("aliyun_asr.language_hint")}</small>{/if}
              <small class="field-hint">{t("aliyunInputLanguageHint")}</small>
            </label>
          {:else}
            {#if config.auth.mode !== DOUBAO_AUTH_MODE_AGENT_PLAN}
              <label class:field-invalid={Boolean(fieldError("auth.resource_id"))}>
                <span>{t("doubaoResourceId")}</span>
                <select data-config-field="auth.resource_id" aria-invalid={Boolean(fieldError("auth.resource_id"))} aria-describedby="setting-doubao-resource-id-hint" bind:value={config.auth.resource_id}>
                  <option value={DOUBAO_SEED_ASR_2_RESOURCE_ID}>{t("doubaoResourceDuration")}</option>
                  <option value={concurrentResourceId}>{t("doubaoResourceConcurrent")}</option>
                  {#if config.auth.resource_id !== DOUBAO_SEED_ASR_2_RESOURCE_ID && config.auth.resource_id !== concurrentResourceId}
                    <option value={config.auth.resource_id}>{config.auth.resource_id || t("doubaoResourceDuration")}</option>
                  {/if}
                </select>
                {#if fieldError("auth.resource_id")}<small class="field-error">{fieldError("auth.resource_id")}</small>{/if}
                <small id="setting-doubao-resource-id-hint" class="field-hint">{t("doubaoResourceIdHint")}</small>
              </label>
            {/if}
            <label class:field-invalid={Boolean(fieldError("request.language"))}>
              <span>{t("asrInputLanguage")}</span>
              <select data-config-field="request.language" aria-invalid={Boolean(fieldError("request.language"))} bind:value={config.request.language}>
                {#each asrLanguageOptions as option}
                  <option value={option.value}>{t(option.labelKey)}</option>
                {/each}
              </select>
              {#if fieldError("request.language")}<small class="field-error">{fieldError("request.language")}</small>{/if}
              <small class="field-hint">{t("asrInputLanguageHint")}</small>
            </label>
          {/if}
        </div>
      </AdvancedSettings>
    </div>
  </section>
  <section class="settings-group">
    <div class="settings-group-heading">
      <h3>{t("llmApiSettings")}</h3>
      <p>{t("llmApiSettingsDescription")}</p>
    </div>
    <div id="settings-llm-api" class="form-panel">
      <div class="section-heading with-actions">
        <div class="section-heading-copy">
          <h3>{t("overviewLlm")}</h3>
          <p>{t("llmApiOptionalDescription")}</p>
          <SettingTags tags={[t("tagOptional"), t("tagSentToService")]} />
        </div>
      </div>
      <div class="optional-config-summary">
        <span>{llmApiStatusText}</span>
        <small>{t("llmApiOptionalUses")}</small>
      </div>
      <label class="check">
        <input
          type="checkbox"
          checked={config.llm_post_edit.enabled}
          onchange={(event) => {
            config.llm_post_edit.enabled = event.currentTarget.checked;
          }}
        />
        <span class="check-copy">
          <span>{t("enablePolishing")}</span>
          {#if !hasLlmApiConfig}<small>{t("llmApiRequiredForPolishing")}</small>{/if}
        </span>
      </label>
      <div class="polish-presets">
        <div class="polish-presets-heading">
          <strong>{t("polishPresetTitle")}</strong>
          {#if !activePolishPreset}<small>{t("polishPresetCustom")}</small>{/if}
        </div>
        <div class="polish-preset-actions" role="group" aria-label={t("polishPresetTitle")}>
          {#each polishPresets as preset (preset.label)}
            <button class="polish-preset-button" type="button" aria-pressed={activePolishPreset === preset} onclick={() => applyPolishPreset(preset)}>
              {t(preset.label)}
            </button>
          {/each}
          <button class="link-button" type="button" onclick={() => onScrollToSettingsPanel("settings-llm-prompt")}>
            {t("polishPresetEditPrompt")}
          </button>
        </div>
      </div>
      <div class="llm-screen-context-banner" class:is-disabled={!config.screen_context.enabled}>
        <span class="llm-screen-context-copy">
          {t(
            !config.screen_context.enabled
              ? "llmScreenRefDisabled"
              : config.screen_context.llm_mode === "ocr"
                ? "llmScreenRefOcr"
                : "llmScreenRefScreenshot",
          )}
        </span>
        <button
          class="link-button"
          type="button"
          onclick={() => onScrollToSettingsPanel("settings-screen-context")}
        >
          {t("llmScreenRefConfigure")}
        </button>
      </div>
      <p class="field-hint">
        {t(
          config.screen_context.enabled && config.screen_context.llm_mode !== "ocr"
            ? "llmPolishingDataHintScreenshot"
            : "llmPolishingDataHint",
        )}
      </p>
      <p class="field-hint">{t("llmAutoTestDataHint")}</p>
      <div id="llm-api-config-fields" class="llm-api-config-fields">
        <div class="form-grid llm-config-grid">
          <label class:field-invalid={Boolean(fieldError("llm_post_edit.base_url"))}>
            <span>Base URL</span>
            <input id="setting-llm-base-url" data-config-field="llm_post_edit.base_url" aria-invalid={Boolean(fieldError("llm_post_edit.base_url"))} aria-describedby={fieldError("llm_post_edit.base_url") ? "setting-llm-base-url-error setting-llm-base-url-hint" : "setting-llm-base-url-hint"} bind:value={config.llm_post_edit.base_url} />
            {#if fieldError("llm_post_edit.base_url")}<small id="setting-llm-base-url-error" class="field-error">{fieldError("llm_post_edit.base_url")}</small>{/if}
            <small id="setting-llm-base-url-hint" class="field-hint">{t("llmApiBaseUrlHint")}</small>
          </label>
          <SecretInput
            id="setting-llm-api-key"
            configField="llm_post_edit.api_key"
            bind:value={config.llm_post_edit.api_key}
            label="API Key"
            hint={t("llmApiKeyHint")}
            error={fieldError("llm_post_edit.api_key")}
            showLabel={t("showApiKey")}
            hideLabel={t("hideApiKey")}
            copyLabel={t("copyApiKey")}
            copiedLabel={t("apiKeyCopied")}
            copyFailedLabel={t("apiKeyCopyFailed")}
          />
          <label class:field-invalid={Boolean(fieldError("llm_post_edit.model"))}>
            <span>{t("model")}</span>
            <input id="setting-llm-model" data-config-field="llm_post_edit.model" aria-invalid={Boolean(fieldError("llm_post_edit.model"))} aria-describedby={fieldError("llm_post_edit.model") ? "setting-llm-model-error setting-llm-model-hint" : "setting-llm-model-hint"} bind:value={config.llm_post_edit.model} />
            {#if fieldError("llm_post_edit.model")}<small id="setting-llm-model-error" class="field-error">{fieldError("llm_post_edit.model")}</small>{/if}
            <small id="setting-llm-model-hint" class="field-hint">{t("llmApiModelHint")}</small>
          </label>
          <label class:field-invalid={Boolean(fieldError("llm_post_edit.min_chars"))}>
            <span>{t("minChars")}</span>
            <input type="number" min="0" max="10000" step="1"
              data-config-field="llm_post_edit.min_chars"
              aria-invalid={Boolean(fieldError("llm_post_edit.min_chars"))}
              aria-describedby={fieldError("llm_post_edit.min_chars") ? "setting-llm-min-chars-error setting-llm-min-chars-hint" : "setting-llm-min-chars-hint"}
              bind:value={config.llm_post_edit.min_chars} />
            {#if fieldError("llm_post_edit.min_chars")}<small id="setting-llm-min-chars-error" class="field-error">{fieldError("llm_post_edit.min_chars")}</small>{/if}
            <small id="setting-llm-min-chars-hint" class="field-hint">{t("minCharsHint")}</small>
          </label>
          <section class="llm-test-summary" aria-live="polite">
            <div class="llm-test-summary-heading">
              <span class="llm-test-summary-icon"><Activity size={17} /></span>
              <div>
                <strong>{t("llmTestHistoryTitle")}</strong>
                <small>
                  {llmTestSummary.sampleCount > 0
                    ? t(
                        llmTestSummary.sampleCount === 1
                          ? "llmTestHistoryDescriptionOne"
                          : "llmTestHistoryDescription",
                        { count: formatNumber(llmTestSummary.sampleCount) },
                      )
                    : t("llmTestHistoryEmpty")}
                </small>
              </div>
            </div>
            {#if llmTestSummary.sampleCount > 0}
              <div class="llm-test-metrics">
                <div>
                  <span>{t("llmAverageLatency")}</span>
                  <strong>{llmTestSummary.averageLatencyMs === null ? "—" : `${formatNumber(llmTestSummary.averageLatencyMs)} ms`}</strong>
                </div>
                <div>
                  <span>{t("llmTestSuccessRate")}</span>
                  <strong>{llmTestSummary.successRate}%</strong>
                </div>
                <div>
                  <span>{t("llmLatestTest")}</span>
                  <strong class:failed={!llmTestSummary.latestSucceeded}>
                    {llmTestSummary.latestSucceeded && llmTestSummary.latestLatencyMs !== null
                      ? `${formatNumber(llmTestSummary.latestLatencyMs)} ms`
                      : llmTestSummary.latestSucceeded
                        ? t("llmLatestTestSucceeded")
                      : t("llmLatestTestFailed")}
                  </strong>
                </div>
              </div>
            {/if}
            <small class="llm-test-privacy">{t("llmTestHistoryPrivacy")}</small>
          </section>
        </div>
        <AdvancedSettings
          title={t("llmAdvancedSettings")}
          description={t("llmAdvancedSettingsHint")}
          expanded={llmAdvancedExpanded}
          onToggle={() => (showLlmAdvanced = !showLlmAdvanced)}
        >
          <div class="form-grid">
            <label class:field-invalid={Boolean(fieldError("llm_post_edit.thinking_strategy"))}>
              <span>{t("llmThinkingStrategy")}</span>
              <select
                data-config-field="llm_post_edit.thinking_strategy"
                aria-invalid={Boolean(fieldError("llm_post_edit.thinking_strategy"))}
                bind:value={config.llm_post_edit.thinking_strategy}
                onchange={(event) =>
                  onLlmThinkingStrategyChange?.((event.currentTarget as HTMLSelectElement).value)}
              >
                {#each llmThinkingStrategyOptions as option}
                  <option value={option.value}>{t(option.labelKey)}</option>
                {/each}
              </select>
              {#if fieldError("llm_post_edit.thinking_strategy")}<small class="field-error">{fieldError("llm_post_edit.thinking_strategy")}</small>{/if}
              <small class="field-hint">{t("llmThinkingStrategyHint")}</small>
            </label>
          </div>
        </AdvancedSettings>
        <div class="llm-test-actions">
          <button class="test-button" type="button" onclick={onTestLlmConfig} disabled={testingLlm}>
            <ShieldCheck size={16} />{testingLlm ? t("testingLlmConnection") : t("testLlmConnection")}
          </button>
          {#if llmTestStatusText}
            <div
              class:testing={testingLlm || llmTestStatusTone === "testing"}
              class:success={!testingLlm && llmTestStatusTone === "success"}
              class:error={!testingLlm && llmTestStatusTone === "error"}
              class="llm-test-status"
              aria-live="polite"
            >
              {#if !testingLlm && llmTestStatusTone === "success"}
                <CheckCircle2 size={16} />
              {:else if !testingLlm && llmTestStatusTone === "error"}
                <AlertCircle size={16} />
              {:else}
                <ShieldCheck size={16} />
              {/if}
              <span>{llmTestStatusText}</span>
            </div>
          {/if}
        </div>
      </div>
    </div>
  </section>
</section>

<style>
  .polish-presets {
    display: grid;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--bg-page);
  }

  .polish-presets-heading,
  .polish-preset-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .polish-presets-heading small {
    color: var(--text-secondary);
  }

  .polish-preset-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-height: 34px;
    padding: 0 12px;
    color: var(--text-main);
    background: #ffffff;
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 13px;
    font-weight: 700;
    transition: color 140ms ease, background-color 140ms ease, border-color 140ms ease, box-shadow 140ms ease;
  }

  .polish-preset-button:hover {
    color: var(--primary);
    border-color: rgba(47, 128, 237, 0.45);
    background: #f8fbff;
  }

  .polish-preset-button[aria-pressed="true"] {
    color: #ffffff;
    border-color: var(--primary);
    background: var(--primary);
    box-shadow: 0 6px 14px rgba(47, 128, 237, 0.22);
  }

  .llm-screen-context-banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 12px;
    min-width: 0;
    padding: 10px 12px;
    background: #f8fbff;
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 13px;
    line-height: 1.45;
  }

  .llm-screen-context-banner.is-disabled {
    background: var(--bg-page);
  }

  .llm-screen-context-copy {
    flex: 1 1 240px;
    min-width: 0;
    color: var(--text-secondary);
    overflow-wrap: anywhere;
  }

  .optional-config-summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 10px 12px;
    color: var(--text-secondary);
    background: #f8fbff;
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 13px;
    line-height: 1.45;
  }

  .optional-config-summary span {
    min-width: 0;
    color: var(--text-main);
    font-weight: 800;
    overflow-wrap: anywhere;
  }

  .optional-config-summary small {
    color: var(--text-secondary);
    overflow-wrap: anywhere;
  }

  .llm-test-actions {
    display: grid;
    gap: 10px;
    justify-items: start;
  }

  .llm-test-status {
    display: grid;
    grid-template-columns: 18px minmax(0, 1fr);
    align-items: start;
    gap: 8px;
    width: 100%;
    margin: 0;
    padding: 9px 11px;
    color: var(--text-main);
    background: #f8fbff;
    border: 1px solid var(--border);
    border-radius: 8px;
    font-size: 13px;
    line-height: 1.45;
  }

  .llm-test-status.testing {
    color: #174ea6;
    background: #f1f6ff;
    border-color: #bfd6ff;
  }

  .llm-test-status.success {
    color: #0f5132;
    background: #f0fdf4;
    border-color: #bbf7d0;
  }

  .llm-test-status.error {
    color: #991b1b;
    background: #fef2f2;
    border-color: #fecaca;
  }

  .llm-test-status span {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .llm-api-config-fields {
    display: grid;
    gap: 14px;
  }

  .llm-config-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .llm-test-summary {
    grid-column: 1 / -1;
    display: grid;
    align-self: stretch;
    gap: 12px;
    min-width: 0;
    padding: 13px 14px;
    background: linear-gradient(145deg, #f7fbff 0%, #f2f7ff 100%);
    border: 1px solid #cfe0f7;
    border-radius: 12px;
  }

  .llm-test-summary-heading {
    display: grid;
    grid-template-columns: 32px minmax(0, 1fr);
    align-items: start;
    gap: 10px;
  }

  .llm-test-summary-heading > div {
    display: grid;
    gap: 3px;
    min-width: 0;
  }

  .llm-test-summary-heading strong {
    color: var(--text-main);
    font-size: 13px;
  }

  .llm-test-summary-heading small,
  .llm-test-privacy {
    color: var(--text-muted);
    font-size: 11px;
    line-height: 1.4;
  }

  .llm-test-summary-icon {
    display: grid;
    width: 32px;
    height: 32px;
    place-items: center;
    color: var(--primary);
    background: #e5f0ff;
    border-radius: 10px;
  }

  .llm-test-metrics {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }

  .llm-test-metrics > div {
    display: grid;
    gap: 3px;
    min-width: 0;
    padding: 8px 9px;
    background: rgba(255, 255, 255, 0.78);
    border: 1px solid rgba(207, 224, 247, 0.82);
    border-radius: 9px;
  }

  .llm-test-metrics span {
    color: var(--text-muted);
    font-size: 10px;
    line-height: 1.25;
  }

  .llm-test-metrics strong {
    color: var(--text-main);
    font-size: 13px;
    line-height: 1.25;
    white-space: nowrap;
  }

  .llm-test-metrics strong.failed {
    color: #b54747;
  }

  .llm-test-privacy {
    overflow-wrap: anywhere;
  }

  .setup-note {
    margin: 8px 0 0;
    color: #8a4b00;
    font-size: 13px;
    line-height: 1.45;
  }

  .auth-gate-card {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: start;
    gap: 16px;
    padding: 16px;
    background: linear-gradient(180deg, #fffaf3 0%, #fffefd 100%);
    border: 1px solid #f7cf96;
    border-radius: 14px;
  }

  .auth-gate-copy {
    display: grid;
    gap: 10px;
    min-width: 0;
  }

  .auth-gate-card strong {
    color: var(--text-main);
  }

  .auth-gate-card p {
    margin: 4px 0 0;
    color: var(--text-secondary);
    font-size: 14px;
  }

  .starter-steps {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .starter-steps li {
    display: grid;
    grid-template-columns: 26px minmax(0, 1fr);
    align-items: start;
    gap: 8px;
    min-width: 0;
    padding: 10px;
    background: rgba(255, 255, 255, 0.72);
    border: 1px solid rgba(247, 207, 150, 0.72);
    border-radius: 12px;
  }

  .starter-steps li > span {
    display: grid;
    width: 26px;
    height: 26px;
    place-items: center;
    color: #8a4b00;
    background: #ffedd5;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 900;
  }

  .starter-steps li div {
    display: grid;
    gap: 3px;
    min-width: 0;
  }

  .starter-steps li strong,
  .starter-steps li small {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .starter-steps li strong {
    font-size: 13px;
    line-height: 1.25;
  }

  .starter-steps li small {
    color: #715536;
    font-size: 12px;
    line-height: 1.35;
  }

  .setup-actions {
    display: flex;
    flex: 0 0 auto;
    flex-wrap: wrap;
    gap: 10px;
  }

  .setup-actions button {
    min-height: 36px;
    padding: 0 12px;
    color: #ffffff;
    background: var(--primary);
    border-radius: 10px;
    font-weight: 600;
  }

  .setup-actions .secondary {
    color: var(--primary);
    background: var(--primary-light);
  }

  @media (max-width: 920px) {
    .auth-gate-card {
      grid-template-columns: 1fr;
    }

    .setup-actions {
      justify-content: stretch;
    }

    .setup-actions button {
      flex: 1 1 150px;
    }

    .llm-config-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 720px) {
    .starter-steps {
      grid-template-columns: 1fr;
    }
  }
</style>
