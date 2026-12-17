//! HTTP 网关：模型列表、流式对话、非流式对话。所有错误在这里完成分类与脱敏。

use crate::endpoint::Endpoint;
use crate::error::{AppError, ErrorKind};
use crate::models::ProviderCaps;
use crate::openai::{
    build_chat_body, classify_http_error, parse_completion_body, parse_models, Completion,
    StreamOutcome,
};
use crate::sse::{SseEvent, SseParser};
use bytes::Bytes;
use futures_util::StreamExt;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Client, Response};
use std::collections::VecDeque;
use std::pin::Pin;
use std::time::Duration;
use tokio::time::timeout;

const IDLE_TIMEOUT: Duration = Duration::from_secs(90);
const MAX_ERROR_BODY: usize = 16 * 1024;

async fn read_error_body(response: Response) -> String {
    match response.bytes().await {
        Ok(bytes) => {
            let slice = if bytes.len() > MAX_ERROR_BODY {
                &bytes[..MAX_ERROR_BODY]
            } else {
                &bytes[..]
            };
            String::from_utf8_lossy(slice).into_owned()
        }
        Err(_) => String::new(),
    }
}

async fn ensure_success(response: Response, api_key: &str) -> Result<Response, AppError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let code = status.as_u16();
    let body = read_error_body(response).await;
    Err(classify_http_error(code, &body, &[api_key]))
}

/// 拉取模型列表；不可用时返回分类错误，界面仍可手动填写模型 ID。
pub async fn fetch_models(
    client: &Client,
    endpoint: &Endpoint,
    api_key: &str,
) -> Result<Vec<String>, AppError> {
    let response = client
        .get(endpoint.models.clone())
        .header(AUTHORIZATION, format!("Bearer {api_key}"))
        .header(ACCEPT, "application/json")
        .timeout(Duration::from_secs(30))
        .send()
        .await?;
    let response = ensure_success(response, api_key).await?;
    let body = response.text().await?;
    parse_models(&body)
}

fn chat_request(
    client: &Client,
    endpoint: &Endpoint,
    api_key: &str,
    body: &serde_json::Value,
    stream: bool,
) -> reqwest::RequestBuilder {
    client
        .post(endpoint.chat.clone())
        .header(AUTHORIZATION, format!("Bearer {api_key}"))
        .header(CONTENT_TYPE, "application/json")
        .header(
            ACCEPT,
            if stream {
                "text/event-stream"
            } else {
                "application/json"
            },
        )
        .json(body)
}

/// 非流式对话。
pub async fn chat_once(
    client: &Client,
    endpoint: &Endpoint,
    api_key: &str,
    model: &str,
    messages: &[crate::models::ChatMessage],
    caps: &ProviderCaps,
    allow_reasoning: bool,
) -> Result<Completion, AppError> {
    let body = build_chat_body(model, messages, caps, false);
    let response = chat_request(client, endpoint, api_key, &body, false)
        .timeout(Duration::from_secs(240))
        .send()
        .await?;
    let response = ensure_success(response, api_key).await?;
    let text = response.text().await?;
    parse_completion_body(&text, allow_reasoning)
}

pub struct ChatStream {
    stream: Pin<Box<dyn futures_util::Stream<Item = reqwest::Result<Bytes>> + Send>>,
    parser: SseParser,
    queue: VecDeque<SseEvent>,
    eof: bool,
}

impl ChatStream {
    /// 取下一条 SSE 事件；返回 None 表示流正常结束。
    pub async fn next_event(&mut self) -> Result<Option<SseEvent>, AppError> {
        loop {
            if let Some(event) = self.queue.pop_front() {
                return Ok(Some(event));
            }
            if self.eof {
                return Ok(None);
            }
            match timeout(IDLE_TIMEOUT, self.stream.next()).await {
                Err(_) => {
                    return Err(AppError::new(
                        ErrorKind::Timeout,
                        "流式响应中断：超过 90 秒没有收到新数据。",
                    )
                    .hint("可能是网络抖动或服务商繁忙，已保留已生成的内容，可手动重试。")
                    .retryable(true));
                }
                Ok(None) => {
                    self.eof = true;
                    let rest = self.parser.finish();
                    self.queue.extend(rest);
                }
                Ok(Some(Err(err))) => {
                    return Err(AppError::from(err));
                }
                Ok(Some(Ok(bytes))) => {
                    let events = self.parser.push(&bytes)?;
                    self.queue.extend(events);
                }
            }
        }
    }
}

/// 发起流式对话，返回逐事件读取器。
pub async fn open_chat_stream(
    client: &Client,
    endpoint: &Endpoint,
    api_key: &str,
    model: &str,
    messages: &[crate::models::ChatMessage],
    caps: &ProviderCaps,
) -> Result<ChatStream, AppError> {
    let body = build_chat_body(model, messages, caps, true);
    let response = chat_request(client, endpoint, api_key, &body, true)
        .timeout(Duration::from_secs(240))
        .send()
        .await?;
    let response = ensure_success(response, api_key).await?;
    let stream = response.bytes_stream().boxed();
    Ok(ChatStream {
        stream,
        parser: SseParser::new(),
        queue: VecDeque::new(),
        eof: false,
    })
}

/// 把一个 SSE 事件翻译成增量结果（供流式循环使用）。
pub fn decode_event(event: &SseEvent, allow_reasoning: bool) -> Result<StreamOutcome, AppError> {
    crate::openai::parse_stream_data(&event.data, allow_reasoning)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_event_reads_data_only() {
        let event = SseEvent {
            event: Some("message".into()),
            data: r#"{"choices":[{"delta":{"content":"hi"}}]}"#.into(),
        };
        match decode_event(&event, false).unwrap() {
            StreamOutcome::Chunk { content, .. } => assert_eq!(content, "hi"),
            other => panic!("unexpected {other:?}"),
        }
    }
}
