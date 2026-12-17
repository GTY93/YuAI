//! 统一错误类型：所有面向界面的失败都带有分类、可操作提示与是否可重试。

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// 网络不可达、DNS、连接被拒绝
    Network,
    /// TLS 证书校验失败
    Certificate,
    /// 连接或读取超时
    Timeout,
    /// 密钥无效 / 无权限（401、403）
    Auth,
    /// 余额不足（402）
    Balance,
    /// 限流（429）
    RateLimit,
    /// 模型不存在或不被支持
    ModelUnsupported,
    /// 上下文超出模型限制
    ContextTooLong,
    /// 服务商 5xx
    Server,
    /// 配置错误（地址、参数、主机变更等）
    Config,
    /// 本地存储 / 数据库错误
    Storage,
    /// 系统凭据存储错误
    Credential,
    /// 用户主动取消
    Cancelled,
    /// 其它未归类错误
    Unknown,
}

impl ErrorKind {
    pub fn code(&self) -> &'static str {
        match self {
            ErrorKind::Network => "network",
            ErrorKind::Certificate => "certificate",
            ErrorKind::Timeout => "timeout",
            ErrorKind::Auth => "auth",
            ErrorKind::Balance => "balance",
            ErrorKind::RateLimit => "rate_limit",
            ErrorKind::ModelUnsupported => "model_unsupported",
            ErrorKind::ContextTooLong => "context_too_long",
            ErrorKind::Server => "server",
            ErrorKind::Config => "config",
            ErrorKind::Storage => "storage",
            ErrorKind::Credential => "credential",
            ErrorKind::Cancelled => "cancelled",
            ErrorKind::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppError {
    pub kind: ErrorKind,
    pub message: String,
    #[serde(default)]
    pub hint: Option<String>,
    #[serde(default)]
    pub retryable: bool,
    #[serde(default)]
    pub status: Option<u16>,
}

impl AppError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            hint: None,
            retryable: false,
            status: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn retryable(mut self, yes: bool) -> Self {
        self.retryable = yes;
        self
    }

    pub fn status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    pub fn config(message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self::new(ErrorKind::Config, message).hint(hint)
    }

    pub fn storage(err: impl fmt::Display) -> Self {
        Self::new(ErrorKind::Storage, format!("本地数据操作失败：{err}")).hint(
            "请确认应用数据目录可写；若问题持续，可在「设置 → 数据与隐私」导出备份后重新安装。",
        )
    }

    pub fn credential(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Credential, message)
            .hint("请确认当前 Windows 用户可以使用凭据管理器；YuAI 不会把密钥降级保存为明文。")
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.hint {
            Some(hint) => write!(f, "{}（{}）", self.message, hint),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for AppError {}

impl From<rusqlite::Error> for AppError {
    fn from(err: rusqlite::Error) -> Self {
        AppError::storage(err)
    }
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        AppError::new(ErrorKind::Storage, format!("文件读写失败：{err}"))
            .hint("请确认目标路径存在且当前用户有写入权限。")
    }
}

impl From<url::ParseError> for AppError {
    fn from(err: url::ParseError) -> Self {
        AppError::config(
            format!("地址格式不正确：{err}"),
            "请填写完整的 Base URL，例如 https://api.deepseek.com",
        )
    }
}

impl From<reqwest::Error> for AppError {
    fn from(err: reqwest::Error) -> Self {
        classify_transport_error(&err)
    }
}

fn classify_transport_error(err: &reqwest::Error) -> AppError {
    if err.is_timeout() {
        return AppError::new(ErrorKind::Timeout, "请求超时，服务商在限定时间内没有响应。")
            .hint("请检查网络或代理设置，稍后重试；你的消息已保存在本地，不会自动重复发送。")
            .retryable(true);
    }
    let text = format!("{err:?}").to_lowercase();
    if text.contains("拒绝跨主机重定向") || text.contains("重定向次数过多") {
        return AppError::new(
            ErrorKind::Config,
            "服务商返回了指向其它主机或过多的重定向，已中止请求。",
        )
        .hint(
            "为避免密钥被带到其它主机，YuAI 不会跟随跨主机重定向；请直接填写最终可用的 Base URL。",
        )
        .retryable(false);
    }
    let is_tls = text.contains("certificate")
        || text.contains("tls")
        || text.contains("ssl")
        || text.contains("handshake")
        || text.contains("webpki");
    if is_tls {
        return AppError::new(ErrorKind::Certificate, "HTTPS 证书校验失败，已中止连接。")
            .hint("请确认系统时间正确、网络未被劫持；公司网络代理需要安装受信任的根证书。")
            .retryable(false);
    }
    if err.is_connect() || err.is_request() || err.is_body() {
        return AppError::new(ErrorKind::Network, "无法连接到服务商，请检查网络或代理。")
            .hint("确认 Base URL 可访问、当前网络正常；若使用代理，请在「设置 → 网络」中检查代理配置。")
            .retryable(true);
    }
    AppError::new(ErrorKind::Network, format!("网络请求失败：{err}"))
        .hint("请检查网络或代理设置后重试。")
        .retryable(true)
}
