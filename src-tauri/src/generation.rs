//! 流式 / 非流式生成任务：绑定请求 ID 与会话，支持取消、定期落盘、迟到事件丢弃。

use crate::state::AppState;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;
use yuai_core::endpoint::Endpoint;
use yuai_core::error::{AppError, ErrorKind};
use yuai_core::gateway;
use yuai_core::models::*;
use yuai_core::openai::{StreamOutcome, Usage};
use yuai_core::proxy::{host_of, ProxyConfig};
use yuai_core::redact::redact;

pub const CHAT_EVENT: &str = "yuai://chat";

pub struct Job {
    pub request_id: String,
    pub conversation_id: String,
    pub message_id: String,
    pub version_id: String,
    pub model_id: String,
    pub endpoint: Endpoint,
    pub api_key: String,
    pub caps: ProviderCaps,
    pub messages: Vec<ChatMessage>,
    pub stream: bool,
    pub allow_reasoning: bool,
    pub token: CancellationToken,
}

struct Outcome {
    content: String,
    reasoning: String,
    status: String,
    usage: Option<Usage>,
    error_kind: Option<String>,
    error_message: Option<String>,
    error_hint: Option<String>,
}

fn complete_outcome(content: String, reasoning: String, usage: Option<Usage>) -> Outcome {
    Outcome {
        content,
        reasoning,
        status: STATUS_COMPLETE.to_string(),
        usage,
        error_kind: None,
        error_message: None,
        error_hint: None,
    }
}

fn stopped_outcome(content: String, reasoning: String, usage: Option<Usage>) -> Outcome {
    Outcome {
        content,
        reasoning,
        status: STATUS_STOPPED.to_string(),
        usage,
        error_kind: None,
        error_message: None,
        error_hint: None,
    }
}

fn error_outcome(
    content: String,
    reasoning: String,
    usage: Option<Usage>,
    err: AppError,
) -> Outcome {
    Outcome {
        content,
        reasoning,
        status: STATUS_ERROR.to_string(),
        usage,
        error_kind: Some(err.kind.code().to_string()),
        error_message: Some(err.message),
        error_hint: err.hint,
    }
}

fn empty_reply_outcome(content: String, reasoning: String, usage: Option<Usage>) -> Outcome {
    Outcome {
        content,
        reasoning,
        status: STATUS_ERROR.to_string(),
        usage,
        error_kind: Some(ErrorKind::Server.code().to_string()),
        error_message: Some("服务商返回了空回复。".to_string()),
        error_hint: Some("请重试，或确认所选模型支持 Chat Completions 对话接口。".to_string()),
    }
}

pub fn spawn(app: AppHandle, state: Arc<AppState>, job: Job) {
    tauri::async_runtime::spawn(async move {
        run(app, state, job).await;
    });
}

async fn run(app: AppHandle, state: Arc<AppState>, job: Job) {
    let proxy = {
        match state.lock_store() {
            Ok(store) => crate::state::read_proxy(&store, state.creds.as_ref()),
            Err(err) => Err(err),
        }
    };
    let client = match proxy
        .and_then(|cfg: ProxyConfig| state.client_for(&cfg, &host_of(&job.endpoint.base)))
    {
        Ok(client) => client,
        Err(err) => {
            finalize(
                &app,
                &state,
                job,
                error_outcome(String::new(), String::new(), None, err),
            );
            return;
        }
    };

    let outcome = if job.stream {
        run_stream(&app, &state, &job, &client).await
    } else {
        run_nonstream(&job, &client).await
    };
    finalize(&app, &state, job, outcome);
}

async fn run_stream(
    app: &AppHandle,
    state: &Arc<AppState>,
    job: &Job,
    client: &reqwest::Client,
) -> Outcome {
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut usage: Option<Usage> = None;
    let mut finish_reason: Option<String> = None;

    if job.token.is_cancelled() {
        return stopped_outcome(content, reasoning, usage);
    }

    let opening = gateway::open_chat_stream(
        client,
        &job.endpoint,
        &job.api_key,
        &job.model_id,
        &job.messages,
        &job.caps,
    );
    let opened = tokio::select! {
        biased;
        _ = job.token.cancelled() => return stopped_outcome(content, reasoning, usage),
        response = opening => response,
    };
    let mut stream = match opened {
        Ok(stream) => stream,
        Err(err) => return error_outcome(content, reasoning, usage, err),
    };

    let mut last_flush = Instant::now();
    let status: &str;
    loop {
        tokio::select! {
            biased;
            _ = job.token.cancelled() => {
                status = STATUS_STOPPED;
                break;
            }
            next = stream.next_event() => {
                match next {
                    Ok(Some(event)) => {
                        match gateway::decode_event(&event, job.allow_reasoning) {
                            Ok(StreamOutcome::Done) => {
                                status = STATUS_COMPLETE;
                                break;
                            }
                            Ok(StreamOutcome::Chunk { content: delta_content, reasoning: delta_reasoning, usage: delta_usage, finish_reason: delta_finish }) => {
                                if delta_usage.is_some() {
                                    usage = delta_usage;
                                }
                                if delta_finish.is_some() {
                                    finish_reason = delta_finish;
                                }
                                if !delta_content.is_empty() || !delta_reasoning.is_empty() {
                                    content.push_str(&delta_content);
                                    reasoning.push_str(&delta_reasoning);
                                    emit(app, &ChatEvent::Delta {
                                        request_id: job.request_id.clone(),
                                        conversation_id: job.conversation_id.clone(),
                                        message_id: job.message_id.clone(),
                                        version_id: job.version_id.clone(),
                                        content_delta: delta_content,
                                        reasoning_delta: delta_reasoning,
                                    });
                                    if last_flush.elapsed() >= Duration::from_millis(400) {
                                        flush(state, job, &content, &reasoning);
                                        last_flush = Instant::now();
                                    }
                                }
                            }
                            Err(err) => return error_outcome(content, reasoning, usage, err),
                        }
                    }
                    Ok(None) => {
                        status = if finish_reason.is_some() { STATUS_COMPLETE } else { STATUS_INTERRUPTED };
                        break;
                    }
                    Err(err) => return error_outcome(content, reasoning, usage, err),
                }
            }
        }
    }

    match status {
        STATUS_STOPPED => {
            flush(state, job, &content, &reasoning);
            stopped_outcome(content, reasoning, usage)
        }
        STATUS_COMPLETE => {
            if content.is_empty() && reasoning.is_empty() {
                return empty_reply_outcome(content, reasoning, usage);
            }
            complete_outcome(content, reasoning, usage)
        }
        _ => {
            if content.is_empty() && reasoning.is_empty() {
                let err = AppError::new(
                    ErrorKind::Network,
                    "连接在生成完成前中断，没有收到任何内容。",
                )
                .hint("请检查网络后手动重试；YuAI 不会自动重复请求，避免重复计费。")
                .retryable(true);
                return error_outcome(content, reasoning, usage, err);
            }
            flush(state, job, &content, &reasoning);
            Outcome {
                content,
                reasoning,
                status: STATUS_INTERRUPTED.to_string(),
                usage,
                error_kind: Some("interrupted".to_string()),
                error_message: Some("连接在生成完成前中断，已保留已生成的内容。".to_string()),
                error_hint: Some("可手动点击「重试」重新生成；YuAI 不会自动重复请求。".to_string()),
            }
        }
    }
}

async fn run_nonstream(job: &Job, client: &reqwest::Client) -> Outcome {
    if job.token.is_cancelled() {
        return stopped_outcome(String::new(), String::new(), None);
    }
    let request = gateway::chat_once(
        client,
        &job.endpoint,
        &job.api_key,
        &job.model_id,
        &job.messages,
        &job.caps,
        job.allow_reasoning,
    );
    let result = tokio::select! {
        biased;
        _ = job.token.cancelled() => None,
        res = request => Some(res),
    };
    match result {
        None => stopped_outcome(String::new(), String::new(), None),
        Some(Ok(completion)) => {
            if completion.content.is_empty() && completion.reasoning.is_empty() {
                empty_reply_outcome(String::new(), String::new(), completion.usage)
            } else {
                complete_outcome(completion.content, completion.reasoning, completion.usage)
            }
        }
        Some(Err(err)) => error_outcome(String::new(), String::new(), None, err),
    }
}

fn emit(app: &AppHandle, event: &ChatEvent) {
    let _ = app.emit(CHAT_EVENT, event);
}

fn flush(state: &Arc<AppState>, job: &Job, content: &str, reasoning: &str) {
    if let Ok(store) = state.chat_store(&job.conversation_id) {
        let _ = store.update_version_progress(
            &job.version_id,
            content,
            if reasoning.is_empty() {
                None
            } else {
                Some(reasoning)
            },
        );
    }
}

fn finalize(app: &AppHandle, state: &Arc<AppState>, job: Job, outcome: Outcome) {
    let key = job.api_key.clone();
    let secret_refs: [&str; 1] = [key.as_str()];
    let (prompt, completion, total, reported) = match &outcome.usage {
        Some(usage) => (
            usage.prompt_tokens,
            usage.completion_tokens,
            usage.total_tokens,
            true,
        ),
        None => (None, None, None, false),
    };
    let fin = VersionFinal {
        content: outcome.content.clone(),
        reasoning: if outcome.reasoning.is_empty() {
            None
        } else {
            Some(outcome.reasoning.clone())
        },
        status: outcome.status.clone(),
        prompt_tokens: prompt,
        completion_tokens: completion,
        total_tokens: total,
        usage_reported: reported,
        error_kind: outcome.error_kind.clone(),
        error_message: outcome
            .error_message
            .as_ref()
            .map(|text| redact(text, &secret_refs)),
        error_hint: outcome
            .error_hint
            .as_ref()
            .map(|text| redact(text, &secret_refs)),
    };

    let saved = (|| -> Result<(MessageVersion, Conversation), AppError> {
        let mut store = state.chat_store(&job.conversation_id)?;
        let version = store.finalize_version(&job.version_id, &fin)?;
        store.touch_conversation(&job.conversation_id)?;
        let conversation = store.get_conversation(&job.conversation_id)?;
        Ok((version, conversation))
    })();

    if let Ok(mut active) = state.active.lock() {
        active.remove(&job.request_id);
    }

    let (version, conversation) = match saved {
        Ok(pair) => pair,
        Err(_) => {
            // 极端情况下（磁盘不可写）仍要让界面退出生成状态
            let fallback = MessageVersion {
                id: job.version_id.clone(),
                message_id: job.message_id.clone(),
                seq: 1,
                content: outcome.content.clone(),
                reasoning: if outcome.reasoning.is_empty() {
                    None
                } else {
                    Some(outcome.reasoning.clone())
                },
                status: STATUS_ERROR.to_string(),
                model_id: Some(job.model_id.clone()),
                provider_id: None,
                provider_name: None,
                prompt_tokens: prompt,
                completion_tokens: completion,
                total_tokens: total,
                usage_reported: reported,
                price_input: None,
                price_output: None,
                price_currency: None,
                error_kind: Some(ErrorKind::Storage.code().to_string()),
                error_message: Some("无法把生成结果写入本地数据库。".to_string()),
                error_hint: Some(
                    "请检查磁盘空间与「设置 → 数据与隐私」中的存储位置权限。".to_string(),
                ),
                context_trimmed: 0,
                created_at: yuai_core::db::now_iso(),
            };
            let conversation = Conversation {
                id: job.conversation_id.clone(),
                title: String::new(),
                pinned: false,
                provider_id: None,
                model_id: None,
                system_prompt: String::new(),
                draft: String::new(),
                message_count: 0,
                created_at: yuai_core::db::now_iso(),
                updated_at: yuai_core::db::now_iso(),
            };
            (fallback, conversation)
        }
    };

    let event = if outcome.status == STATUS_ERROR {
        ChatEvent::Failed {
            request_id: job.request_id.clone(),
            conversation_id: job.conversation_id.clone(),
            message_id: job.message_id.clone(),
            version,
            conversation,
        }
    } else {
        ChatEvent::Done {
            request_id: job.request_id.clone(),
            conversation_id: job.conversation_id.clone(),
            message_id: job.message_id.clone(),
            version,
            conversation,
        }
    };
    emit(app, &event);
}
