use crate::{
    app_log,
    llm_endpoint::{chat_completions_endpoint, models_endpoint},
    llm_request_adapter::{remove_thinking_controls, should_retry_without_unsupported_thinking},
};
use serde_json::{json, Value};
use std::time::Duration;

pub struct ChatJsonResult {
    pub value: Value,
    pub retried_without_thinking: bool,
}

pub fn build_client(timeout: Duration) -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder().timeout(timeout).build()
}

pub fn base_chat_body(model: &str, system_prompt: &str, user_prompt: &str) -> Value {
    json!({
        "model": model,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": user_prompt}
        ]
    })
}

pub fn multimodal_chat_body(
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    image_data_url: &str,
) -> Value {
    json!({
        "model": model,
        "messages": [
            {"role": "system", "content": system_prompt},
            {
                "role": "user",
                "content": [
                    {"type": "text", "text": user_prompt},
                    {"type": "image_url", "image_url": {"url": image_data_url}}
                ]
            }
        ]
    })
}

/// 请求 OpenAI 兼容 `/models` 接口，用于读取服务商声明的模型思考能力。
pub async fn fetch_models_payload(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
) -> Result<Value, String> {
    let response = client
        .get(models_endpoint(base_url))
        .bearer_auth(api_key)
        .send()
        .await
        .map_err(|err| format!("请求模型列表失败: {}", err))?;
    if !response.status().is_success() {
        return Err(format!("模型列表返回状态码: {}", response.status()));
    }
    let value: Value = response
        .json()
        .await
        .map_err(|err| format!("解析模型列表响应失败: {}", err))?;
    if value.get("error").is_some() {
        return Err("模型列表响应包含错误".to_string());
    }
    Ok(value)
}

pub async fn send_chat_with_thinking_fallback(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    body: &Value,
    parse_error_context: &str,
) -> Result<ChatJsonResult, String> {
    match send_chat_and_parse(client, base_url, api_key, body, parse_error_context).await {
        Ok(value) => Ok(ChatJsonResult {
            value,
            retried_without_thinking: false,
        }),
        Err(err) if should_retry_without_unsupported_thinking(base_url, body, &err) => {
            app_log::info(
                "LLM provider rejected disabled thinking controls, retrying without them",
            );
            let mut retry_body = body.clone();
            remove_thinking_controls(&mut retry_body);
            let value =
                send_chat_and_parse(client, base_url, api_key, &retry_body, parse_error_context)
                    .await?;
            Ok(ChatJsonResult {
                value,
                retried_without_thinking: true,
            })
        }
        Err(err) => Err(err),
    }
}

/// 严格按请求体发送对话请求，不剥离思考参数，用于验证用户手选策略。
pub async fn send_chat_without_thinking_fallback(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    body: &Value,
    parse_error_context: &str,
) -> Result<Value, String> {
    send_chat_and_parse(client, base_url, api_key, body, parse_error_context).await
}

async fn send_chat_and_parse(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    body: &Value,
    parse_error_context: &str,
) -> Result<Value, String> {
    let response = send_chat_request(client, base_url, api_key, body).await?;
    parse_chat_response(response, parse_error_context).await
}

pub fn extract_message_content(value: &Value) -> String {
    extract_message_string_field(value, "content")
}

pub fn extract_reasoning_content(value: &Value) -> String {
    let legacy = extract_message_string_field(value, "reasoning_content");
    if legacy.is_empty() {
        extract_message_string_field(value, "reasoning")
    } else {
        legacy
    }
}

/// 判断响应是否包含可见思考文本或非零推理 token 用量（兼容隐藏思考内容的网关）。
pub fn response_used_reasoning(value: &Value) -> bool {
    if !extract_reasoning_content(value).trim().is_empty() {
        return true;
    }
    let Some(usage) = value.get("usage") else {
        return false;
    };
    let completion_reasoning = usage
        .get("completion_tokens_details")
        .and_then(|details| details.get("reasoning_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output_reasoning = usage
        .get("output_tokens_details")
        .and_then(|details| details.get("reasoning_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let direct_reasoning = usage
        .get("reasoning_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    completion_reasoning > 0 || output_reasoning > 0 || direct_reasoning > 0
}

pub fn response_was_truncated(value: &Value) -> bool {
    value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("finish_reason"))
        .and_then(Value::as_str)
        .is_some_and(|reason| matches!(reason, "length" | "max_tokens"))
}

fn extract_message_string_field(value: &Value, field: &str) -> String {
    let Some(field_value) = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get(field))
    else {
        return String::new();
    };
    extract_text_from_value(field_value)
}

fn extract_text_from_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(parts) => {
            let mut combined = String::new();
            for part in parts {
                match part {
                    Value::String(text) => combined.push_str(text),
                    Value::Object(map) => {
                        let part_type = map.get("type").and_then(Value::as_str);
                        if part_type.is_none() || matches!(part_type, Some("text" | "output_text"))
                        {
                            if let Some(text) = map.get("text").and_then(Value::as_str) {
                                combined.push_str(text);
                            }
                        }
                    }
                    _ => {}
                }
            }
            combined
        }
        _ => String::new(),
    }
}

async fn send_chat_request(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    body: &Value,
) -> Result<reqwest::Response, String> {
    client
        .post(chat_completions_endpoint(base_url))
        .bearer_auth(api_key)
        .json(body)
        .send()
        .await
        .map_err(|err| format!("调用 LLM 失败: {}", err))
}

async fn parse_chat_response(
    response: reqwest::Response,
    parse_error_context: &str,
) -> Result<Value, String> {
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("LLM 返回状态码: {}; {}", status, body));
    }
    let value: Value = response
        .json()
        .await
        .map_err(|err| format!("{}: {}", parse_error_context, err))?;
    if let Some(error) = value.get("error") {
        return Err(format!("LLM 返回错误: {}", error));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::{
        base_chat_body, extract_message_content, extract_reasoning_content, multimodal_chat_body,
        response_used_reasoning, response_was_truncated,
    };
    use serde_json::json;

    #[test]
    fn extracts_content_and_reasoning_from_first_choice() {
        let value = json!({
            "choices": [{
                "message": {
                    "content": "final text",
                    "reasoning_content": "private reasoning"
                }
            }]
        });

        assert_eq!(extract_message_content(&value), "final text");
        assert_eq!(extract_reasoning_content(&value), "private reasoning");
    }

    #[test]
    fn extracts_openrouter_reasoning_field() {
        let value = json!({
            "choices": [{
                "message": {
                    "content": "",
                    "reasoning": "gateway reasoning"
                }
            }]
        });

        assert_eq!(extract_reasoning_content(&value), "gateway reasoning");
    }

    #[test]
    fn detects_token_limit_truncation_only() {
        assert!(response_was_truncated(&json!({
            "choices": [{"finish_reason": "length"}]
        })));
        assert!(response_was_truncated(&json!({
            "choices": [{"finish_reason": "max_tokens"}]
        })));
        assert!(!response_was_truncated(&json!({
            "choices": [{"finish_reason": "stop"}]
        })));
    }

    #[test]
    fn builds_openai_compatible_message_body() {
        let body = base_chat_body("test-model", "system prompt", "user prompt");

        assert_eq!(body["model"], "test-model");
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][0]["content"], "system prompt");
        assert_eq!(body["messages"][1]["role"], "user");
        assert_eq!(body["messages"][1]["content"], "user prompt");
    }

    #[test]
    fn builds_openai_compatible_multimodal_message_body() {
        let body = multimodal_chat_body(
            "vision-model",
            "system prompt",
            "user prompt",
            "data:image/jpeg;base64,AAAA",
        );

        assert_eq!(body["model"], "vision-model");
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][0]["content"], "system prompt");
        assert_eq!(body["messages"][1]["role"], "user");
        assert_eq!(body["messages"][1]["content"][0]["type"], "text");
        assert_eq!(body["messages"][1]["content"][0]["text"], "user prompt");
        assert_eq!(body["messages"][1]["content"][1]["type"], "image_url");
        assert_eq!(
            body["messages"][1]["content"][1]["image_url"]["url"],
            "data:image/jpeg;base64,AAAA"
        );
    }

    #[test]
    fn detects_reasoning_from_text_or_usage_tokens() {
        assert!(response_used_reasoning(&json!({
            "choices": [{"message": {"reasoning_content": "thinking"}}]
        })));
        assert!(response_used_reasoning(&json!({
            "choices": [{"message": {"content": ""}}],
            "usage": {
                "completion_tokens_details": {
                    "reasoning_tokens": 253
                }
            }
        })));
        assert!(response_used_reasoning(&json!({
            "choices": [{"message": {"content": ""}}],
            "usage": {
                "output_tokens_details": {
                    "reasoning_tokens": 64
                }
            }
        })));
        assert!(!response_used_reasoning(&json!({
            "choices": [{"message": {"content": "ok", "reasoning_content": "  "}}],
            "usage": {
                "completion_tokens_details": {
                    "reasoning_tokens": 0
                }
            }
        })));
    }

    #[test]
    fn extracts_multimodal_array_content_parts_and_skips_non_text_parts() {
        let value = json!({
            "choices": [{
                "message": {
                    "content": [
                        {"type": "thinking", "text": "hidden chain of thought"},
                        {"type": "text", "text": "第一段"},
                        {"type": "image_url", "image_url": {"url": "data:image/png;base64,AAA"}},
                        {"type": "output_text", "text": "第二段"},
                        {"text": "第三段"}
                    ]
                }
            }]
        });

        assert_eq!(extract_message_content(&value), "第一段第二段第三段");
    }
}
