//! 应用状态：数据库、凭据存储、HTTP 客户端缓存与进行中的请求。

use reqwest::Client;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio_util::sync::CancellationToken;
use yuai_core::credentials::{CredentialStore, PROXY_CREDENTIAL_ID};
use yuai_core::db::Store;
use yuai_core::error::{AppError, ErrorKind};
use yuai_core::models::{AppSettings, NetworkSettings};
use yuai_core::proxy::{build_client, ProxyConfig};

pub const SIGNATURE_STATUS: &str = "未签名（开发构建，安装包未进行代码签名）";
pub const SETTINGS_KEY: &str = "app_settings";
pub const NETWORK_KEY: &str = "network";

pub struct AppState {
    pub store: Mutex<Store>,
    scratch: Mutex<Store>,
    pub creds: Arc<dyn CredentialStore>,
    pub data_dir: PathBuf,
    clients: Mutex<HashMap<String, Client>>,
    pub active: Mutex<HashMap<String, CancellationToken>>,
}

impl AppState {
    pub fn new(
        scratch: Store,
        store: Store,
        creds: Arc<dyn CredentialStore>,
        data_dir: PathBuf,
    ) -> Self {
        Self {
            store: Mutex::new(store),
            scratch: Mutex::new(scratch),
            creds,
            data_dir,
            clients: Mutex::new(HashMap::new()),
            active: Mutex::new(HashMap::new()),
        }
    }

    pub fn chat_store(&self, id: &str) -> Result<MutexGuard<'_, Store>, AppError> {
        if id.starts_with("temp:") {
            self.scratch
                .lock()
                .map_err(|_| AppError::new(ErrorKind::Storage, "临时对话不可用"))
        } else {
            self.lock_store()
        }
    }
    pub fn lock_store(&self) -> Result<MutexGuard<'_, Store>, AppError> {
        self.store
            .lock()
            .map_err(|_| AppError::new(ErrorKind::Storage, "本地数据被占用，请稍后重试。"))
    }

    /// 按（代理配置 + 目标主机）缓存客户端，跨主机重定向策略与主机绑定。
    pub fn client_for(&self, config: &ProxyConfig, host: &str) -> Result<Client, AppError> {
        let key = format!("{}|{}", config.signature(), host);
        if let Ok(clients) = self.clients.lock() {
            if let Some(client) = clients.get(&key) {
                return Ok(client.clone());
            }
        }
        let client = build_client(config, host)?;
        if let Ok(mut clients) = self.clients.lock() {
            if clients.len() > 24 {
                clients.clear();
            }
            clients.insert(key, client.clone());
        }
        Ok(client)
    }

    pub fn clear_clients(&self) {
        if let Ok(mut clients) = self.clients.lock() {
            clients.clear();
        }
    }
}

pub fn read_settings(store: &Store) -> Result<AppSettings, AppError> {
    let mut settings: AppSettings = store.get_setting(SETTINGS_KEY, AppSettings::default())?;
    settings.context_rounds = settings.context_rounds.min(50);
    if !matches!(settings.theme.as_str(), "system" | "light" | "dark") {
        settings.theme = "system".to_string();
    }
    Ok(settings)
}

pub fn read_network(
    store: &Store,
    creds: &dyn CredentialStore,
) -> Result<NetworkSettings, AppError> {
    let mut network: NetworkSettings =
        store.get_setting(NETWORK_KEY, NetworkSettings::default())?;
    network.has_password = creds.get(PROXY_CREDENTIAL_ID)?.is_some();
    Ok(network)
}

pub fn read_proxy(store: &Store, creds: &dyn CredentialStore) -> Result<ProxyConfig, AppError> {
    let network = read_network(store, creds)?;
    let password = if network.username.is_empty() {
        None
    } else {
        creds.get(PROXY_CREDENTIAL_ID)?
    };
    Ok(ProxyConfig::from_settings(&network, password))
}
