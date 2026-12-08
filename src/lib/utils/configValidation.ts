import type { CopyKey } from "$lib/i18n";
import type { AppConfig, ConfigSaveError, ConfigValidationError } from "$lib/types/app";

type Translate = (key: CopyKey, values?: Record<string, string>) => string;

type NumericFieldSpec = {
  field: string;
  min: number;
  max: number;
  integer: boolean;
  /** Matches `unchanged_hidden_config_field` in `src-tauri/src/commands/config_commands.rs`. */
  allowUnchangedHidden?: boolean;
  read: (config: AppConfig) => unknown;
};

const REQUIRED_NUMERIC_FIELDS: readonly NumericFieldSpec[] = [
  {
    field: "asr.no_feedback_auto_stop_seconds",
    min: 0,
    max: 300,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.asr?.no_feedback_auto_stop_seconds,
  },
  {
    field: "audio.sample_rate",
    min: 8_000,
    max: 96_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.audio?.sample_rate,
  },
  {
    field: "audio.channels",
    min: 1,
    max: 2,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.audio?.channels,
  },
  {
    field: "audio.segment_ms",
    min: 20,
    max: 2_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.audio?.segment_ms,
  },
  {
    field: "audio.max_record_seconds",
    min: 1,
    max: 3_600,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.audio?.max_record_seconds,
  },
  {
    field: "audio.stop_grace_ms",
    min: 0,
    max: 10_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.audio?.stop_grace_ms,
  },
  {
    field: "audio.input_gain_db",
    min: -12,
    max: 24,
    integer: false,
    read: (config) => config.audio?.input_gain_db,
  },
  {
    field: "aliyun_asr.max_sentence_silence",
    min: 200,
    max: 6_000,
    integer: true,
    read: (config) => config.aliyun_asr?.max_sentence_silence,
  },
  {
    field: "request.final_result_timeout_seconds",
    min: 1,
    max: 120,
    integer: false,
    allowUnchangedHidden: true,
    read: (config) => config.request?.final_result_timeout_seconds,
  },
  {
    field: "context.recent_context_rounds",
    min: 0,
    max: 10_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.context?.recent_context_rounds,
  },
  {
    field: "screen_context.max_chars",
    min: 100,
    max: 4_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.screen_context?.max_chars,
  },
  {
    field: "screen_context.timeout_ms",
    min: 100,
    max: 3_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.screen_context?.timeout_ms,
  },
  {
    field: "typing.paste_delay_ms",
    min: 0,
    max: 5_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.typing?.paste_delay_ms,
  },
  {
    field: "typing.clipboard_restore_delay_ms",
    min: 0,
    max: 10_000,
    integer: true,
    read: (config) => config.typing?.clipboard_restore_delay_ms,
  },
  {
    field: "typing.clipboard_snapshot_max_bytes",
    min: 0,
    max: 256 * 1024 * 1024,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.typing?.clipboard_snapshot_max_bytes,
  },
  {
    field: "typing.clipboard_open_retry_count",
    min: 0,
    max: 100,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.typing?.clipboard_open_retry_count,
  },
  {
    field: "typing.clipboard_open_retry_interval_ms",
    min: 0,
    max: 10_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.typing?.clipboard_open_retry_interval_ms,
  },
  {
    field: "auto_hotwords.max_history_chars",
    min: 1_000,
    max: 20_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.auto_hotwords?.max_history_chars,
  },
  {
    field: "auto_hotwords.max_candidates",
    min: 5,
    max: 100,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.auto_hotwords?.max_candidates,
  },
  {
    field: "llm_post_edit.min_chars",
    min: 0,
    max: 10_000,
    integer: true,
    read: (config) => config.llm_post_edit?.min_chars,
  },
  {
    field: "llm_post_edit.screen_context_max_chars",
    min: 0,
    max: 2_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.llm_post_edit?.screen_context_max_chars,
  },
  {
    field: "llm_post_edit.screen_context_max_lines",
    min: 0,
    max: 100,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.llm_post_edit?.screen_context_max_lines,
  },
  {
    field: "llm_post_edit.recent_context_max_chars",
    min: 0,
    max: 2_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.llm_post_edit?.recent_context_max_chars,
  },
  {
    field: "llm_post_edit.reference_hotwords_limit",
    min: 0,
    max: 500,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.llm_post_edit?.reference_hotwords_limit,
  },
  {
    field: "llm_post_edit.timeout_seconds",
    min: 1,
    max: 300,
    integer: false,
    allowUnchangedHidden: true,
    read: (config) => config.llm_post_edit?.timeout_seconds,
  },
  {
    field: "ui.width",
    min: 160,
    max: 1_200,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.ui?.width,
  },
  {
    field: "ui.height",
    min: 52,
    max: 400,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.ui?.height,
  },
  {
    field: "ui.margin_bottom",
    min: 0,
    max: 4_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.ui?.margin_bottom,
  },
  {
    field: "ui.opacity",
    min: 0.05,
    max: 1,
    integer: false,
    read: (config) => config.ui?.opacity,
  },
  {
    field: "ui.scroll_interval_ms",
    min: 0,
    max: 10_000,
    integer: true,
    allowUnchangedHidden: true,
    read: (config) => config.ui?.scroll_interval_ms,
  },
];

const NUMERIC_SPEC_BY_FIELD = new Map<string, NumericFieldSpec>(
  REQUIRED_NUMERIC_FIELDS.map((spec) => [spec.field, spec]),
);

function formatRangeMessage(spec: Pick<NumericFieldSpec, "min" | "max" | "integer">, t: Translate) {
  return t(spec.integer ? "validationIntegerRange" : "validationNumberRange", {
    min: String(spec.min),
    max: String(spec.max),
  });
}

export function validateLocalConfigFields(
  config: AppConfig,
  previousConfig: AppConfig | null | undefined,
  t: Translate,
): ConfigValidationError[] {
  const errors: ConfigValidationError[] = [];

  for (const spec of REQUIRED_NUMERIC_FIELDS) {
    const rawValue = spec.read(config);
    if (typeof rawValue !== "number" || !Number.isFinite(rawValue)) {
      errors.push({
        field: spec.field,
        message: t("validationNumberRequired", {
          min: String(spec.min),
          max: String(spec.max),
        }),
      });
      continue;
    }

    if (spec.integer && !Number.isInteger(rawValue)) {
      errors.push({
        field: spec.field,
        message: formatRangeMessage(spec, t),
      });
      continue;
    }

    if (rawValue < spec.min || rawValue > spec.max) {
      const previousValue = previousConfig ? spec.read(previousConfig) : undefined;
      if (spec.allowUnchangedHidden && previousValue === rawValue) {
        continue;
      }
      errors.push({
        field: spec.field,
        message: formatRangeMessage(spec, t),
      });
    }
  }

  const accelerateScore = config.request?.accelerate_score;
  if (accelerateScore !== null && accelerateScore !== undefined) {
    if (typeof accelerateScore !== "number" || !Number.isFinite(accelerateScore) || !Number.isInteger(accelerateScore) || accelerateScore < 0 || accelerateScore > 20) {
      errors.push({
        field: "request.accelerate_score",
        message: t("validationIntegerRange", { min: "0", max: "20" }),
      });
    }
  }

  return errors;
}

export function localizeConfigValidationError(
  error: ConfigValidationError,
  t: Translate,
): ConfigValidationError {
  const { field, message } = error;
  const numericSpec = NUMERIC_SPEC_BY_FIELD.get(field);
  if (numericSpec) {
    return { field, message: formatRangeMessage(numericSpec, t) };
  }
  if (field === "request.accelerate_score") {
    return { field, message: t("validationIntegerRange", { min: "0", max: "20" }) };
  }

  switch (field) {
    case "hotkey": {
      if (message.includes("占用")) return { field, message: t("validationHotkeyInUse") };
      if (message.includes("不能为空")) return { field, message: t("hotkeyRequired") };
      if (message.includes("修饰键") && message.includes("至少")) return { field, message: t("hotkeyNeedsModifier") };
      return { field, message: t("hotkeyUnsupported") };
    }
    case "asr.provider":
      return { field, message: t("validationInvalidAsrProvider") };
    case "auth.mode":
      return { field, message: t("validationInvalidDoubaoAuthMode") };
    case "auth.resource_id":
      return { field, message: t("validationAgentPlanResourceId") };
    case "typing.paste_method":
      return { field, message: t("validationInvalidPasteMethod") };
    case "tray.close_behavior":
      return { field, message: t("validationInvalidCloseBehavior") };
    case "request.ws_url":
      return { field, message: t("validationWsUrlScheme") };
    case "aliyun_asr.websocket_url":
      return { field, message: t("validationAliyunWsUrlScheme") };
    case "aliyun_asr.region":
      return { field, message: t("validationInvalidAliyunRegion") };
    case "request.language":
      return { field, message: t("validationInvalidAsrLanguage") };
    case "llm_post_edit.base_url":
      if (message.includes("http://") || message.includes("https://")) {
        return { field, message: t("validationHttpUrlScheme") };
      }
      return { field, message: t("validationLlmBaseUrlRequired") };
    case "llm_post_edit.api_key":
      return { field, message: t("validationLlmApiKeyRequired") };
    case "llm_post_edit.model":
      return { field, message: t("validationLlmModelRequired") };
    case "llm_post_edit.user_prompt_template":
      return { field, message: t("validationLlmPromptTemplateText") };
    case "llm_post_edit.thinking_strategy":
      return { field, message: t("validationInvalidThinkingStrategy") };
    case "screen_context.capture_scope":
      return { field, message: t("validationInvalidScreenScope") };
    case "screen_context.llm_mode":
      return { field, message: t("validationInvalidScreenLlmMode") };
    case "ui.background_color":
    case "ui.text_color":
      return { field, message: t("validationHexColor") };
    case "update.github_repo":
      return { field, message: t("validationGithubRepo") };
    default:
      return { field, message: t("validationFailed") };
  }
}

export function localizeConfigSaveError(rawError: unknown, t: Translate): ConfigSaveError {
  if (typeof rawError === "object" && rawError !== null) {
    const maybeError = rawError as { message?: unknown; errors?: unknown };
    const rawErrors = Array.isArray(maybeError.errors)
      ? (maybeError.errors as ConfigValidationError[]).filter(
          (entry) => Boolean(entry && typeof entry.field === "string" && typeof entry.message === "string"),
        )
      : [];

    if (rawErrors.length > 0) {
      const localizedErrors = rawErrors.map((entry) => localizeConfigValidationError(entry, t));
      const rawMessage = typeof maybeError.message === "string" ? maybeError.message : "";
      if (
        localizedErrors.length === 1 &&
        localizedErrors[0].field === "hotkey" &&
        (rawMessage.includes("快捷键") || rawErrors[0].message.includes("占用"))
      ) {
        return {
          message: localizedErrors[0].message,
          errors: localizedErrors,
        };
      }
      return {
        message: t("validationFailed"),
        errors: localizedErrors,
      };
    }

    return {
      message: t("configSaveFailedGeneric"),
      errors: [],
    };
  }

  return {
    message: t("configSaveFailedGeneric"),
    errors: [],
  };
}
