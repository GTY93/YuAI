//! Base URL 校验与端点推导：保留用户自定义路径前缀，绝不重复拼接 `/v1` 或 `/chat/completions`。

use crate::error::AppError;
use crate::models::Preset;
use url::Url;

#[derive(Debug, Clone)]
pub struct Endpoint {
    pub base: Url,
    pub chat: Url,
    pub models: Url,
}

pub fn is_loopback_host(host: &str) -> bool {
    let lower = host.trim().to_ascii_lowercase();
    let bare = lower.trim_start_matches('[').trim_end_matches(']');
    matches!(bare, "localhost" | "127.0.0.1" | "::1")
}

/// 规范化用户输入的 Base URL。
pub fn normalize_base_url(raw: &str, preset: &Preset) -> Result<Url, AppError> {
    let mut text = raw.trim().to_string();
    if text.is_empty() {
        let default = preset.default_base_url();
        if default.is_empty() {
            return Err(AppError::config(
                "请填写 Base URL。",
                "例如 https://api.deepseek.com 或 https://api.openai.com/v1",
            ));
        }
        text = default.to_string();
    }
    if !text.contains("://") {
        text = format!("https://{text}");
    }
    let mut url = Url::parse(&text)?;

    if !url.username().is_empty() || url.password().is_some() {
        return Err(AppError::config(
            "Base URL 不能包含用户名或密码。",
            "密钥请填写在下方的 API Key 输入框中，它会被保存到系统凭据管理器。",
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(AppError::config(
            "Base URL 不能包含查询参数或锚点。",
            "请只填写协议、主机和可选的路径前缀，例如 https://gateway.example.com/openai/v1",
        ));
    }
    let host = url
        .host_str()
        .ok_or_else(|| AppError::config("Base URL 缺少主机名。", "例如 https://api.deepseek.com"))?
        .to_string();

    match url.scheme() {
        "https" => {}
        "http" => {
            if !is_loopback_host(&host) {
                return Err(AppError::config(
                    "出于安全考虑，仅允许 HTTPS 地址。",
                    "只有明确配置的本机回环地址（localhost、127.0.0.1、::1）可以使用 HTTP 做本地测试。",
                ));
            }
        }
        other => {
            return Err(AppError::config(
                format!("不支持的协议：{other}"),
                "请使用 https:// 开头的地址；本机回环测试可使用 http://。",
            ));
        }
    }

    // 去掉尾部斜杠，并剥离用户误粘贴的完整端点后缀
    let mut path = url.path().trim_end_matches('/').to_string();
    for suffix in ["/chat/completions", "/completions", "/models"] {
        if path.ends_with(suffix) {
            path.truncate(path.len() - suffix.len());
            path = path.trim_end_matches('/').to_string();
        }
    }
    url.set_path(if path.is_empty() { "/" } else { &path });
    url.set_fragment(None);
    url.set_query(None);
    Ok(url)
}

/// 由 Base URL 推导对话与模型列表端点。路径前缀原样保留。
pub fn resolve(raw_base: &str, preset: &Preset) -> Result<Endpoint, AppError> {
    let base = normalize_base_url(raw_base, preset)?;
    let root = base.as_str().trim_end_matches('/').to_string();
    let chat = Url::parse(&format!("{root}/chat/completions"))?;
    let models = Url::parse(&format!("{root}/models"))?;
    Ok(Endpoint { base, chat, models })
}

/// 提取小写主机名（含非默认端口），用于判断是否更换了服务商主机。
pub fn host_key(url: &Url) -> String {
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host,
    }
}

pub fn host_changed(old_base: &str, new_base: &str, preset: &Preset) -> bool {
    match (
        normalize_base_url(old_base, preset),
        normalize_base_url(new_base, preset),
    ) {
        (Ok(a), Ok(b)) => host_key(&a) != host_key(&b),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(base: &str, preset: &Preset) -> String {
        resolve(base, preset).unwrap().chat.to_string()
    }

    #[test]
    fn deepseek_default_has_no_v1() {
        assert_eq!(
            chat("", &Preset::Deepseek),
            "https://api.deepseek.com/chat/completions"
        );
        assert_eq!(
            resolve("", &Preset::Deepseek).unwrap().models.to_string(),
            "https://api.deepseek.com/models"
        );
    }

    #[test]
    fn openai_default_keeps_v1() {
        assert_eq!(
            chat("", &Preset::Openai),
            "https://api.openai.com/v1/chat/completions"
        );
    }

    #[test]
    fn custom_prefix_is_preserved() {
        assert_eq!(
            chat("https://gateway.example.com/openai/v1/", &Preset::Custom),
            "https://gateway.example.com/openai/v1/chat/completions"
        );
        assert_eq!(
            resolve("https://gateway.example.com/openai/v1", &Preset::Custom)
                .unwrap()
                .models
                .to_string(),
            "https://gateway.example.com/openai/v1/models"
        );
    }

    #[test]
    fn full_endpoint_is_not_duplicated() {
        assert_eq!(
            chat(
                "https://api.openai.com/v1/chat/completions",
                &Preset::Openai
            ),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            chat(
                "https://api.openai.com/v1/chat/completions/",
                &Preset::Openai
            ),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            resolve("https://api.openai.com/v1/models", &Preset::Openai)
                .unwrap()
                .chat
                .to_string(),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            chat("https://api.deepseek.com/v1", &Preset::Deepseek),
            "https://api.deepseek.com/v1/chat/completions"
        );
    }

    #[test]
    fn scheme_rules() {
        assert!(resolve("http://localhost:11434/v1", &Preset::Custom).is_ok());
        assert!(resolve("http://127.0.0.1:8080", &Preset::Custom).is_ok());
        assert!(resolve("http://[::1]:8080/v1", &Preset::Custom).is_ok());
        assert!(resolve("http://api.example.com/v1", &Preset::Custom).is_err());
        assert!(resolve("ftp://api.example.com", &Preset::Custom).is_err());
        assert!(resolve("https://user:pass@api.example.com/v1", &Preset::Custom).is_err());
        assert!(resolve("https://api.example.com/v1?key=1", &Preset::Custom).is_err());
    }

    #[test]
    fn missing_scheme_defaults_to_https() {
        assert_eq!(
            chat("api.deepseek.com", &Preset::Deepseek),
            "https://api.deepseek.com/chat/completions"
        );
    }

    #[test]
    fn host_change_detects_host_and_port() {
        assert!(host_changed(
            "https://api.deepseek.com",
            "https://api.openai.com/v1",
            &Preset::Custom
        ));
        assert!(host_changed(
            "http://localhost:8080",
            "http://localhost:9090",
            &Preset::Custom
        ));
        assert!(!host_changed(
            "https://api.deepseek.com",
            "https://api.deepseek.com/v1",
            &Preset::Custom
        ));
    }
}
