//! 网络客户端构造：直连 / 系统代理 / 手动 HTTP / SOCKS5，禁止跨主机重定向携带凭据。

use crate::error::{AppError, ErrorKind};
use crate::models::{NetworkSettings, ProxyMode};
use reqwest::redirect::Policy;
use reqwest::Client;
use std::time::Duration;
use url::Url;

pub const USER_AGENT: &str = concat!("YuAI/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone)]
pub struct ProxyConfig {
    pub mode: ProxyMode,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl ProxyConfig {
    pub fn from_settings(settings: &NetworkSettings, password: Option<String>) -> Self {
        Self {
            mode: settings.mode.clone(),
            host: settings.host.trim().to_string(),
            port: settings.port,
            username: if settings.username.trim().is_empty() {
                None
            } else {
                Some(settings.username.trim().to_string())
            },
            password,
        }
    }

    pub fn signature(&self) -> String {
        format!(
            "{:?}|{}|{}|{}|{}",
            self.mode,
            self.host,
            self.port,
            self.username.as_deref().unwrap_or(""),
            if self.password.is_some() { "pw" } else { "-" }
        )
    }
}

pub fn explicit_proxy(cfg: &ProxyConfig) -> Result<Option<reqwest::Proxy>, AppError> {
    let build = |scheme: &str| -> Result<reqwest::Proxy, AppError> {
        if cfg.host.is_empty() {
            return Err(AppError::config(
                "请填写代理服务器地址。",
                "在「设置 → 网络」中填写代理主机与端口，或改回直连。",
            ));
        }
        if cfg.port == 0 {
            return Err(AppError::config(
                "代理端口无效。",
                "请填写 1–65535 之间的端口号。",
            ));
        }
        let url = format!("{scheme}://{}:{}", cfg.host, cfg.port);
        let mut proxy = reqwest::Proxy::all(&url).map_err(|err| {
            AppError::config(format!("代理地址无效：{err}"), "请检查代理主机与端口。")
        })?;
        if let Some(user) = &cfg.username {
            proxy = proxy.basic_auth(user, cfg.password.as_deref().unwrap_or(""));
        }
        Ok(proxy)
    };
    match cfg.mode {
        ProxyMode::Direct => Ok(None),
        ProxyMode::Http => Ok(Some(build("http")?)),
        ProxyMode::Socks5 => Ok(Some(build("socks5h")?)),
        ProxyMode::System => match system_proxy_url() {
            Some(url) => Ok(Some(reqwest::Proxy::all(&url).map_err(|err| {
                AppError::config(
                    format!("系统代理地址无效：{err}"),
                    "请改用手动代理，或在系统设置中修正代理地址。",
                )
            })?)),
            None => Ok(None),
        },
    }
}

/// 读取系统代理：Windows 读取 Internet Settings 注册表，其它平台读取环境变量。
pub fn system_proxy_url() -> Option<String> {
    #[cfg(windows)]
    {
        if let Some(url) = windows_registry_proxy() {
            return Some(url);
        }
    }
    for key in [
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ] {
        if let Ok(value) = std::env::var(key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(if trimmed.contains("://") {
                    trimmed.to_string()
                } else {
                    format!("http://{trimmed}")
                });
            }
        }
    }
    None
}

/// 解析 Windows `ProxyServer` 值：可能是 `host:port`，也可能是 `http=h:p;https=h:p`。
pub fn parse_proxy_server(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty() {
        return None;
    }
    let chosen = if value.contains('=') {
        let mut picked: Option<&str> = None;
        for part in value.split(';') {
            let mut kv = part.splitn(2, '=');
            let scheme = kv.next().unwrap_or("").trim().to_ascii_lowercase();
            let addr = kv.next().unwrap_or("").trim();
            if addr.is_empty() {
                continue;
            }
            if scheme == "https" {
                picked = Some(addr);
                break;
            }
            if picked.is_none() && scheme == "http" {
                picked = Some(addr);
            }
        }
        picked?
    } else {
        value
    };
    if chosen.contains("://") {
        Some(chosen.to_string())
    } else {
        Some(format!("http://{chosen}"))
    }
}

#[cfg(windows)]
fn windows_registry_proxy() -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, RRF_RT_DWORD, RRF_RT_REG_SZ,
    };

    fn wide(value: &str) -> Vec<u16> {
        std::ffi::OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    let subkey = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings");
    let enable_name = wide("ProxyEnable");
    let mut enabled: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            enable_name.as_ptr(),
            RRF_RT_DWORD,
            ptr::null_mut(),
            (&mut enabled as *mut u32).cast(),
            &mut size,
        )
    };
    if rc != 0 || enabled == 0 {
        return None;
    }
    let server_name = wide("ProxyServer");
    let mut buffer = vec![0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            server_name.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if rc != 0 {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1);
    let raw = String::from_utf16_lossy(&buffer[..len.min(buffer.len())]);
    parse_proxy_server(&raw)
}

/// 构造客户端。`origin_host` 是本次请求的目标主机，跨主机重定向会被直接拒绝。
pub fn build_client(cfg: &ProxyConfig, origin_host: &str) -> Result<Client, AppError> {
    let origin = origin_host.to_ascii_lowercase();
    let policy = Policy::custom(move |attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("重定向次数过多");
        }
        let same_host = attempt
            .url()
            .host_str()
            .map(|host| host.eq_ignore_ascii_case(&origin))
            .unwrap_or(false);
        if same_host {
            attempt.follow()
        } else {
            attempt.error("拒绝跨主机重定向")
        }
    });

    let mut builder = Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .pool_idle_timeout(Duration::from_secs(90))
        .redirect(policy);

    match cfg.mode {
        ProxyMode::Direct => {
            builder = builder.no_proxy();
        }
        _ => {
            if let Some(proxy) = explicit_proxy(cfg)? {
                builder = builder.proxy(proxy);
            } else {
                builder = builder.no_proxy();
            }
        }
    }

    builder.build().map_err(|err| {
        AppError::new(ErrorKind::Network, format!("无法初始化网络组件：{err}"))
            .hint("请检查代理设置是否正确，或改回直连后重试。")
    })
}

pub fn host_of(url: &Url) -> String {
    url.host_str().unwrap_or("").to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_proxy_server_formats() {
        assert_eq!(
            parse_proxy_server("127.0.0.1:7890").as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            parse_proxy_server("http=127.0.0.1:8080;https=127.0.0.1:8443").as_deref(),
            Some("http://127.0.0.1:8443")
        );
        assert_eq!(
            parse_proxy_server("http://proxy.local:3128").as_deref(),
            Some("http://proxy.local:3128")
        );
        assert_eq!(parse_proxy_server("  "), None);
    }

    #[test]
    fn direct_mode_ignores_proxy_fields() {
        let cfg = ProxyConfig {
            mode: ProxyMode::Direct,
            host: "127.0.0.1".into(),
            port: 7890,
            username: None,
            password: None,
        };
        assert!(explicit_proxy(&cfg).unwrap().is_none());
        assert!(build_client(&cfg, "api.deepseek.com").is_ok());
    }

    #[test]
    fn manual_proxy_requires_host_and_port() {
        let bad = ProxyConfig {
            mode: ProxyMode::Http,
            host: "".into(),
            port: 7890,
            username: None,
            password: None,
        };
        assert!(build_client(&bad, "api.deepseek.com").is_err());
        let ok = ProxyConfig {
            mode: ProxyMode::Socks5,
            host: "127.0.0.1".into(),
            port: 1080,
            username: Some("u".into()),
            password: Some("p".into()),
        };
        assert!(build_client(&ok, "api.deepseek.com").is_ok());
    }
}
