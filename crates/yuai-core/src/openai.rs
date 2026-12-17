//! OpenAI Chat Completions 兼容协议：请求体构造、流式/非流式解析、错误分类。

use crate::error::{AppError, ErrorKind};
use crate::models::{ChatMessage, ProviderCaps};
use crate::redact::{redact, snippet};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Usage {
    #[serde(default)]
    pub prompt_tokens: Option<u64>,
    #[serde(default)]
    pub completion_tokens: Option<u64>,
    #[serde(default)]
    pub total_tokens: Option<u64>,
}

impl Usage {
    pub fn is_empty(&self) -> bool {
        self.prompt_tokens.is_none()
            && self.completion_tokens.is_none()
            && self.total_tokens.is_none()
    }
}

/// 按服务商能力构造请求体：未声明的能力不会出现在 JSON 中。
pub fn build_chat_body(
    model: &str,
    messages: &[ChatMessage],
    caps: &ProviderCaps,
    stream: bool,
) -> Value {
    let mut body = Map::new();
    body.insert("model".into(), json!(model));
    body.insert("messages".into(), json!(messages));
    if let Some(enabled) = caps.thinking {
        body.insert(
            "thinking".into(),
            json!({"type":if enabled {"enabled"}else{"disabled"}}),
        );
    }
    if let Some(last) = messages.last().filter(|_| !caps.vision_input.is_empty()) {
        if last.role == "user" {
            if let Some(item) = body
                .get_mut("messages")
                .and_then(Value::as_array_mut)
                .and_then(|items| items.last_mut())
            {
                let mut parts = vec![json!({"type":"text","text":last.content})];
                parts.extend(
                    caps.vision_input
                        .iter()
                        .map(|image| json!({"type":"image_url","image_url":{"url":image}})),
                );
                item["content"] = Value::Array(parts);
            }
        }
    }
    body.insert("stream".into(), json!(stream));
    if stream && caps.stream_usage {
        body.insert("stream_options".into(), json!({ "include_usage": true }));
    }
    if caps.temperature {
        if let Some(value) = caps.temperature_value {
            body.insert("temperature".into(), json!(value));
        }
    }
    if caps.max_tokens {
        if let Some(value) = caps.max_tokens_value {
            body.insert("max_tokens".into(), json!(value));
        }
    }
    Value::Object(body)
}

#[derive(Debug, Clone, PartialEq)]
pub enum StreamOutcome {
    Done,
    Chunk {
        content: String,
        reasoning: String,
        usage: Option<Usage>,
        finish_reason: Option<String>,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Completion {
    pub content: String,
    pub reasoning: String,
    pub usage: Option<Usage>,
    pub finish_reason: Option<String>,
}

fn text_from_delta(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| {
                let kind = part.get("type").and_then(Value::as_str).unwrap_or("text");
                if kind == "text" || kind == "output_text" {
                    part.get("text").and_then(Value::as_str).map(str::to_string)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

fn parse_usage(value: Option<&Value>) -> Option<Usage> {
    let value = value?.as_object()?;
    let usage = Usage {
        prompt_tokens: value.get("prompt_tokens").and_then(Value::as_u64),
        completion_tokens: value.get("completion_tokens").and_then(Value::as_u64),
        total_tokens: value.get("total_tokens").and_then(Value::as_u64),
    };
    if usage.is_empty() {
        None
    } else {
        Some(usage)
    }
}

fn finish_reason_of(choice: &Value) -> Option<String> {
    choice
        .get("finish_reason")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// 解析一条 SSE data 载荷。
pub fn parse_stream_data(data: &str, allow_reasoning: bool) -> Result<StreamOutcome, AppError> {
    let trimmed = data.trim();
    if trimmed.is_empty() {
        return Ok(StreamOutcome::Chunk {
            content: String::new(),
            reasoning: String::new(),
            usage: None,
            finish_reason: None,
        });
    }
    if trimmed == "[DONE]" {
        return Ok(StreamOutcome::Done);
    }
    let value: Value = serde_json::from_str(trimmed).map_err(|_| {
        AppError::new(ErrorKind::Server, "无法解析服务商返回的流式数据。")
            .hint("请确认 Base URL 指向 OpenAI Chat Completions 兼容接口；若持续出现，请查看「设置 → 服务商」的连接测试结果。")
    })?;

    if let Some(error) = value.get("error") {
        if !error.is_null() {
            return Err(classify_error_object(error));
        }
    }

    let mut content = String::new();
    let mut reasoning = String::new();
    let mut finish_reason = None;

    if let Some(choices) = value.get("choices").and_then(Value::as_array) {
        if let Some(choice) = choices.first() {
            finish_reason = finish_reason_of(choice);
            if let Some(delta) = choice.get("delta").or_else(|| choice.get("message")) {
                if let Some(part) = delta.get("content") {
                    content = text_from_delta(part);
                }
                if allow_reasoning {
                    for key in ["reasoning_content", "reasoning"] {
                        if let Some(part) = delta.get(key) {
                            let text = text_from_delta(part);
                            if !text.is_empty() {
                                reasoning.push_str(&text);
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    let usage = parse_usage(value.get("usage"));
    Ok(StreamOutcome::Chunk {
        content,
        reasoning,
        usage,
        finish_reason,
    })
}

/// 解析非流式响应正文。
pub fn parse_completion_body(body: &str, allow_reasoning: bool) -> Result<Completion, AppError> {
    let value: Value = serde_json::from_str(body).map_err(|_| {
        AppError::new(ErrorKind::Server, "服务商返回的不是有效的 JSON。")
            .hint("请检查 Base URL 是否正确，或该接口是否兼容 OpenAI Chat Completions。")
    })?;
    if let Some(error) = value.get("error") {
        if !error.is_null() {
            return Err(classify_error_object(error));
        }
    }
    let choice = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .ok_or_else(|| {
            AppError::new(ErrorKind::Server, "服务商响应中没有 choices 字段。")
                .hint("请确认该模型支持 Chat Completions 接口。")
        })?;
    let message = choice.get("message").cloned().unwrap_or(Value::Null);
    let content = message
        .get("content")
        .map(text_from_delta)
        .unwrap_or_default();
    let mut reasoning = String::new();
    if allow_reasoning {
        for key in ["reasoning_content", "reasoning"] {
            if let Some(part) = message.get(key) {
                reasoning = text_from_delta(part);
                if !reasoning.is_empty() {
                    break;
                }
            }
        }
    }
    Ok(Completion {
        content,
        reasoning,
        usage: parse_usage(value.get("usage")),
        finish_reason: finish_reason_of(choice),
    })
}

/// 解析 `/models` 响应，兼容 `{data:[{id}]}`、`{models:[{id|name}]}` 与纯数组。
pub fn parse_models(body: &str) -> Result<Vec<String>, AppError> {
    let value: Value = serde_json::from_str(body).map_err(|_| {
        AppError::new(ErrorKind::Server, "模型列表返回的不是有效的 JSON。")
            .hint("模型列表接口可能不可用，你仍然可以直接手动填写模型 ID。")
    })?;
    let array = if let Some(items) = value.as_array() {
        items.clone()
    } else if let Some(items) = value.get("data").and_then(Value::as_array) {
        items.clone()
    } else if let Some(items) = value.get("models").and_then(Value::as_array) {
        items.clone()
    } else {
        return Err(AppError::new(ErrorKind::Server, "模型列表格式无法识别。")
            .hint("你可以跳过刷新，直接手动填写模型 ID。"));
    };
    let mut ids: Vec<String> = array
        .iter()
        .filter_map(|item| {
            item.as_str()
                .map(str::to_string)
                .or_else(|| item.get("id").and_then(Value::as_str).map(str::to_string))
                .or_else(|| item.get("name").and_then(Value::as_str).map(str::to_string))
        })
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

fn error_fields(error: &Value) -> (String, String) {
    if let Some(text) = error.as_str() {
        return (String::new(), text.to_string());
    }
    let code = error
        .get("code")
        .map(|c| {
            c.as_str()
                .map(str::to_string)
                .unwrap_or_else(|| c.to_string())
        })
        .unwrap_or_default();
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("服务商返回了未说明的错误")
        .to_string();
    (code, message)
}

fn classify_error_object(error: &Value) -> AppError {
    let (code, message) = error_fields(error);
    let combined = format!("{code} {message}").to_lowercase();
    if contains_any(
        &combined,
        &[
            "context_length",
            "context length",
            "maximum context",
            "too many tokens",
            "reduce the length",
            "max_tokens",
        ],
    ) {
        return AppError::new(ErrorKind::ContextTooLong, "上下文超出模型限制。")
            .hint("请缩短当前消息、在「设置 → 对话」中减少携带的历史轮数，或新建一个空白对话。");
    }
    if contains_any(
        &combined,
        &[
            "model_not_found",
            "model not found",
            "does not exist",
            "unknown model",
            "invalid model",
            "no such model",
        ],
    ) {
        return AppError::new(ErrorKind::ModelUnsupported, "服务商不支持所选模型。")
            .hint("请在顶部模型下拉中刷新列表，或到「设置 → 服务商」核对模型 ID。");
    }
    if contains_any(
        &combined,
        &["insufficient", "quota", "balance", "余额", "billing"],
    ) {
        return AppError::new(ErrorKind::Balance, "账户余额不足或额度已用尽。")
            .hint("请到服务商控制台充值或调整配额后重试。");
    }
    if contains_any(&combined, &["rate limit", "too many requests", "429"]) {
        return AppError::new(ErrorKind::RateLimit, "请求过于频繁或已达到速率限制。")
            .hint("稍等片刻后重试；如持续出现，请检查服务商套餐配额。")
            .retryable(true);
    }
    if contains_any(
        &combined,
        &[
            "invalid api key",
            "incorrect api key",
            "unauthorized",
            "authentication",
        ],
    ) {
        return AppError::new(ErrorKind::Auth, "密钥无效或没有权限。")
            .hint("请到「设置 → 服务商」重新录入 API Key。");
    }
    AppError::new(
        ErrorKind::Server,
        format!("服务商返回错误：{}", snippet(&message, 240)),
    )
    .hint("请稍后重试；若持续出现，请检查服务商状态页或模型 ID。")
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

/// 把 HTTP 错误响应映射为可操作的分类错误；返回文本已脱敏。
pub fn classify_http_error(status: u16, body: &str, secrets: &[&str]) -> AppError {
    let safe_body = redact(&snippet(body, 600), secrets);
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let (code, message) = parsed
        .as_ref()
        .and_then(|value| {
            value
                .get("error")
                .or_else(|| value.get("message").map(|_| value))
        })
        .map(error_fields)
        .unwrap_or_else(|| (String::new(), safe_body.clone()));
    let combined = format!("{code} {message}").to_lowercase();
    let detail = if message.trim().is_empty() {
        safe_body.clone()
    } else {
        redact(&snippet(&message, 240), secrets)
    };

    match status {
        401 | 403 => AppError::new(
            ErrorKind::Auth,
            format!("密钥无效或没有访问权限（HTTP {status}）。"),
        )
        .hint("请到「设置 → 服务商」重新录入 API Key，并确认该密钥有权限访问所选模型。")
        .status(status),
        402 => AppError::new(ErrorKind::Balance, "账户余额不足或额度已用尽（HTTP 402）。")
            .hint("请到服务商控制台充值后重试。")
            .status(status),
        429 => AppError::new(
            ErrorKind::RateLimit,
            "请求过于频繁或已达到速率限制（HTTP 429）。",
        )
        .hint("稍等片刻后重试；如持续出现，请检查服务商套餐配额。")
        .retryable(true)
        .status(status),
        408 => AppError::new(ErrorKind::Timeout, "服务商处理超时（HTTP 408）。")
            .hint("请稍后重试，或缩短本次消息。")
            .retryable(true)
            .status(status),
        400 | 422 => {
            if contains_any(
                &combined,
                &[
                    "context_length",
                    "context length",
                    "maximum context",
                    "too many tokens",
                    "reduce the length",
                    "maximum context length",
                ],
            ) {
                AppError::new(
                    ErrorKind::ContextTooLong,
                    "上下文超出模型限制（HTTP 400）。",
                )
                .hint("请缩短当前消息、在「设置 → 对话」中减少携带的历史轮数，或新建一个空白对话。")
                .status(status)
            } else if contains_any(
                &combined,
                &[
                    "model_not_found",
                    "model not found",
                    "does not exist",
                    "unknown model",
                    "invalid model",
                    "no such model",
                    "model",
                ],
            ) {
                AppError::new(
                    ErrorKind::ModelUnsupported,
                    "服务商不支持所选模型或模型 ID 有误。",
                )
                .hint("请到「设置 → 服务商」刷新模型列表，或核对模型 ID 是否与服务商一致。")
                .status(status)
            } else {
                AppError::new(
                    ErrorKind::Config,
                    format!("服务商拒绝了本次请求（HTTP {status}）：{detail}"),
                )
                .hint("请检查模型 ID、参数设置（如温度、最大输出 Token）是否被该服务商支持。")
                .status(status)
            }
        }
        404 => {
            if contains_any(&combined, &["model"]) {
                AppError::new(
                    ErrorKind::ModelUnsupported,
                    "服务商找不到该模型（HTTP 404）。",
                )
                .hint("请刷新模型列表或手动填写正确的模型 ID。")
                .status(status)
            } else {
                AppError::new(ErrorKind::Config, "接口地址不存在（HTTP 404）。")
                    .hint("请检查 Base URL 是否包含正确的路径前缀（例如 https://api.openai.com/v1）。")
                    .status(status)
            }
        }
        500..=599 => AppError::new(
            ErrorKind::Server,
            format!("服务商暂时异常（HTTP {status}）。"),
        )
        .hint("这通常是服务商侧故障，稍后重试即可；你的消息已保存在本地，不会自动重复请求。")
        .retryable(true)
        .status(status),
        _ => AppError::new(
            ErrorKind::Unknown,
            format!("请求失败（HTTP {status}）：{detail}"),
        )
        .hint("请稍后重试；若持续出现，请检查服务商状态或联系服务商。")
        .status(status),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Preset;

    fn caps(preset: Preset) -> ProviderCaps {
        ProviderCaps::for_preset(&preset)
    }

    #[test]
    fn multimodal_request() {
        let mut c = caps(Preset::Deepseek);
        c.thinking = Some(false);
        c.vision_input = vec!["data:image/png;base64,AAAA".to_string(); 2];
        for stream in [true, false] {
            let b = build_chat_body(
                "deepseek-flash",
                &[ChatMessage {
                    role: "user".into(),
                    content: "test".into(),
                }],
                &c,
                stream,
            );
            assert_eq!(b["messages"][0]["content"][2]["type"], "image_url");
            assert_eq!(b["thinking"]["type"], "disabled");
            assert_eq!(b["messages"][0]["content"][1]["type"], "image_url");
        }
    }
    #[test]
    fn body_omits_unsupported_parameters() {
        let mut custom = caps(Preset::Custom);
        custom.temperature_value = Some(0.7);
        custom.max_tokens_value = Some(512);
        let body = build_chat_body(
            "m",
            &[ChatMessage {
                role: "user".into(),
                content: "hi".into(),
            }],
            &custom,
            true,
        );
        assert!(body.get("temperature").is_none());
        assert!(body.get("max_tokens").is_none());
        assert!(body.get("stream_options").is_none());
        assert_eq!(body["stream"], json!(true));

        let mut deepseek = caps(Preset::Deepseek);
        deepseek.temperature_value = Some(0.7);
        deepseek.max_tokens_value = Some(512);
        let body = build_chat_body("deepseek-chat", &[], &deepseek, true);
        assert_eq!(body["temperature"], json!(0.7));
        assert_eq!(body["max_tokens"], json!(512));
        assert_eq!(body["stream_options"], json!({"include_usage": true}));

        let body = build_chat_body("deepseek-chat", &[], &deepseek, false);
        assert!(body.get("stream_options").is_none());
    }

    #[test]
    fn parses_stream_chunks() {
        let chunk = parse_stream_data(r#"{"choices":[{"delta":{"content":"你"}}]}"#, true).unwrap();
        assert_eq!(
            chunk,
            StreamOutcome::Chunk {
                content: "你".into(),
                reasoning: String::new(),
                usage: None,
                finish_reason: None
            }
        );

        let empty = parse_stream_data(r#"{"choices":[{"delta":{}}]}"#, true).unwrap();
        assert_eq!(
            empty,
            StreamOutcome::Chunk {
                content: String::new(),
                reasoning: String::new(),
                usage: None,
                finish_reason: None
            }
        );

        let done = parse_stream_data("[DONE]", true).unwrap();
        assert_eq!(done, StreamOutcome::Done);

        let usage = parse_stream_data(
            r#"{"choices":[],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}}"#,
            true,
        )
        .unwrap();
        match usage {
            StreamOutcome::Chunk { usage: Some(u), .. } => {
                assert_eq!(u.total_tokens, Some(15));
                assert_eq!(u.prompt_tokens, Some(10));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn reasoning_only_when_allowed() {
        let payload = r#"{"choices":[{"delta":{"content":"","reasoning_content":"先分析"}}]}"#;
        match parse_stream_data(payload, true).unwrap() {
            StreamOutcome::Chunk { reasoning, .. } => assert_eq!(reasoning, "先分析"),
            other => panic!("unexpected {other:?}"),
        }
        match parse_stream_data(payload, false).unwrap() {
            StreamOutcome::Chunk { reasoning, .. } => assert!(reasoning.is_empty()),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn classifies_http_errors() {
        assert_eq!(
            classify_http_error(
                401,
                r#"{"error":{"message":"Incorrect API key provided: sk-abcdef1234567890"}}"#,
                &[]
            )
            .kind,
            ErrorKind::Auth
        );
        assert_eq!(
            classify_http_error(402, "insufficient balance", &[]).kind,
            ErrorKind::Balance
        );
        assert_eq!(
            classify_http_error(429, "rate limit", &[]).kind,
            ErrorKind::RateLimit
        );
        assert_eq!(
            classify_http_error(500, "oops", &[]).kind,
            ErrorKind::Server
        );
        assert_eq!(
            classify_http_error(
                400,
                r#"{"error":{"message":"This model's maximum context length is 8192 tokens"}}"#,
                &[]
            )
            .kind,
            ErrorKind::ContextTooLong
        );
        assert_eq!(
            classify_http_error(
                400,
                r#"{"error":{"code":"model_not_found","message":"The model does not exist"}}"#,
                &[]
            )
            .kind,
            ErrorKind::ModelUnsupported
        );
        assert_eq!(
            classify_http_error(404, "not found", &[]).kind,
            ErrorKind::Config
        );
    }

    #[test]
    fn error_message_never_leaks_key() {
        let key = "sk-secret-1234567890abcdef";
        let err = classify_http_error(401, &format!("invalid key {key}"), &[key]);
        let text = format!("{} {:?}", err.message, err.hint);
        assert!(!text.contains("1234567890abcdef"));
    }

    #[test]
    fn parses_non_stream_completion() {
        let body = r#"{"choices":[{"message":{"content":"你好","reasoning_content":"思考"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":2,"total_tokens":5}}"#;
        let c = parse_completion_body(body, true).unwrap();
        assert_eq!(c.content, "你好");
        assert_eq!(c.reasoning, "思考");
        assert_eq!(c.usage.unwrap().total_tokens, Some(5));
        assert_eq!(c.finish_reason.as_deref(), Some("stop"));
    }

    #[test]
    fn parses_model_lists() {
        assert_eq!(
            parse_models(r#"{"data":[{"id":"b"},{"id":"a"},{"id":"a"}]}"#).unwrap(),
            vec!["a", "b"]
        );
        assert_eq!(
            parse_models(r#"{"models":[{"name":"m1"}]}"#).unwrap(),
            vec!["m1"]
        );
        assert_eq!(parse_models(r#"["x","y"]"#).unwrap(), vec!["x", "y"]);
        assert!(parse_models("not json").is_err());
    }
}
