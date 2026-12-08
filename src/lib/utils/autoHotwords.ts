import type { CopyKey } from "$lib/i18n";
import type { AppConfig, AutoHotwordStatus, SelectableHotwordCandidate } from "$lib/types/app";
import { dedupeHotwords } from "$lib/utils/hotwords";

type Translate = (key: CopyKey, values?: Record<string, string>) => string;

export function showAutoHotwordDetails(config: AppConfig, fieldError: (field: string) => string) {
  return (
    config.auto_hotwords.enabled ||
    config.auto_hotwords.accepted_hotwords.length > 0 ||
    Boolean(fieldError("auto_hotwords.max_history_chars") || fieldError("auto_hotwords.max_candidates"))
  );
}

export function autoHotwordStatusText(
  status: AutoHotwordStatus | null,
  t: Translate,
  formatNumber: (value: number) => string = String,
) {
  if (!status) return t("autoHotwordsStatusUnknown");
  const key = status.entry_count === 1 ? "autoHotwordsStatusOne" : "autoHotwordsStatus";
  return t(key, {
    entries: formatNumber(status.entry_count),
    chars: formatNumber(status.total_chars),
    max: formatNumber(status.max_history_chars),
  });
}

export function mapGeneratedHotwordCandidates(candidates: SelectableHotwordCandidate[] | Array<Omit<SelectableHotwordCandidate, "selected">>) {
  return candidates.map((item) => ({
    ...item,
    selected: true,
  }));
}

export function buildFinalPromptPreview(
  config: AppConfig,
  sampleText: string,
  hotwords: string[],
  labels: {
    dictionary: string;
    dictionaryPurpose: string;
    dictionaryEnd: string;
    context: string;
    contextPurpose: string;
    contextEnd: string;
    recentContext: string;
    recentContextPurpose: string;
    recentContextEnd: string;
    recentContextPlaceholder: string;
    screenOcrContext: string;
    screenOcrPurpose: string;
    screenOcrEnd: string;
    screenOcrPlaceholder: string;
    screenScreenshotContext: string;
    screenScreenshotPurpose: string;
    screenScreenshotEnd: string;
    screenScreenshotPlaceholder: string;
    referenceRules: string;
    systemPrompt: string;
    userPromptTemplate: string;
    empty: string;
    summaryTitle: string;
    sceneContextSummary: string;
    recentContextPolicyDisabled: string;
    recentContextPolicyEnabled: string;
    recentContextPolicyNeedsLocal: string;
    screenScreenshotPolicyEnabled: string;
    screenOcrPolicyEnabled: string;
    screenOcrPolicyDisabled: string;
    actualPromptTitle: string;
  },
) {
  let userPrompt = config.llm_post_edit.user_prompt_template.replace("{text}", sampleText);
  const referenceBlocks: string[] = [];
  const llmHotwords = hotwords.slice(0, config.llm_post_edit.reference_hotwords_limit);
  if (llmHotwords.length > 0) {
    referenceBlocks.push(`${labels.dictionary}\n${labels.dictionaryPurpose}\n${llmHotwords.join("\n")}\n${labels.dictionaryEnd}`);
  }
  const promptContext = config.context.prompt_context.map((item) => item.text.trim()).filter(Boolean);
  const promptContextText = promptContext.length > 0 ? promptContext.map((item) => `- ${item}`).join("\n") : labels.empty;
  if (promptContext.length > 0) {
    referenceBlocks.push(`${labels.context}\n${labels.contextPurpose}\n${promptContextText}\n${labels.contextEnd}`);
  }
  const recentContextEnabledForLlm =
    config.llm_post_edit.use_recent_context && config.context.enable_recent_context && config.llm_post_edit.recent_context_max_chars > 0;
  if (recentContextEnabledForLlm) {
    referenceBlocks.push(`${labels.recentContext}\n${labels.recentContextPurpose}\n${labels.recentContextPlaceholder}\n${labels.recentContextEnd}`);
  }
  const screenScreenshotEnabledForLlm =
    config.screen_context.enabled && config.screen_context.llm_mode !== "ocr";
  const screenOcrEnabledForLlm =
    config.screen_context.enabled &&
    config.screen_context.llm_mode === "ocr" &&
    config.llm_post_edit.screen_context_max_chars > 0 &&
    config.llm_post_edit.screen_context_max_lines > 0;
  if (screenScreenshotEnabledForLlm) {
    referenceBlocks.push(`${labels.screenScreenshotContext}\n${labels.screenScreenshotPurpose}\n${labels.screenScreenshotPlaceholder}\n${labels.screenScreenshotEnd}`);
  } else if (screenOcrEnabledForLlm) {
    referenceBlocks.push(`${labels.screenOcrContext}\n${labels.screenOcrPurpose}\n${labels.screenOcrPlaceholder}\n${labels.screenOcrEnd}`);
  }
  if (referenceBlocks.length > 0) {
    userPrompt += `\n\n${labels.referenceRules}\n\n${referenceBlocks.join("\n\n")}`;
  }
  const recentContextPolicy = config.llm_post_edit.use_recent_context && config.llm_post_edit.recent_context_max_chars > 0
    ? config.context.enable_recent_context
      ? labels.recentContextPolicyEnabled
      : labels.recentContextPolicyNeedsLocal
    : labels.recentContextPolicyDisabled;
  const screenOcrPolicy = screenScreenshotEnabledForLlm
    ? labels.screenScreenshotPolicyEnabled
    : screenOcrEnabledForLlm
      ? labels.screenOcrPolicyEnabled
      : labels.screenOcrPolicyDisabled;
  const summary = `${labels.summaryTitle}\n${labels.sceneContextSummary}\n${promptContextText}\n\n${recentContextPolicy}\n${screenOcrPolicy}`;
  const actualPrompt = `${labels.actualPromptTitle}\n\n${labels.systemPrompt}\n${config.llm_post_edit.system_prompt || labels.empty}\n\n${labels.userPromptTemplate}\n${userPrompt}`;
  return `${summary}\n\n${actualPrompt}`;
}

export function applySelectedAutoHotwords(
  config: AppConfig,
  candidates: SelectableHotwordCandidate[],
  existingEffectiveHotwords: string[],
) {
  const selected = candidates
    .filter((candidate) => candidate.selected)
    .map((candidate) => candidate.word.trim())
    .filter(Boolean);
  const merged = [...config.auto_hotwords.accepted_hotwords];
  const seen = new Set(existingEffectiveHotwords.map((item) => item.trim().toLocaleLowerCase()).filter(Boolean));
  let added = 0;
  for (const word of selected) {
    const key = word.toLocaleLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    merged.push(word);
    added += 1;
  }
  return {
    added,
    acceptedHotwords: dedupeHotwords(merged),
  };
}
