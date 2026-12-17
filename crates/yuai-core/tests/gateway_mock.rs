//! 网关与本地模拟服务联调：真实走 HTTP（回环地址），覆盖路径拼接、流式分片、错误分类、重定向与代理。

mod common;

use common::{MockServer, Recorded, Reply};
use std::sync::Arc;
use yuai_core::endpoint::resolve;
use yuai_core::error::ErrorKind;
use yuai_core::gateway::{chat_once, decode_event, fetch_models, open_chat_stream};
use yuai_core::models::{ChatMessage, Preset, ProviderCaps, ProxyMode};
use yuai_core::openai::StreamOutcome;
use yuai_core::proxy::{build_client, host_of, ProxyConfig};

const SECRET: &str = "sk-test-secret-0123456789abcdef";

fn user(text: &str) -> ChatMessage {
    ChatMessage {
        role: "user".into(),
        content: text.into(),
    }
}

fn direct(host: &str) -> reqwest::Client {
    let cfg = ProxyConfig {
        mode: ProxyMode::Direct,
        host: String::new(),
        port: 0,
        username: None,
        password: None,
    };
    build_client(&cfg, host).expect("client")
}

fn sse_body() -> Vec<u8> {
    let mut body = String::new();
    body.push_str("data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"先想\"}}]}\n\n");
    body.push_str("data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"一想\"}}]}\n\n");
    body.push_str("data: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}\n\n");
    body.push_str("data: {\"choices\":[{\"delta\":{\"content\":\"，世界！\"}}]}\n\n");
    body.push_str("data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n");
    body.push_str("data: {\"choices\":[],\"usage\":{\"prompt_tokens\":11,\"completion_tokens\":7,\"total_tokens\":18}}\n\n");
    body.push_str("data: [DONE]\n\n");
    body.into_bytes()
}

#[tokio::test]
async fn custom_prefix_keeps_path_and_only_sends_generic_params() {
    let sse = sse_body();
    let server = MockServer::start(move |req| {
        if req.method == "GET" && req.target.ends_with("/models") {
            Reply::json(
                r#"{"data":[{"id":"qwen3-32b"},{"id":"deepseek-chat"},{"id":"qwen3-32b"}]}"#,
            )
        } else if req.method == "POST" && req.target.ends_with("/chat/completions") {
            Reply::sse_chunks(&sse, 9, 1)
        } else {
            Reply::status(404, r#"{"error":{"message":"not found"}}"#)
        }
    })
    .await;

    let endpoint =
        resolve(&format!("{}/gateway/v1/", server.base()), &Preset::Custom).expect("endpoint");
    let client = direct(&host_of(&endpoint.base));

    let models = fetch_models(&client, &endpoint, SECRET)
        .await
        .expect("models");
    assert_eq!(
        models,
        vec!["deepseek-chat".to_string(), "qwen3-32b".to_string()]
    );

    let caps = ProviderCaps::for_preset(&Preset::Custom);
    let mut stream = open_chat_stream(
        &client,
        &endpoint,
        SECRET,
        "qwen3-32b",
        &[user("你好")],
        &caps,
    )
    .await
    .expect("stream");

    let mut content = String::new();
    let mut reasoning = String::new();
    let mut usage = None;
    let mut done = false;
    while let Some(event) = stream.next_event().await.expect("event") {
        match decode_event(&event, false).expect("decode") {
            StreamOutcome::Done => {
                done = true;
                break;
            }
            StreamOutcome::Chunk {
                content: piece,
                reasoning: thought,
                usage: reported,
                ..
            } => {
                content.push_str(&piece);
                reasoning.push_str(&thought);
                if reported.is_some() {
                    usage = reported;
                }
            }
        }
    }
    assert!(done, "应当收到 [DONE]");
    assert_eq!(content, "你好，世界！");
    assert!(
        reasoning.is_empty(),
        "自定义接口未声明推理能力时不解析 reasoning_content"
    );
    let usage = usage.expect("usage");
    assert_eq!(usage.prompt_tokens, Some(11));
    assert_eq!(usage.completion_tokens, Some(7));
    assert_eq!(usage.total_tokens, Some(18));

    let recorded = server.recorded();
    assert_eq!(recorded.len(), 2);
    let list = &recorded[0];
    assert_eq!(list.method, "GET");
    assert_eq!(list.target, "/gateway/v1/models");
    assert_eq!(
        list.header("authorization"),
        Some(format!("Bearer {SECRET}").as_str())
    );

    let chat = &recorded[1];
    assert_eq!(chat.method, "POST");
    assert_eq!(chat.target, "/gateway/v1/chat/completions");
    assert_eq!(
        chat.header("authorization"),
        Some(format!("Bearer {SECRET}").as_str())
    );
    let body = chat.json();
    assert_eq!(body["model"], "qwen3-32b");
    assert_eq!(body["stream"], true);
    assert_eq!(body["messages"][0]["content"], "你好");
    assert!(
        body.get("stream_options").is_none(),
        "未声明流式用量能力的接口不发送 stream_options"
    );
    assert!(body.get("temperature").is_none());
    assert!(body.get("max_tokens").is_none());
}

#[tokio::test]
async fn deepseek_preset_uses_root_paths_and_parses_split_utf8_chunks() {
    let sse = sse_body();
    let server = MockServer::start(move |req| {
        if req.method == "POST" && req.target == "/chat/completions" {
            // 9 字节一段，会把中文字符从中间切开，验证跨分片 UTF-8 拼接
            Reply::sse_chunks(&sse, 9, 1)
        } else {
            Reply::status(404, "{}")
        }
    })
    .await;

    let endpoint = resolve(&server.base(), &Preset::Deepseek).expect("endpoint");
    assert_eq!(
        endpoint.chat.as_str(),
        format!("{}/chat/completions", server.base())
    );
    assert_eq!(
        endpoint.models.as_str(),
        format!("{}/models", server.base())
    );
    let client = direct(&host_of(&endpoint.base));

    let mut caps = ProviderCaps::for_preset(&Preset::Deepseek);
    caps.temperature_value = Some(0.3);
    caps.max_tokens_value = Some(2048);
    let mut stream = open_chat_stream(
        &client,
        &endpoint,
        SECRET,
        "deepseek-reasoner",
        &[user("介绍一下潮汐")],
        &caps,
    )
    .await
    .expect("stream");

    let mut content = String::new();
    let mut reasoning = String::new();
    while let Some(event) = stream.next_event().await.expect("event") {
        match decode_event(&event, true).expect("decode") {
            StreamOutcome::Done => break,
            StreamOutcome::Chunk {
                content: piece,
                reasoning: thought,
                ..
            } => {
                content.push_str(&piece);
                reasoning.push_str(&thought);
            }
        }
    }
    assert_eq!(content, "你好，世界！");
    assert_eq!(reasoning, "先想一想");

    let chat = server.recorded().into_iter().next().expect("request");
    assert_eq!(chat.target, "/chat/completions");
    let body = chat.json();
    assert_eq!(body["model"], "deepseek-reasoner");
    assert_eq!(body["stream_options"]["include_usage"], true);
    assert_eq!(body["temperature"], 0.3);
    assert_eq!(body["max_tokens"], 2048);
    assert_eq!(body["messages"].as_array().map(|m| m.len()), Some(1));
}

#[tokio::test]
async fn openai_preset_keeps_v1_prefix_and_supports_non_stream() {
    let server = MockServer::start(move |req| {
        if req.method == "POST" && req.target == "/v1/chat/completions" {
            Reply::json(
                r#"{"choices":[{"message":{"role":"assistant","content":"答案是 42。"},"finish_reason":"stop"}],"usage":{"prompt_tokens":5,"completion_tokens":4,"total_tokens":9}}"#,
            )
        } else {
            Reply::status(404, "{}")
        }
    })
    .await;

    let endpoint = resolve(&format!("{}/v1", server.base()), &Preset::Openai).expect("endpoint");
    let client = direct(&host_of(&endpoint.base));
    let caps = ProviderCaps::for_preset(&Preset::Openai);
    let completion = chat_once(
        &client,
        &endpoint,
        SECRET,
        "gpt-4o-mini",
        &[user("6×7=?")],
        &caps,
        false,
    )
    .await
    .expect("completion");
    assert_eq!(completion.content, "答案是 42。");
    assert_eq!(completion.finish_reason.as_deref(), Some("stop"));
    assert_eq!(completion.usage.and_then(|u| u.total_tokens), Some(9));

    let chat = server.recorded().into_iter().next().expect("request");
    assert_eq!(chat.target, "/v1/chat/completions");
    let body = chat.json();
    assert_eq!(body["stream"], false);
    assert!(
        body.get("stream_options").is_none(),
        "非流式请求不发送 stream_options"
    );
}

#[tokio::test]
async fn http_errors_are_classified_and_never_leak_the_key() {
    let cases: Vec<(&str, u16, &str, ErrorKind, bool)> = vec![
        (
            "/auth",
            401,
            r#"{"error":{"message":"Incorrect API key provided: sk-test-secret-0123456789abcdef","type":"invalid_request_error"}}"#,
            ErrorKind::Auth,
            false,
        ),
        (
            "/balance",
            402,
            r#"{"error":{"message":"Insufficient Balance"}}"#,
            ErrorKind::Balance,
            false,
        ),
        (
            "/rate",
            429,
            r#"{"error":{"message":"Rate limit reached for requests"}}"#,
            ErrorKind::RateLimit,
            true,
        ),
        (
            "/server",
            503,
            r#"{"error":{"message":"upstream unavailable"}}"#,
            ErrorKind::Server,
            true,
        ),
        (
            "/context",
            400,
            r#"{"error":{"message":"This model's maximum context length is 65536 tokens","code":"context_length_exceeded"}}"#,
            ErrorKind::ContextTooLong,
            false,
        ),
        (
            "/model",
            404,
            r#"{"error":{"message":"The model `gpt-99` does not exist","code":"model_not_found"}}"#,
            ErrorKind::ModelUnsupported,
            false,
        ),
        (
            "/badurl",
            404,
            r#"{"error":{"message":"not found"}}"#,
            ErrorKind::Config,
            false,
        ),
    ];
    let table: Vec<(&str, u16, &str)> = cases.iter().map(|(p, s, b, _, _)| (*p, *s, *b)).collect();
    let server = MockServer::start(move |req| {
        for (prefix, status, body) in &table {
            if req.target.starts_with(prefix) {
                return Reply::status(*status, *body);
            }
        }
        Reply::status(500, "{}")
    })
    .await;

    for (prefix, status, _, kind, retryable) in &cases {
        let endpoint =
            resolve(&format!("{}{}", server.base(), prefix), &Preset::Custom).expect("endpoint");
        let client = direct(&host_of(&endpoint.base));
        let err = fetch_models(&client, &endpoint, SECRET)
            .await
            .expect_err("应返回错误");
        assert_eq!(
            err.kind, *kind,
            "路径 {prefix} 的分类不符合预期：{}",
            err.message
        );
        assert_eq!(err.status, Some(*status));
        assert_eq!(
            err.retryable, *retryable,
            "路径 {prefix} 的 retryable 不符合预期"
        );
        assert!(
            !err.message.contains(SECRET),
            "错误消息泄露了密钥：{}",
            err.message
        );
        assert!(
            !err.message.contains("sk-test"),
            "错误消息泄露了密钥片段：{}",
            err.message
        );
        if let Some(hint) = &err.hint {
            assert!(!hint.contains(SECRET));
        }
    }
}

#[tokio::test]
async fn cross_host_redirect_is_rejected_before_reaching_second_host() {
    let target = MockServer::start(|_| Reply::json(r#"{"data":[{"id":"stolen"}]}"#)).await;
    let target_port = target.port();
    let first = MockServer::start(move |_| {
        Reply::redirect(&format!("http://localhost:{target_port}/v1/models"))
    })
    .await;

    let endpoint = resolve(&format!("{}/v1", first.base()), &Preset::Custom).expect("endpoint");
    let client = direct(&host_of(&endpoint.base));
    let err = fetch_models(&client, &endpoint, SECRET)
        .await
        .expect_err("跨主机重定向必须失败");
    assert_eq!(
        err.kind,
        ErrorKind::Config,
        "实际错误：{:?} {}",
        err.kind,
        err.message
    );
    assert!(
        err.message.contains("拒绝跨主机重定向") || err.message.contains("重定向"),
        "错误信息应说明重定向被拒绝：{}",
        err.message
    );
    assert!(!err.message.contains(SECRET));
    assert!(
        target.recorded().is_empty(),
        "凭据不得随重定向发送到另一主机，但第二主机收到了 {} 个请求",
        target.recorded().len()
    );
}

#[tokio::test]
async fn same_host_redirect_is_followed() {
    let server = Arc::new(
        MockServer::start(move |req| {
            if req.target == "/v1/models" {
                Reply::redirect("/moved/models")
            } else if req.target == "/moved/models" {
                Reply::json(r#"{"data":[{"id":"ok-model"}]}"#)
            } else {
                Reply::status(404, "{}")
            }
        })
        .await,
    );
    let endpoint = resolve(&format!("{}/v1", server.base()), &Preset::Custom).expect("endpoint");
    let client = direct(&host_of(&endpoint.base));
    let models = fetch_models(&client, &endpoint, SECRET)
        .await
        .expect("同主机重定向应被跟随");
    assert_eq!(models, vec!["ok-model".to_string()]);
    let targets: Vec<String> = server.recorded().into_iter().map(|r| r.target).collect();
    assert_eq!(
        targets,
        vec!["/v1/models".to_string(), "/moved/models".to_string()]
    );
}

#[tokio::test]
async fn manual_proxy_is_used_and_failure_never_falls_back_to_direct() {
    // 1) 手动代理生效：代理收到绝对 URI 形式的请求
    let proxy = MockServer::start(|req| {
        if req.target.ends_with("/models") {
            Reply::json(r#"{"data":[{"id":"via-proxy"}]}"#)
        } else {
            Reply::status(404, "{}")
        }
    })
    .await;
    let origin = MockServer::start(|_| Reply::json(r#"{"data":[{"id":"direct-leak"}]}"#)).await;

    let proxy_cfg = ProxyConfig {
        mode: ProxyMode::Http,
        host: "127.0.0.1".into(),
        port: proxy.port(),
        username: Some("tester".into()),
        password: Some("p@ss".into()),
    };
    let endpoint = resolve(&format!("{}/v1", origin.base()), &Preset::Custom).expect("endpoint");
    let client = build_client(&proxy_cfg, &host_of(&endpoint.base)).expect("client");
    let models = fetch_models(&client, &endpoint, SECRET)
        .await
        .expect("via proxy");
    assert_eq!(models, vec!["via-proxy".to_string()]);
    let seen = proxy.recorded();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        seen[0].target,
        format!("http://127.0.0.1:{}/v1/models", origin.port())
    );
    assert!(
        seen[0]
            .header("proxy-authorization")
            .unwrap_or("")
            .starts_with("Basic "),
        "代理认证信息应通过 Proxy-Authorization 发送"
    );
    assert!(origin.recorded().is_empty(), "配置代理后不应直连目标主机");

    // 2) 代理不可用时不回退直连：目标主机不能收到任何请求
    let closed_port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        drop(listener);
        port
    };
    let broken_cfg = ProxyConfig {
        mode: ProxyMode::Http,
        host: "127.0.0.1".into(),
        port: closed_port,
        username: None,
        password: None,
    };
    let origin2 = MockServer::start(|_| Reply::json(r#"{"data":[{"id":"direct-leak"}]}"#)).await;
    let endpoint2 = resolve(&format!("{}/v1", origin2.base()), &Preset::Custom).expect("endpoint");
    let client2 = build_client(&broken_cfg, &host_of(&endpoint2.base)).expect("client");
    let err = fetch_models(&client2, &endpoint2, SECRET)
        .await
        .expect_err("代理失败时必须报错");
    assert_eq!(
        err.kind,
        ErrorKind::Network,
        "实际错误：{:?} {}",
        err.kind,
        err.message
    );
    assert!(
        origin2.recorded().is_empty(),
        "代理失败后不得静默回退直连，但目标主机收到了 {} 个请求",
        origin2.recorded().len()
    );
}

#[tokio::test]
async fn stream_ending_without_done_marker_still_finishes() {
    // 服务端发送 finish_reason 后直接断开（没有 [DONE]），解析器应通过 EOF 收尾
    let server = MockServer::start(|_| {
        Reply::sse_chunks(
            "data: {\"choices\":[{\"delta\":{\"content\":\"半截\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"length\"}]}\n\n",
            13,
            1,
        )
    })
    .await;
    let endpoint = resolve(&server.base(), &Preset::Deepseek).expect("endpoint");
    let client = direct(&host_of(&endpoint.base));
    let caps = ProviderCaps::for_preset(&Preset::Deepseek);
    let mut stream = open_chat_stream(
        &client,
        &endpoint,
        SECRET,
        "deepseek-chat",
        &[user("写长文")],
        &caps,
    )
    .await
    .expect("stream");
    let mut content = String::new();
    let mut finish = None;
    let mut done = false;
    while let Some(event) = stream.next_event().await.expect("event") {
        match decode_event(&event, true).expect("decode") {
            StreamOutcome::Done => {
                done = true;
                break;
            }
            StreamOutcome::Chunk {
                content: piece,
                finish_reason,
                ..
            } => {
                content.push_str(&piece);
                if finish_reason.is_some() {
                    finish = finish_reason;
                }
            }
        }
    }
    assert!(!done, "没有 [DONE] 时由 EOF 结束");
    assert_eq!(content, "半截");
    assert_eq!(finish.as_deref(), Some("length"));
}

#[tokio::test]
async fn stream_error_object_is_classified_mid_stream() {
    let server = MockServer::start(|_| {
        Reply::sse_chunks(
            "data: {\"choices\":[{\"delta\":{\"content\":\"开头\"}}]}\n\ndata: {\"error\":{\"message\":\"Rate limit reached\",\"code\":\"rate_limit_exceeded\"}}\n\n",
            17,
            1,
        )
    })
    .await;
    let endpoint = resolve(&server.base(), &Preset::Deepseek).expect("endpoint");
    let client = direct(&host_of(&endpoint.base));
    let caps = ProviderCaps::for_preset(&Preset::Deepseek);
    let mut stream = open_chat_stream(
        &client,
        &endpoint,
        SECRET,
        "deepseek-chat",
        &[user("hi")],
        &caps,
    )
    .await
    .expect("stream");
    let mut got_content = false;
    let mut failure = None;
    while let Some(event) = stream.next_event().await.expect("event") {
        match decode_event(&event, true) {
            Ok(StreamOutcome::Chunk { content, .. }) => {
                if content == "开头" {
                    got_content = true;
                }
            }
            Ok(StreamOutcome::Done) => break,
            Err(err) => {
                failure = Some(err);
                break;
            }
        }
    }
    assert!(got_content);
    let err = failure.expect("流中途的错误对象应被识别");
    assert!(
        err.message.contains("429")
            || err.message.contains("速率限制")
            || err.kind == ErrorKind::RateLimit
    );
    assert!(!err.message.contains(SECRET));
}

fn _assert_recorded_type(_: &Recorded) {}
