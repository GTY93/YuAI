//! 前后端共享的数据结构（序列化为 snake_case JSON）。

use serde::{Deserialize, Serialize};

pub const STATUS_STREAMING: &str = "streaming";
pub const STATUS_COMPLETE: &str = "complete";
pub const STATUS_STOPPED: &str = "stopped";
pub const STATUS_INTERRUPTED: &str = "interrupted";
pub const STATUS_ERROR: &str = "error";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    Deepseek,
    Openai,
    Custom,
}

impl Preset {
    pub fn as_str(&self) -> &'static str {
        match self {
            Preset::Deepseek => "deepseek",
            Preset::Openai => "openai",
            Preset::Custom => "custom",
        }
    }
    pub fn parse(value: &str) -> Self {
        match value {
            "deepseek" => Preset::Deepseek,
            "openai" => Preset::Openai,
            _ => Preset::Custom,
        }
    }
    pub fn default_base_url(&self) -> &'static str {
        match self {
            Preset::Deepseek => "https://api.deepseek.com",
            Preset::Openai => "https://api.openai.com/v1",
            Preset::Custom => "",
        }
    }
}

/// 服务商能力开关：未勾选的能力对应的参数不会出现在请求体里。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProviderCaps {
    #[serde(skip)]
    pub vision_input: Vec<String>,
    #[serde(skip)]
    pub thinking: Option<bool>,
    pub stream: bool,
    pub stream_usage: bool,
    pub reasoning: bool,
    pub temperature: bool,
    pub max_tokens: bool,
    pub temperature_value: Option<f64>,
    pub max_tokens_value: Option<u32>,
}

impl Default for ProviderCaps {
    fn default() -> Self {
        Self {
            stream: true,
            stream_usage: true,
            reasoning: false,
            temperature: true,
            max_tokens: false,
            temperature_value: None,
            max_tokens_value: None,
            vision_input: Vec::new(),
            thinking: None,
        }
    }
}

impl ProviderCaps {
    pub fn for_preset(preset: &Preset) -> Self {
        match preset {
            Preset::Deepseek => Self {
                stream: true,
                stream_usage: true,
                reasoning: true,
                temperature: true,
                max_tokens: true,
                temperature_value: None,
                max_tokens_value: None,
                vision_input: Vec::new(),
                thinking: None,
            },
            Preset::Openai => Self {
                stream: true,
                stream_usage: true,
                reasoning: false,
                temperature: true,
                max_tokens: true,
                temperature_value: None,
                max_tokens_value: None,
                vision_input: Vec::new(),
                thinking: None,
            },
            // 自定义兼容接口默认只发送最通用的参数
            Preset::Custom => Self {
                stream: true,
                stream_usage: false,
                reasoning: false,
                temperature: false,
                max_tokens: false,
                temperature_value: None,
                max_tokens_value: None,
                vision_input: Vec::new(),
                thinking: None,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionCheck {
    /// ok | auth | network | model_missing | error
    pub status: String,
    pub message: String,
    #[serde(default)]
    pub hint: Option<String>,
    pub checked_at: String,
    #[serde(default)]
    pub latency_ms: Option<u64>,
    #[serde(default)]
    pub model_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub preset: Preset,
    pub base_url: String,
    pub model_id: String,
    #[serde(default)]
    pub models: Vec<String>,
    #[serde(default)]
    pub caps: ProviderCaps,
    pub key_configured: bool,
    #[serde(default)]
    pub key_masked: Option<String>,
    #[serde(default)]
    pub last_checked_at: Option<String>,
    #[serde(default)]
    pub last_check: Option<ConnectionCheck>,
    pub created_at: String,
    pub updated_at: String,
}

/// 新建服务商 / 更新服务商时由界面提交的输入。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub preset: Preset,
    pub base_url: String,
    pub model_id: String,
    /// 新录入的密钥；编辑时留空表示沿用已保存的密钥。
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub caps: Option<ProviderCaps>,
    /// 编辑时若更换了主机，必须显式确认并重新录入密钥。
    #[serde(default)]
    pub allow_host_change: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub pinned: bool,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub model_id: Option<String>,
    #[serde(default)]
    pub system_prompt: String,
    #[serde(default)]
    pub draft: String,
    #[serde(default)]
    pub message_count: u32,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageVersion {
    pub id: String,
    pub message_id: String,
    pub seq: u32,
    pub content: String,
    #[serde(default)]
    pub reasoning: Option<String>,
    pub status: String,
    #[serde(default)]
    pub model_id: Option<String>,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub provider_name: Option<String>,
    #[serde(default)]
    pub prompt_tokens: Option<u64>,
    #[serde(default)]
    pub completion_tokens: Option<u64>,
    #[serde(default)]
    pub total_tokens: Option<u64>,
    #[serde(default)]
    pub usage_reported: bool,
    #[serde(default)]
    pub price_input: Option<f64>,
    #[serde(default)]
    pub price_output: Option<f64>,
    #[serde(default)]
    pub price_currency: Option<String>,
    #[serde(default)]
    pub error_kind: Option<String>,
    #[serde(default)]
    pub error_message: Option<String>,
    #[serde(default)]
    pub error_hint: Option<String>,
    #[serde(default)]
    pub context_trimmed: u32,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    pub role: String,
    pub position: i64,
    #[serde(default)]
    pub active_version_id: Option<String>,
    pub created_at: String,
    #[serde(default)]
    pub versions: Vec<MessageVersion>,
}

impl Message {
    pub fn active_version(&self) -> Option<&MessageVersion> {
        let id = self.active_version_id.as_deref()?;
        self.versions
            .iter()
            .find(|v| v.id == id)
            .or_else(|| self.versions.last())
    }
}

#[derive(Debug, Clone)]
pub struct NewVersion {
    pub content: String,
    pub reasoning: Option<String>,
    pub status: String,
    pub model_id: Option<String>,
    pub provider_id: Option<String>,
    pub provider_name: Option<String>,
    pub price_input: Option<f64>,
    pub price_output: Option<f64>,
    pub price_currency: Option<String>,
    pub request_id: Option<String>,
    pub context_trimmed: u32,
}

impl NewVersion {
    pub fn empty_assistant(status: &str) -> Self {
        Self {
            content: String::new(),
            reasoning: None,
            status: status.to_string(),
            model_id: None,
            provider_id: None,
            provider_name: None,
            price_input: None,
            price_output: None,
            price_currency: None,
            request_id: None,
            context_trimmed: 0,
        }
    }
    pub fn text_user(content: &str) -> Self {
        Self {
            content: content.to_string(),
            reasoning: None,
            status: STATUS_COMPLETE.to_string(),
            model_id: None,
            provider_id: None,
            provider_name: None,
            price_input: None,
            price_output: None,
            price_currency: None,
            request_id: None,
            context_trimmed: 0,
        }
    }
}

/// 流式任务结束时写回的字段。
#[derive(Debug, Clone, Default)]
pub struct VersionFinal {
    pub content: String,
    pub reasoning: Option<String>,
    pub status: String,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
    pub usage_reported: bool,
    pub error_kind: Option<String>,
    pub error_message: Option<String>,
    pub error_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelPrice {
    pub provider_id: String,
    pub model_id: String,
    pub input_per_million: f64,
    pub output_per_million: f64,
    pub currency: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostBucket {
    pub currency: String,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageRow {
    pub key: String,
    pub label: String,
    pub requests: u32,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    /// 服务商未返回用量的请求数
    pub missing_usage: u32,
    /// 有 token 但缺少单价快照、无法估算费用的请求数
    pub unknown_cost: u32,
    pub costs: Vec<CostBucket>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageSummary {
    pub period: String,
    pub from: String,
    pub to: String,
    pub totals: UsageRow,
    pub by_model: Vec<UsageRow>,
    pub by_conversation: Vec<UsageRow>,
    pub by_month: Vec<UsageRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnownModel {
    pub provider_id: String,
    pub provider_name: String,
    pub model_id: String,
    pub price: Option<ModelPrice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataInfo {
    pub db_path: String,
    pub size_bytes: u64,
    pub conversations: u64,
    pub messages: u64,
    pub providers: u64,
    pub schema_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupInfo {
    pub path: String,
    pub size_bytes: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreOutcome {
    pub restored_from: String,
    pub pre_restore_backup: String,
    pub conversations: u64,
    pub messages: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProxyMode {
    Direct,
    System,
    Http,
    Socks5,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkSettings {
    pub mode: ProxyMode,
    pub host: String,
    pub port: u16,
    pub username: String,
    /// 只读状态：是否已在凭据存储中保存代理密码
    pub has_password: bool,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            mode: ProxyMode::Direct,
            host: String::new(),
            port: 7890,
            username: String::new(),
            has_password: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: String,
    /// 0 表示不限制；否则只携带最近 N 轮
    pub context_rounds: u32,
    pub streaming: bool,
    pub show_reasoning: bool,
    pub load_remote_images: bool,
    pub update_endpoint: String,
    #[serde(default)]
    pub last_model: Option<ModelRef>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            context_rounds: 0,
            streaming: true,
            show_reasoning: true,
            load_remote_images: false,
            update_endpoint: "https://api.github.com/repos/GTY93/YuAI/releases".to_string(),
            last_model: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelRef {
    pub provider_id: String,
    pub model_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendInput {
    #[serde(default)]
    pub images: Vec<String>,
    pub thinking: Option<bool>,
    pub conversation_id: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub model_id: Option<String>,
    /// 重新生成某条助手消息：在该消息上追加新版本，不新增用户消息
    #[serde(default)]
    pub regenerate_message_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendOutcome {
    pub request_id: String,
    pub conversation: Conversation,
    #[serde(default)]
    pub user_message: Option<Message>,
    pub assistant_message: Message,
}

/// 流式事件载荷，统一走 `yuai://chat` 通道。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatEvent {
    Delta {
        request_id: String,
        conversation_id: String,
        message_id: String,
        version_id: String,
        content_delta: String,
        reasoning_delta: String,
    },
    Done {
        request_id: String,
        conversation_id: String,
        message_id: String,
        version: MessageVersion,
        conversation: Conversation,
    },
    Failed {
        request_id: String,
        conversation_id: String,
        message_id: String,
        version: MessageVersion,
        conversation: Conversation,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub has_update: bool,
    pub url: Option<String>,
    pub notes: Option<String>,
    pub checked_at: String,
    pub signature_status: String,
}
