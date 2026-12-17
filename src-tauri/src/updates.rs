use crate::state::{read_proxy, AppState};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Duration};
use tauri::{ipc::Channel, AppHandle, State};
use tauri_plugin_updater::UpdaterExt;
use yuai_core::{proxy::explicit_proxy, VERSION};

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
}
#[derive(Serialize)]
pub struct Offer {
    version: String,
    notes: String,
    signed_client: bool,
}

fn candidate(r: &Release, preview: bool) -> Option<Version> {
    let v = Version::parse(r.tag_name.strip_prefix('v')?).ok()?;
    (!r.draft && v.build.is_empty() && (preview || (!r.prerelease && v.pre.is_empty())))
        .then_some(v)
}
fn key() -> &'static str {
    option_env!("YUAI_UPDATE_PUBLIC_KEY").unwrap_or("").trim()
}
#[tauri::command]
pub async fn find_release(
    state: State<'_, Arc<AppState>>,
    preview: bool,
) -> Result<Option<Offer>, String> {
    let client = {
        let store = state.lock_store().map_err(|_| "无法读取设置")?;
        let proxy = read_proxy(&store, state.creds.as_ref()).map_err(|_| "无法读取代理")?;
        state
            .client_for(&proxy, "api.github.com")
            .map_err(|_| "代理配置异常")?
    };
    let res = client
        .get("https://api.github.com/repos/GTY93/YuAI/releases?per_page=100")
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| "无法连接 GitHub，请检查网络或代理")?;
    if !res.status().is_success() {
        return Err(format!(
            "无法读取 GitHub 发布列表（HTTP {}），请检查仓库可见性或稍后重试",
            res.status().as_u16()
        ));
    }
    let rows: Vec<Release> = res.json().await.map_err(|_| "无法读取发布信息")?;
    let current = Version::parse(VERSION).map_err(|_| "本机版本异常")?;
    Ok(rows
        .into_iter()
        .filter_map(|r| Some((candidate(&r, preview)?, r)))
        .filter(|(v, _)| v > &current)
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(v, r)| Offer {
            version: v.to_string(),
            notes: r.body.unwrap_or_default().chars().take(1500).collect(),
            signed_client: !key().is_empty(),
        }))
}
#[tauri::command]
pub async fn install_release(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    version: String,
    progress: Channel<(u64, Option<u64>)>,
) -> Result<(), String> {
    static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = BUSY.try_lock().map_err(|_| "更新正在进行")?;
    if key().is_empty() {
        return Err("当前构建未配置更新公钥，请使用 Release 安装包".into());
    }
    let v = Version::parse(&version).map_err(|_| "版本号无效")?;
    if !v.build.is_empty() || v <= Version::parse(VERSION).map_err(|_| "本机版本异常")? {
        return Err("拒绝重复安装或降级".into());
    }
    let proxy = {
        let store = state.lock_store().map_err(|_| "无法读取设置")?;
        let cfg = read_proxy(&store, state.creds.as_ref()).map_err(|_| "无法读取代理")?;
        explicit_proxy(&cfg).map_err(|_| "代理配置异常")?
    };
    let root = format!("https://github.com/GTY93/YuAI/releases/download/v{v}/");
    let endpoint = format!("{root}latest.json")
        .parse()
        .map_err(|_| "更新地址无效")?;
    let updater = app
        .updater_builder()
        .pubkey(key())
        .endpoints(vec![endpoint])
        .map_err(|_| "更新地址异常")?
        .timeout(Duration::from_secs(300))
        .configure_client(move |builder| {
            let builder = builder.no_proxy().https_only(true);
            match proxy.clone() {
                Some(p) => builder.proxy(p),
                None => builder,
            }
        })
        .build()
        .map_err(|_| "更新组件初始化失败")?;
    let update = updater
        .check()
        .await
        .map_err(|_| "无法读取签名清单，请确认版本已完整发布")?
        .ok_or("未发现可用更新")?;
    if update.version != version
        || update.download_url.as_str() != format!("{root}YuAI-x64-setup.exe")
    {
        return Err("版本或安装包地址不匹配".into());
    }
    let mut done = 0;
    let bytes = update
        .download(
            |n, total| {
                done += n as u64;
                let _ = progress.send((done, total));
            },
            || {},
        )
        .await
        .map_err(|_| "下载或签名验证失败，已停止安装")?;
    if !state
        .active
        .lock()
        .map_err(|_| "无法检查对话状态")?
        .is_empty()
    {
        return Err("请等待对话完成后重试".into());
    }
    update.install(bytes).map_err(|_| "无法启动安装器".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn channels() {
        let mut r = Release {
            tag_name: "v1.0.0-alpha.10".into(),
            draft: false,
            prerelease: true,
            body: None,
        };
        assert!(candidate(&r, true).unwrap() > Version::parse("1.0.0-alpha.2").unwrap());
        assert!(candidate(&r, false).is_none());
        r.prerelease = false;
        assert!(candidate(&r, false).is_none());
        r.tag_name = "v1.0.0".into();
        assert!(candidate(&r, false).is_some());
        r.draft = true;
        assert!(candidate(&r, true).is_none());
    }
}
