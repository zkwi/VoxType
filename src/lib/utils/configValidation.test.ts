import { describe, expect, it } from "vitest";
import { fallbackConfig } from "$lib/app/defaults";
import { copy, type CopyKey, type Language } from "$lib/i18n";
import { clonePlain } from "$lib/utils/config";
import { localizeConfigSaveError, validateLocalConfigFields } from "./configValidation";

function makeT(language: Language) {
  return (key: CopyKey, values: Record<string, string> = {}) => {
    let text: string = copy[language][key];
    for (const [name, replacement] of Object.entries(values)) {
      text = text.replace(`{${name}}`, replacement);
    }
    return text;
  };
}

describe("local config numeric pre-validation", () => {
  it("passes for valid default config", () => {
    const config = clonePlain(fallbackConfig);
    expect(validateLocalConfigFields(config, config, makeT("zh-CN"))).toEqual([]);
  });

  it("blocks cleared (null/NaN) required numeric fields with localized field errors", () => {
    const previous = clonePlain(fallbackConfig);
    const edited = clonePlain(fallbackConfig);
    // Simulate Svelte setting <input type="number"> bound value to null when user backspaces all digits.
    (edited.llm_post_edit as { min_chars: unknown }).min_chars = null;
    (edited.asr as { no_feedback_auto_stop_seconds: unknown }).no_feedback_auto_stop_seconds = null;
    (edited.audio as { input_gain_db: unknown }).input_gain_db = Number.NaN;
    (edited.screen_context as { max_chars: unknown }).max_chars = undefined;

    const errors = validateLocalConfigFields(edited, previous, makeT("en"));
    const byField = Object.fromEntries(errors.map((entry) => [entry.field, entry.message]));

    expect(byField["llm_post_edit.min_chars"]).toBe("Enter a valid number between 0 and 10000.");
    expect(byField["asr.no_feedback_auto_stop_seconds"]).toBe("Enter a valid number between 0 and 300.");
    expect(byField["audio.input_gain_db"]).toBe("Enter a valid number between -12 and 24.");
    expect(byField["screen_context.max_chars"]).toBe("Enter a valid number between 100 and 4000.");
  });

  it("validates integer constraints and bounds matching Rust config_validation.rs", () => {
    const previous = clonePlain(fallbackConfig);
    const edited = clonePlain(fallbackConfig);
    edited.llm_post_edit.min_chars = 12.5;
    edited.audio.input_gain_db = 30;
    edited.llm_post_edit.screen_context_max_chars = 2500;
    edited.llm_post_edit.screen_context_max_lines = 120;
    edited.llm_post_edit.recent_context_max_chars = -1;
    edited.llm_post_edit.reference_hotwords_limit = 600;

    const errors = validateLocalConfigFields(edited, previous, makeT("zh-CN"));
    const fields = errors.map((entry) => entry.field);

    expect(fields).toContain("llm_post_edit.min_chars");
    expect(fields).toContain("audio.input_gain_db");
    expect(fields).toContain("llm_post_edit.screen_context_max_chars");
    expect(fields).toContain("llm_post_edit.screen_context_max_lines");
    expect(fields).toContain("llm_post_edit.recent_context_max_chars");
    expect(fields).toContain("llm_post_edit.reference_hotwords_limit");
  });

  it("does not block visible saves for unchanged hidden out-of-range fields, matching backend policy", () => {
    const previous = clonePlain(fallbackConfig);
    previous.audio.sample_rate = 0;
    const edited = clonePlain(previous);
    edited.llm_post_edit.min_chars = 50;

    expect(validateLocalConfigFields(edited, previous, makeT("zh-CN"))).toEqual([]);

    // Changing the hidden field itself still validates it.
    edited.audio.sample_rate = 100;
    expect(validateLocalConfigFields(edited, previous, makeT("zh-CN")).map((e) => e.field)).toEqual([
      "audio.sample_rate",
    ]);
  });
});

describe("backend config save error localization", () => {
  it("localizes hotkey-in-use and field errors across zh-CN, zh-TW, and en", () => {
    const backendError = {
      message: "快捷键注册测试失败：already registered",
      errors: [{ field: "hotkey", message: "该快捷键可能已被其他程序占用，请换一个。" }],
    };

    for (const lang of ["zh-CN", "zh-TW", "en"] as const) {
      const t = makeT(lang);
      const localized = localizeConfigSaveError(backendError, t);
      expect(localized.message).toBe(t("validationHotkeyInUse"));
      expect(localized.errors).toEqual([{ field: "hotkey", message: t("validationHotkeyInUse") }]);
    }
  });

  it("never leaks raw serde English error strings", () => {
    const rawSerdeError =
      "invalid args `config` for command `save_app_config`: invalid type: null, expected usize";
    const t = makeT("zh-CN");
    const localized = localizeConfigSaveError(rawSerdeError, t);

    expect(localized.message).toBe(t("configSaveFailedGeneric"));
    expect(localized.message).not.toContain("serde");
    expect(localized.message).not.toContain("usize");
    expect(localized.errors).toEqual([]);
  });

  it("maps LLM and URL validation errors to localized copy", () => {
    const t = makeT("en");
    const localized = localizeConfigSaveError(
      {
        message: "配置存在不合法字段，请修改后再保存。",
        errors: [
          { field: "llm_post_edit.base_url", message: "大模型 Base URL 必须以 http:// 或 https:// 开头。" },
          { field: "llm_post_edit.api_key", message: "启用大模型润色时必须填写 API Key。" },
          { field: "llm_post_edit.user_prompt_template", message: "User Prompt 模板必须包含 {text}。" },
        ],
      },
      t,
    );

    expect(localized.message).toBe(t("validationFailed"));
    expect(localized.errors).toEqual([
      { field: "llm_post_edit.base_url", message: t("validationHttpUrlScheme") },
      { field: "llm_post_edit.api_key", message: t("validationLlmApiKeyRequired") },
      { field: "llm_post_edit.user_prompt_template", message: t("validationLlmPromptTemplateText") },
    ]);
  });
});
