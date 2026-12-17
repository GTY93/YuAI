//! SQLite 存储：服务商非敏感配置、会话、消息版本、草稿、用量、单价快照与备份恢复。

use crate::error::{AppError, ErrorKind};
use crate::models::*;
use crate::usage::Accumulator;
use chrono::{Local, SecondsFormat};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const SCHEMA_VERSION: i64 = 1;

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS providers (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  preset TEXT NOT NULL,
  base_url TEXT NOT NULL,
  model_id TEXT NOT NULL,
  models_json TEXT NOT NULL DEFAULT '[]',
  caps_json TEXT NOT NULL DEFAULT '{}',
  key_configured INTEGER NOT NULL DEFAULT 0,
  key_masked TEXT,
  last_checked_at TEXT,
  last_check_json TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS conversations (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  pinned INTEGER NOT NULL DEFAULT 0,
  provider_id TEXT,
  model_id TEXT,
  system_prompt TEXT NOT NULL DEFAULT '',
  draft TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS messages (
  id TEXT PRIMARY KEY,
  conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  role TEXT NOT NULL,
  position INTEGER NOT NULL,
  active_version_id TEXT,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_messages_conversation ON messages(conversation_id, position);
CREATE TABLE IF NOT EXISTS message_versions (
  id TEXT PRIMARY KEY,
  message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  seq INTEGER NOT NULL,
  content TEXT NOT NULL DEFAULT '',
  reasoning TEXT,
  status TEXT NOT NULL,
  model_id TEXT,
  provider_id TEXT,
  provider_name TEXT,
  prompt_tokens INTEGER,
  completion_tokens INTEGER,
  total_tokens INTEGER,
  usage_reported INTEGER NOT NULL DEFAULT 0,
  price_input REAL,
  price_output REAL,
  price_currency TEXT,
  error_kind TEXT,
  error_message TEXT,
  error_hint TEXT,
  context_trimmed INTEGER NOT NULL DEFAULT 0,
  request_id TEXT,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_versions_message ON message_versions(message_id, seq);
CREATE TABLE IF NOT EXISTS model_prices (
  provider_id TEXT NOT NULL,
  model_id TEXT NOT NULL,
  input_per_million REAL NOT NULL,
  output_per_million REAL NOT NULL,
  currency TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (provider_id, model_id)
);
"#;

pub fn now_iso() -> String {
    Local::now().to_rfc3339_opts(SecondsFormat::Millis, false)
}

pub struct Store {
    conn: Option<Connection>,
    path: PathBuf,
}

fn configure(conn: &Connection) -> Result<(), AppError> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;",
    )?;
    Ok(())
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, AppError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(&path)?;
        configure(&conn)?;
        let mut store = Self {
            conn: Some(conn),
            path,
        };
        store.migrate()?;
        store.mark_interrupted()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self, AppError> {
        let conn = Connection::open_in_memory()?;
        configure(&conn)?;
        let mut store = Self {
            conn: Some(conn),
            path: PathBuf::from(":memory:"),
        };
        store.migrate()?;
        Ok(store)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn c(&self) -> Result<&Connection, AppError> {
        self.conn
            .as_ref()
            .ok_or_else(|| AppError::new(ErrorKind::Storage, "数据库连接已关闭。"))
    }

    fn cm(&mut self) -> Result<&mut Connection, AppError> {
        self.conn
            .as_mut()
            .ok_or_else(|| AppError::new(ErrorKind::Storage, "数据库连接已关闭。"))
    }

    pub fn close(&mut self) {
        self.conn = None;
    }

    pub fn reopen(&mut self) -> Result<(), AppError> {
        let conn = Connection::open(&self.path)?;
        configure(&conn)?;
        self.conn = Some(conn);
        self.migrate()?;
        self.mark_interrupted()?;
        Ok(())
    }

    fn migrate(&mut self) -> Result<(), AppError> {
        let conn = self.c()?;
        conn.execute_batch(SCHEMA_SQL)?;
        let existing: Option<String> = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(value) = existing {
            let version: i64 = value.parse().unwrap_or(0);
            if version > SCHEMA_VERSION {
                return Err(AppError::config(
                    format!("本地数据文件来自更新的 YuAI 版本（数据结构 v{version}）。"),
                    "请升级 YuAI 后再打开这份数据，或从备份恢复旧版本的数据文件。",
                ));
            }
        }
        conn.execute(
            "INSERT INTO meta(key, value) VALUES ('schema_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![SCHEMA_VERSION.to_string()],
        )?;
        Ok(())
    }

    /// 启动时把上次未完成的生成标记为中断，保留已写入的内容。
    pub fn mark_interrupted(&mut self) -> Result<usize, AppError> {
        let changed = self.c()?.execute(
            "UPDATE message_versions SET status = ?1 WHERE status = ?2",
            params![STATUS_INTERRUPTED, STATUS_STREAMING],
        )?;
        Ok(changed)
    }

    // ---------------------------------------------------------------- settings

    pub fn get_setting<T: serde::de::DeserializeOwned>(
        &self,
        key: &str,
        default: T,
    ) -> Result<T, AppError> {
        let raw: Option<String> = self
            .c()?
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(raw
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(default))
    }

    pub fn set_setting<T: serde::Serialize>(&self, key: &str, value: &T) -> Result<(), AppError> {
        let text = serde_json::to_string(value).map_err(AppError::storage)?;
        self.c()?.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, text],
        )?;
        Ok(())
    }

    // --------------------------------------------------------------- providers

    fn provider_from_row(row: &Row<'_>) -> rusqlite::Result<Provider> {
        let preset: String = row.get("preset")?;
        let models_json: String = row.get("models_json")?;
        let caps_json: String = row.get("caps_json")?;
        let check_json: Option<String> = row.get("last_check_json")?;
        Ok(Provider {
            id: row.get("id")?,
            name: row.get("name")?,
            preset: Preset::parse(&preset),
            base_url: row.get("base_url")?,
            model_id: row.get("model_id")?,
            models: serde_json::from_str(&models_json).unwrap_or_default(),
            caps: serde_json::from_str(&caps_json).unwrap_or_default(),
            key_configured: row.get::<_, i64>("key_configured")? != 0,
            key_masked: row.get("key_masked")?,
            last_checked_at: row.get("last_checked_at")?,
            last_check: check_json.and_then(|text| serde_json::from_str(&text).ok()),
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    }

    pub fn insert_provider(&self, provider: &Provider) -> Result<(), AppError> {
        let models = serde_json::to_string(&provider.models).unwrap_or_else(|_| "[]".into());
        let caps = serde_json::to_string(&provider.caps).unwrap_or_else(|_| "{}".into());
        let check = provider
            .last_check
            .as_ref()
            .and_then(|value| serde_json::to_string(value).ok());
        self.c()?.execute(
            "INSERT INTO providers(id, name, preset, base_url, model_id, models_json, caps_json, key_configured,
                                   key_masked, last_checked_at, last_check_json, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                provider.id,
                provider.name,
                provider.preset.as_str(),
                provider.base_url,
                provider.model_id,
                models,
                caps,
                if provider.key_configured { 1 } else { 0 },
                provider.key_masked,
                provider.last_checked_at,
                check,
                provider.created_at,
                provider.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn update_provider(&self, provider: &Provider) -> Result<(), AppError> {
        let models = serde_json::to_string(&provider.models).unwrap_or_else(|_| "[]".into());
        let caps = serde_json::to_string(&provider.caps).unwrap_or_else(|_| "{}".into());
        let check = provider
            .last_check
            .as_ref()
            .and_then(|value| serde_json::to_string(value).ok());
        let changed = self.c()?.execute(
            "UPDATE providers SET name=?2, preset=?3, base_url=?4, model_id=?5, models_json=?6, caps_json=?7,
                    key_configured=?8, key_masked=?9, last_checked_at=?10, last_check_json=?11, updated_at=?12
             WHERE id=?1",
            params![
                provider.id,
                provider.name,
                provider.preset.as_str(),
                provider.base_url,
                provider.model_id,
                models,
                caps,
                if provider.key_configured { 1 } else { 0 },
                provider.key_masked,
                provider.last_checked_at,
                check,
                provider.updated_at,
            ],
        )?;
        if changed == 0 {
            return Err(AppError::config(
                "找不到要更新的服务商配置。",
                "请刷新后重试。",
            ));
        }
        Ok(())
    }

    pub fn delete_provider(&mut self, id: &str) -> Result<bool, AppError> {
        let tx = self.cm()?.transaction()?;
        tx.execute(
            "UPDATE conversations SET provider_id = NULL WHERE provider_id = ?1",
            params![id],
        )?;
        let changed = tx.execute("DELETE FROM providers WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(changed > 0)
    }

    pub fn get_provider(&self, id: &str) -> Result<Option<Provider>, AppError> {
        let provider = self
            .c()?
            .query_row(
                "SELECT * FROM providers WHERE id = ?1",
                params![id],
                Self::provider_from_row,
            )
            .optional()?;
        Ok(provider)
    }

    pub fn list_providers(&self) -> Result<Vec<Provider>, AppError> {
        let mut stmt = self
            .c()?
            .prepare("SELECT * FROM providers ORDER BY created_at ASC")?;
        let rows = stmt.query_map([], Self::provider_from_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    // ----------------------------------------------------------- conversations

    fn conversation_from_row(row: &Row<'_>) -> rusqlite::Result<Conversation> {
        Ok(Conversation {
            id: row.get("id")?,
            title: row.get("title")?,
            pinned: row.get::<_, i64>("pinned")? != 0,
            provider_id: row.get("provider_id")?,
            model_id: row.get("model_id")?,
            system_prompt: row.get("system_prompt")?,
            draft: row.get("draft")?,
            message_count: row.get::<_, i64>("message_count").unwrap_or(0) as u32,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    }

    const CONVERSATION_SELECT: &'static str = "SELECT c.*, (SELECT COUNT(*) FROM messages m WHERE m.conversation_id = c.id) AS message_count FROM conversations c";

    pub fn create_conversation(
        &mut self,
        provider_id: Option<&str>,
        model_id: Option<&str>,
        title: &str,
    ) -> Result<Conversation, AppError> {
        let mut id = uuid::Uuid::new_v4().to_string();
        if self.path == Path::new(":memory:") {
            id.insert_str(0, "temp:");
        }
        let now = now_iso();
        self.c()?.execute(
            "INSERT INTO conversations(id, title, pinned, provider_id, model_id, system_prompt, draft, created_at, updated_at)
             VALUES (?1, ?2, 0, ?3, ?4, '', '', ?5, ?5)",
            params![id, title, provider_id, model_id, now],
        )?;
        self.get_conversation(&id)
    }

    pub fn remove_turn(&mut self, cid: &str, mid: &str) -> Result<(), AppError> {
        let m = self.get_message(mid)?;
        if m.conversation_id != cid {
            return Err(AppError::new(ErrorKind::Storage, "消息与对话不匹配"));
        }
        let tx = self.cm()?.transaction()?;
        let end = if m.role == "user" {
            m.position + 1
        } else {
            m.position
        };
        tx.execute("DELETE FROM messages WHERE conversation_id=?1 AND (id=?2 OR (role='assistant' AND position=?3))",params![cid,mid,end])?;
        tx.execute(
            "UPDATE conversations SET updated_at=?1 WHERE id=?2",
            params![now_iso(), cid],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn fork_chat(
        &mut self,
        cid: &str,
        mid: &str,
        edit: bool,
    ) -> Result<Conversation, AppError> {
        let original = self.get_conversation(cid)?;
        let target = self.get_message(mid)?;
        if target.conversation_id != cid || (edit && target.role != "user") {
            return Err(AppError::new(ErrorKind::Storage, "无法创建分支"));
        }
        let history = self.get_messages(cid)?;
        let dest = uuid::Uuid::new_v4().to_string();
        let now = now_iso();
        let draft = if edit {
            target
                .active_version()
                .map(|v| v.content.as_str())
                .unwrap_or_default()
        } else {
            ""
        };
        let tx = self.cm()?.transaction()?;
        tx.execute("INSERT INTO conversations(id,title,provider_id,model_id,system_prompt,draft,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?7)",params![dest,format!("分支 · {}",original.title),original.provider_id,original.model_id,original.system_prompt,draft,now])?;
        for msg in history {
            if msg.position > target.position || (edit && msg.position == target.position) {
                break;
            }
            let Some(v) = msg.active_version() else {
                continue;
            };
            let id = uuid::Uuid::new_v4().to_string();
            let vid = uuid::Uuid::new_v4().to_string();
            tx.execute("INSERT INTO messages(id,conversation_id,role,position,active_version_id,created_at) VALUES(?1,?2,?3,?4,?5,?6)",params![id,dest,msg.role,msg.position,vid,now])?;
            tx.execute("INSERT INTO message_versions(id,message_id,seq,content,status,model_id,provider_id,provider_name,created_at) VALUES(?1,?2,1,?3,?4,?5,?6,?7,?8)",params![vid,id,v.content,v.status,v.model_id,v.provider_id,v.provider_name,now])?;
        }
        tx.commit()?;
        self.get_conversation(&dest)
    }
    pub fn get_conversation(&self, id: &str) -> Result<Conversation, AppError> {
        let sql = format!("{} WHERE c.id = ?1", Self::CONVERSATION_SELECT);
        self.c()?
            .query_row(&sql, params![id], Self::conversation_from_row)
            .optional()?
            .ok_or_else(|| AppError::config("找不到该对话，可能已被删除。", "请新建一个对话继续。"))
    }

    pub fn list_conversations(&self) -> Result<Vec<Conversation>, AppError> {
        let sql = format!(
            "{} ORDER BY c.pinned DESC, c.updated_at DESC, c.created_at DESC",
            Self::CONVERSATION_SELECT
        );
        let mut stmt = self.c()?.prepare(&sql)?;
        let rows = stmt.query_map([], Self::conversation_from_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn search_conversations(&self, query: &str) -> Result<Vec<Conversation>, AppError> {
        let needle = query.trim();
        if needle.is_empty() {
            return self.list_conversations();
        }
        let sql = format!(
            "{} WHERE instr(lower(c.title), lower(?1)) > 0
               OR EXISTS (
                 SELECT 1 FROM messages m JOIN message_versions v ON v.id = m.active_version_id
                 WHERE m.conversation_id = c.id AND instr(lower(v.content), lower(?1)) > 0
               )
             ORDER BY c.pinned DESC, c.updated_at DESC",
            Self::CONVERSATION_SELECT
        );
        let mut stmt = self.c()?.prepare(&sql)?;
        let rows = stmt.query_map(params![needle], Self::conversation_from_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn rename_conversation(&mut self, id: &str, title: &str) -> Result<(), AppError> {
        let clean = title.trim();
        if clean.is_empty() {
            return Err(AppError::config(
                "标题不能为空。",
                "请输入 1–80 个字符的标题。",
            ));
        }
        let clipped: String = clean.chars().take(80).collect();
        let changed = self.c()?.execute(
            "UPDATE conversations SET title = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, clipped, now_iso()],
        )?;
        if changed == 0 {
            return Err(AppError::config("找不到该对话。", "请刷新后重试。"));
        }
        Ok(())
    }

    pub fn set_pinned(&mut self, id: &str, pinned: bool) -> Result<(), AppError> {
        self.c()?.execute(
            "UPDATE conversations SET pinned = ?2 WHERE id = ?1",
            params![id, if pinned { 1 } else { 0 }],
        )?;
        Ok(())
    }

    pub fn set_system_prompt(&mut self, id: &str, prompt: &str) -> Result<(), AppError> {
        self.c()?.execute(
            "UPDATE conversations SET system_prompt = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, prompt.trim(), now_iso()],
        )?;
        Ok(())
    }

    pub fn set_conversation_provider(
        &mut self,
        id: &str,
        provider_id: Option<&str>,
        model_id: Option<&str>,
    ) -> Result<(), AppError> {
        self.c()?.execute(
            "UPDATE conversations SET provider_id = ?2, model_id = ?3 WHERE id = ?1",
            params![id, provider_id, model_id],
        )?;
        Ok(())
    }

    pub fn save_draft(&mut self, id: &str, draft: &str) -> Result<(), AppError> {
        self.c()?.execute(
            "UPDATE conversations SET draft = ?2 WHERE id = ?1",
            params![id, draft],
        )?;
        Ok(())
    }

    pub fn touch_conversation(&mut self, id: &str) -> Result<(), AppError> {
        self.c()?.execute(
            "UPDATE conversations SET updated_at = ?2 WHERE id = ?1",
            params![id, now_iso()],
        )?;
        Ok(())
    }

    pub fn delete_conversation(&mut self, id: &str) -> Result<(), AppError> {
        let tx = self.cm()?.transaction()?;
        // 外键级联会清理消息与版本；这里显式删除以兼容未开启外键的旧连接
        tx.execute(
            "DELETE FROM message_versions WHERE message_id IN (SELECT id FROM messages WHERE conversation_id = ?1)",
            params![id],
        )?;
        tx.execute(
            "DELETE FROM messages WHERE conversation_id = ?1",
            params![id],
        )?;
        tx.execute("DELETE FROM conversations WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    // ---------------------------------------------------------------- messages

    fn version_from_row(row: &Row<'_>) -> rusqlite::Result<MessageVersion> {
        Ok(MessageVersion {
            id: row.get("id")?,
            message_id: row.get("message_id")?,
            seq: row.get::<_, i64>("seq")? as u32,
            content: row.get("content")?,
            reasoning: row.get("reasoning")?,
            status: row.get("status")?,
            model_id: row.get("model_id")?,
            provider_id: row.get("provider_id")?,
            provider_name: row.get("provider_name")?,
            prompt_tokens: row
                .get::<_, Option<i64>>("prompt_tokens")?
                .map(|v| v.max(0) as u64),
            completion_tokens: row
                .get::<_, Option<i64>>("completion_tokens")?
                .map(|v| v.max(0) as u64),
            total_tokens: row
                .get::<_, Option<i64>>("total_tokens")?
                .map(|v| v.max(0) as u64),
            usage_reported: row.get::<_, i64>("usage_reported")? != 0,
            price_input: row.get("price_input")?,
            price_output: row.get("price_output")?,
            price_currency: row.get("price_currency")?,
            error_kind: row.get("error_kind")?,
            error_message: row.get("error_message")?,
            error_hint: row.get("error_hint")?,
            context_trimmed: row.get::<_, i64>("context_trimmed")? as u32,
            created_at: row.get("created_at")?,
        })
    }

    fn insert_version_row(
        conn: &Connection,
        version_id: &str,
        message_id: &str,
        seq: i64,
        new: &NewVersion,
        created_at: &str,
    ) -> Result<(), AppError> {
        conn.execute(
            "INSERT INTO message_versions(id, message_id, seq, content, reasoning, status, model_id, provider_id,
                    provider_name, price_input, price_output, price_currency, context_trimmed, request_id, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
            params![
                version_id,
                message_id,
                seq,
                new.content,
                new.reasoning,
                new.status,
                new.model_id,
                new.provider_id,
                new.provider_name,
                new.price_input,
                new.price_output,
                new.price_currency,
                new.context_trimmed as i64,
                new.request_id,
                created_at,
            ],
        )?;
        Ok(())
    }

    pub fn add_message(
        &mut self,
        conversation_id: &str,
        role: &str,
        new: &NewVersion,
    ) -> Result<Message, AppError> {
        let message_id = uuid::Uuid::new_v4().to_string();
        let version_id = uuid::Uuid::new_v4().to_string();
        let now = now_iso();
        {
            let tx = self.cm()?.transaction()?;
            let position: i64 = tx.query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM messages WHERE conversation_id = ?1",
                params![conversation_id],
                |row| row.get(0),
            )?;
            tx.execute(
                "INSERT INTO messages(id, conversation_id, role, position, active_version_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![message_id, conversation_id, role, position, version_id, now],
            )?;
            Self::insert_version_row(&tx, &version_id, &message_id, 1, new, &now)?;
            tx.execute(
                "UPDATE conversations SET updated_at = ?2 WHERE id = ?1",
                params![conversation_id, now],
            )?;
            tx.commit()?;
        }
        self.get_message(&message_id)
    }

    pub fn append_version(
        &mut self,
        message_id: &str,
        new: &NewVersion,
    ) -> Result<Message, AppError> {
        let now = now_iso();
        let version_id = uuid::Uuid::new_v4().to_string();
        {
            let tx = self.cm()?.transaction()?;
            let exists: Option<String> = tx
                .query_row(
                    "SELECT conversation_id FROM messages WHERE id = ?1",
                    params![message_id],
                    |row| row.get(0),
                )
                .optional()?;
            let conversation_id = exists.ok_or_else(|| {
                AppError::config("找不到要重新生成的消息。", "请刷新对话后重试。")
            })?;
            let seq: i64 = tx.query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM message_versions WHERE message_id = ?1",
                params![message_id],
                |row| row.get(0),
            )?;
            Self::insert_version_row(&tx, &version_id, message_id, seq, new, &now)?;
            tx.execute(
                "UPDATE messages SET active_version_id = ?2 WHERE id = ?1",
                params![message_id, version_id],
            )?;
            tx.execute(
                "UPDATE conversations SET updated_at = ?2 WHERE id = ?1",
                params![conversation_id, now],
            )?;
            tx.commit()?;
        }
        self.get_message(message_id)
    }

    pub fn get_message(&self, message_id: &str) -> Result<Message, AppError> {
        let mut message = self
            .c()?
            .query_row(
                "SELECT * FROM messages WHERE id = ?1",
                params![message_id],
                |row| {
                    Ok(Message {
                        id: row.get("id")?,
                        conversation_id: row.get("conversation_id")?,
                        role: row.get("role")?,
                        position: row.get("position")?,
                        active_version_id: row.get("active_version_id")?,
                        created_at: row.get("created_at")?,
                        versions: Vec::new(),
                    })
                },
            )
            .optional()?
            .ok_or_else(|| AppError::config("找不到该消息。", "请刷新对话后重试。"))?;
        let mut stmt = self
            .c()?
            .prepare("SELECT * FROM message_versions WHERE message_id = ?1 ORDER BY seq ASC")?;
        let rows = stmt.query_map(params![message_id], Self::version_from_row)?;
        for row in rows {
            message.versions.push(row?);
        }
        Ok(message)
    }

    pub fn get_messages(&self, conversation_id: &str) -> Result<Vec<Message>, AppError> {
        let mut stmt = self.c()?.prepare(
            "SELECT * FROM messages WHERE conversation_id = ?1 ORDER BY position ASC, created_at ASC",
        )?;
        let mut messages: Vec<Message> = Vec::new();
        let rows = stmt.query_map(params![conversation_id], |row| {
            Ok(Message {
                id: row.get("id")?,
                conversation_id: row.get("conversation_id")?,
                role: row.get("role")?,
                position: row.get("position")?,
                active_version_id: row.get("active_version_id")?,
                created_at: row.get("created_at")?,
                versions: Vec::new(),
            })
        })?;
        for row in rows {
            messages.push(row?);
        }
        let mut vstmt = self.c()?.prepare(
            "SELECT v.* FROM message_versions v JOIN messages m ON m.id = v.message_id
             WHERE m.conversation_id = ?1 ORDER BY v.seq ASC",
        )?;
        let vrows = vstmt.query_map(params![conversation_id], Self::version_from_row)?;
        let mut grouped: BTreeMap<String, Vec<MessageVersion>> = BTreeMap::new();
        for row in vrows {
            let version = row?;
            grouped
                .entry(version.message_id.clone())
                .or_default()
                .push(version);
        }
        for message in &mut messages {
            if let Some(versions) = grouped.remove(&message.id) {
                message.versions = versions;
            }
        }
        Ok(messages)
    }

    pub fn set_active_version(
        &mut self,
        message_id: &str,
        version_id: &str,
    ) -> Result<Message, AppError> {
        let belongs: Option<i64> = self
            .c()?
            .query_row(
                "SELECT 1 FROM message_versions WHERE id = ?1 AND message_id = ?2",
                params![version_id, message_id],
                |row| row.get(0),
            )
            .optional()?;
        if belongs.is_none() {
            return Err(AppError::config(
                "找不到要切换的版本。",
                "请刷新对话后重试。",
            ));
        }
        self.c()?.execute(
            "UPDATE messages SET active_version_id = ?2 WHERE id = ?1",
            params![message_id, version_id],
        )?;
        self.get_message(message_id)
    }

    pub fn get_version(&self, version_id: &str) -> Result<MessageVersion, AppError> {
        self.c()?
            .query_row(
                "SELECT * FROM message_versions WHERE id = ?1",
                params![version_id],
                Self::version_from_row,
            )
            .optional()?
            .ok_or_else(|| AppError::new(ErrorKind::Storage, "找不到对应的消息版本。"))
    }

    pub fn update_version_progress(
        &self,
        version_id: &str,
        content: &str,
        reasoning: Option<&str>,
    ) -> Result<(), AppError> {
        self.c()?.execute(
            "UPDATE message_versions SET content = ?2, reasoning = ?3 WHERE id = ?1",
            params![version_id, content, reasoning],
        )?;
        Ok(())
    }

    pub fn finalize_version(
        &self,
        version_id: &str,
        fin: &VersionFinal,
    ) -> Result<MessageVersion, AppError> {
        self.c()?.execute(
            "UPDATE message_versions SET content=?2, reasoning=?3, status=?4, prompt_tokens=?5, completion_tokens=?6,
                    total_tokens=?7, usage_reported=?8, error_kind=?9, error_message=?10, error_hint=?11
             WHERE id=?1",
            params![
                version_id,
                fin.content,
                fin.reasoning,
                fin.status,
                fin.prompt_tokens.map(|v| v as i64),
                fin.completion_tokens.map(|v| v as i64),
                fin.total_tokens.map(|v| v as i64),
                if fin.usage_reported { 1 } else { 0 },
                fin.error_kind,
                fin.error_message,
                fin.error_hint,
            ],
        )?;
        self.get_version(version_id)
    }

    /// 组装请求上下文：只取每条消息当前选中的版本，按位置升序。
    pub fn context_messages(
        &self,
        conversation_id: &str,
        before_position: Option<i64>,
    ) -> Result<Vec<ChatMessage>, AppError> {
        let mut stmt = self.c()?.prepare(
            "SELECT m.role, v.content, v.status FROM messages m
             JOIN message_versions v ON v.id = m.active_version_id
             WHERE m.conversation_id = ?1 AND (?2 IS NULL OR m.position < ?2)
             ORDER BY m.position ASC",
        )?;
        let rows = stmt.query_map(params![conversation_id, before_position], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (role, content, status) = row?;
            // 空的、失败的、仍在生成或异常中断的残缺回答都不进入后续上下文
            if role == "assistant"
                && (content.trim().is_empty()
                    || status == STATUS_ERROR
                    || status == STATUS_STREAMING
                    || status == STATUS_INTERRUPTED)
            {
                continue;
            }
            if content.is_empty() && role == "user" {
                continue;
            }
            out.push(ChatMessage { role, content });
        }
        Ok(out)
    }

    // ------------------------------------------------------------------ usage

    pub fn usage_summary(&self, period: &str) -> Result<UsageSummary, AppError> {
        let now = Local::now();
        let month_prefix = now.format("%Y-%m").to_string();
        let mut stmt = self.c()?.prepare(
            "SELECT c.id AS conversation_id, c.title AS conversation_title, v.provider_id, v.provider_name,
                    v.model_id, v.created_at, v.prompt_tokens, v.completion_tokens, v.total_tokens,
                    v.usage_reported, v.price_input, v.price_output, v.price_currency
             FROM message_versions v
             JOIN messages m ON m.id = v.message_id
             JOIN conversations c ON c.id = m.conversation_id
             WHERE m.role = 'assistant' AND v.status IN ('complete','stopped','interrupted','error')
             ORDER BY v.created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(UsageRecord {
                conversation_id: row.get(0)?,
                conversation_title: row.get(1)?,
                provider_id: row.get(2)?,
                provider_name: row.get(3)?,
                model_id: row.get(4)?,
                created_at: row.get(5)?,
                prompt_tokens: row.get::<_, Option<i64>>(6)?.map(|v| v.max(0) as u64),
                completion_tokens: row.get::<_, Option<i64>>(7)?.map(|v| v.max(0) as u64),
                total_tokens: row.get::<_, Option<i64>>(8)?.map(|v| v.max(0) as u64),
                usage_reported: row.get::<_, i64>(9)? != 0,
                price_input: row.get(10)?,
                price_output: row.get(11)?,
                price_currency: row.get(12)?,
            })
        })?;

        let mut totals = Accumulator::default();
        let mut by_model: BTreeMap<String, (String, Accumulator)> = BTreeMap::new();
        let mut by_conv: BTreeMap<String, (String, Accumulator)> = BTreeMap::new();
        let mut by_month: BTreeMap<String, Accumulator> = BTreeMap::new();
        let mut earliest = String::new();

        for row in rows {
            let record = row?;
            if earliest.is_empty() || record.created_at < earliest {
                earliest = record.created_at.clone();
            }
            let month = record.created_at.chars().take(7).collect::<String>();
            let in_period = period != "month" || month == month_prefix;
            let provider_id = record.provider_id.clone().unwrap_or_default();
            let provider_name = record
                .provider_name
                .clone()
                .unwrap_or_else(|| "未知服务商".to_string());
            let model_id = record
                .model_id
                .clone()
                .unwrap_or_else(|| "未知模型".to_string());
            let model_key = format!("{provider_id}|{model_id}");
            let model_label = format!("{provider_name} · {model_id}");
            let month_acc = by_month.entry(month.clone()).or_default();
            month_acc.add(
                record.prompt_tokens,
                record.completion_tokens,
                record.total_tokens,
                record.usage_reported,
                record.price_input,
                record.price_output,
                record.price_currency.as_deref(),
            );
            if !in_period {
                continue;
            }
            totals.add(
                record.prompt_tokens,
                record.completion_tokens,
                record.total_tokens,
                record.usage_reported,
                record.price_input,
                record.price_output,
                record.price_currency.as_deref(),
            );
            by_model
                .entry(model_key)
                .or_insert_with(|| (model_label, Accumulator::default()))
                .1
                .add(
                    record.prompt_tokens,
                    record.completion_tokens,
                    record.total_tokens,
                    record.usage_reported,
                    record.price_input,
                    record.price_output,
                    record.price_currency.as_deref(),
                );
            by_conv
                .entry(record.conversation_id.clone())
                .or_insert_with(|| (record.conversation_title.clone(), Accumulator::default()))
                .1
                .add(
                    record.prompt_tokens,
                    record.completion_tokens,
                    record.total_tokens,
                    record.usage_reported,
                    record.price_input,
                    record.price_output,
                    record.price_currency.as_deref(),
                );
        }

        let mut by_model_rows: Vec<UsageRow> = by_model
            .into_iter()
            .map(|(key, (label, acc))| acc.into_row(key, label))
            .collect();
        by_model_rows.sort_by(|a, b| {
            b.total_tokens
                .cmp(&a.total_tokens)
                .then(a.label.cmp(&b.label))
        });

        let mut by_conv_rows: Vec<UsageRow> = by_conv
            .into_iter()
            .map(|(key, (label, acc))| acc.into_row(key, label))
            .collect();
        by_conv_rows.sort_by(|a, b| b.requests.cmp(&a.requests).then(a.label.cmp(&b.label)));

        let mut by_month_rows: Vec<UsageRow> = by_month
            .into_iter()
            .map(|(month, acc)| {
                let label = month_label(&month);
                acc.into_row(month, label)
            })
            .collect();
        by_month_rows.sort_by(|a, b| b.key.cmp(&a.key));

        let from = if period == "month" {
            format!("{month_prefix}-01")
        } else {
            earliest.chars().take(10).collect()
        };
        let to = now.format("%Y-%m-%d").to_string();
        Ok(UsageSummary {
            period: period.to_string(),
            from,
            to,
            totals: totals.into_row("total", "全部"),
            by_model: by_model_rows,
            by_conversation: by_conv_rows,
            by_month: by_month_rows,
        })
    }

    // ----------------------------------------------------------------- prices

    pub fn set_price(&self, price: &ModelPrice) -> Result<(), AppError> {
        self.c()?.execute(
            "INSERT INTO model_prices(provider_id, model_id, input_per_million, output_per_million, currency, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(provider_id, model_id) DO UPDATE SET
               input_per_million = excluded.input_per_million,
               output_per_million = excluded.output_per_million,
               currency = excluded.currency,
               updated_at = excluded.updated_at",
            params![
                price.provider_id,
                price.model_id,
                price.input_per_million,
                price.output_per_million,
                price.currency,
                price.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn delete_price(&self, provider_id: &str, model_id: &str) -> Result<(), AppError> {
        self.c()?.execute(
            "DELETE FROM model_prices WHERE provider_id = ?1 AND model_id = ?2",
            params![provider_id, model_id],
        )?;
        Ok(())
    }

    pub fn get_price(
        &self,
        provider_id: &str,
        model_id: &str,
    ) -> Result<Option<ModelPrice>, AppError> {
        let price = self
            .c()?
            .query_row(
                "SELECT * FROM model_prices WHERE provider_id = ?1 AND model_id = ?2",
                params![provider_id, model_id],
                Self::price_from_row,
            )
            .optional()?;
        Ok(price)
    }

    fn price_from_row(row: &Row<'_>) -> rusqlite::Result<ModelPrice> {
        Ok(ModelPrice {
            provider_id: row.get("provider_id")?,
            model_id: row.get("model_id")?,
            input_per_million: row.get("input_per_million")?,
            output_per_million: row.get("output_per_million")?,
            currency: row.get("currency")?,
            updated_at: row.get("updated_at")?,
        })
    }

    pub fn list_prices(&self) -> Result<Vec<ModelPrice>, AppError> {
        let mut stmt = self
            .c()?
            .prepare("SELECT * FROM model_prices ORDER BY provider_id, model_id")?;
        let rows = stmt.query_map([], Self::price_from_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// 需要展示价格设置的模型：当前服务商配置过的模型 + 历史消息里出现过的模型。
    pub fn known_models(&self) -> Result<Vec<KnownModel>, AppError> {
        let mut map: BTreeMap<(String, String), KnownModel> = BTreeMap::new();
        let providers = self.list_providers()?;
        for provider in &providers {
            let mut models = vec![provider.model_id.clone()];
            models.extend(provider.models.iter().cloned());
            models.retain(|m| !m.trim().is_empty());
            models.sort();
            models.dedup();
            for model_id in models {
                map.entry((provider.id.clone(), model_id.clone()))
                    .or_insert(KnownModel {
                        provider_id: provider.id.clone(),
                        provider_name: provider.name.clone(),
                        model_id,
                        price: None,
                    });
            }
        }
        let mut stmt = self.c()?.prepare(
            "SELECT DISTINCT v.provider_id, v.provider_name, v.model_id FROM message_versions v
             JOIN messages m ON m.id = v.message_id WHERE m.role = 'assistant'",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?;
        for row in rows {
            let (provider_id, provider_name, model_id) = row?;
            let Some(model_id) = model_id else { continue };
            let provider_id = provider_id.unwrap_or_default();
            let provider_name = provider_name.unwrap_or_else(|| "未知服务商".to_string());
            map.entry((provider_id.clone(), model_id.clone()))
                .or_insert(KnownModel {
                    provider_id,
                    provider_name,
                    model_id,
                    price: None,
                });
        }
        let prices: BTreeMap<(String, String), ModelPrice> = self
            .list_prices()?
            .into_iter()
            .map(|p| ((p.provider_id.clone(), p.model_id.clone()), p))
            .collect();
        let mut out: Vec<KnownModel> = map
            .into_iter()
            .map(|((provider_id, model_id), mut model)| {
                model.price = prices.get(&(provider_id, model_id)).cloned();
                model
            })
            .collect();
        out.sort_by(|a, b| {
            a.provider_name
                .cmp(&b.provider_name)
                .then(a.model_id.cmp(&b.model_id))
        });
        Ok(out)
    }

    // ------------------------------------------------------------------- info

    pub fn data_info(&self) -> Result<DataInfo, AppError> {
        let conn = self.c()?;
        let count = |table: &str| -> Result<u64, AppError> {
            let sql = format!("SELECT COUNT(*) FROM {table}");
            Ok(conn.query_row(&sql, [], |row| row.get::<_, i64>(0))? as u64)
        };
        let size_bytes = fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        Ok(DataInfo {
            db_path: self.path.to_string_lossy().to_string(),
            size_bytes,
            conversations: count("conversations")?,
            messages: count("messages")?,
            providers: count("providers")?,
            schema_version: SCHEMA_VERSION,
        })
    }

    // ------------------------------------------------------------ backup/restore

    pub fn backup_to(&self, dest: &Path) -> Result<BackupInfo, AppError> {
        if let Some(parent) = dest.parent() {
            if !parent.exists() {
                return Err(AppError::config(
                    "备份目标目录不存在。",
                    "请选择一个已存在的文件夹。",
                ));
            }
        }
        if dest.exists() {
            fs::remove_file(dest)?;
        }
        let dest_text = dest.to_string_lossy().to_string();
        self.c()?.execute("VACUUM INTO ?1", params![dest_text])?;
        let size_bytes = fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
        Ok(BackupInfo {
            path: dest_text,
            size_bytes,
            created_at: now_iso(),
        })
    }

    /// 校验备份文件：SQLite 头、integrity_check、数据结构版本与必需的表。
    pub fn validate_backup(path: &Path) -> Result<i64, AppError> {
        let invalid = |detail: &str| {
            AppError::config(
                format!("备份文件无效：{detail}"),
                "请选择由 YuAI「导出备份快照」生成的 .sqlite 文件。",
            )
        };
        if !path.is_file() {
            return Err(invalid("文件不存在"));
        }
        let header = fs::read(path).map_err(AppError::storage)?;
        if header.len() < 100 || &header[..16] != b"SQLite format 3\0" {
            return Err(invalid("不是 SQLite 数据库"));
        }
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| invalid("无法打开数据库"))?;
        let integrity: String = conn
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .map_err(|_| invalid("完整性检查失败"))?;
        if !integrity.eq_ignore_ascii_case("ok") {
            return Err(invalid("完整性检查未通过"));
        }
        let version: String = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .map_err(|_| invalid("缺少数据结构版本信息"))?;
        let version: i64 = version
            .parse()
            .map_err(|_| invalid("数据结构版本无法识别"))?;
        if version <= 0 || version > SCHEMA_VERSION {
            return Err(invalid("数据结构版本不受支持"));
        }
        for table in [
            "providers",
            "conversations",
            "messages",
            "message_versions",
            "settings",
        ] {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    params![table],
                    |row| row.get(0),
                )
                .map_err(|_| invalid("无法读取数据表"))?;
            if exists == 0 {
                return Err(invalid("缺少必要的数据表"));
            }
        }
        Ok(version)
    }

    /// 恢复前自动把当前数据快照到同目录，再替换数据库文件。
    pub fn restore_from(&mut self, src: &Path) -> Result<RestoreOutcome, AppError> {
        Self::validate_backup(src)?;
        let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
        let parent = self
            .path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let pre = parent.join(format!("yuai-pre-restore-{stamp}.sqlite"));
        self.backup_to(&pre)?;

        if let Some(conn) = &self.conn {
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }
        self.conn = None;
        let wal = PathBuf::from(format!("{}-wal", self.path.display()));
        let shm = PathBuf::from(format!("{}-shm", self.path.display()));
        let _ = fs::remove_file(&wal);
        let _ = fs::remove_file(&shm);
        fs::copy(src, &self.path)?;
        self.reopen()?;
        let info = self.data_info()?;
        Ok(RestoreOutcome {
            restored_from: src.to_string_lossy().to_string(),
            pre_restore_backup: pre.to_string_lossy().to_string(),
            conversations: info.conversations,
            messages: info.messages,
        })
    }

    /// 清空全部本地业务数据（保留数据结构版本）。密钥由调用方通过凭据存储清理。
    pub fn clear_all(&mut self) -> Result<(), AppError> {
        {
            let tx = self.cm()?.transaction()?;
            tx.execute("DELETE FROM message_versions", [])?;
            tx.execute("DELETE FROM messages", [])?;
            tx.execute("DELETE FROM conversations", [])?;
            tx.execute("DELETE FROM providers", [])?;
            tx.execute("DELETE FROM model_prices", [])?;
            tx.execute("DELETE FROM settings", [])?;
            tx.commit()?;
        }
        let _ = self.c()?.execute_batch("VACUUM");
        Ok(())
    }
}

fn month_label(month: &str) -> String {
    let mut parts = month.split('-');
    match (parts.next(), parts.next()) {
        (Some(year), Some(mon)) => format!("{year} 年 {} 月", mon.trim_start_matches('0')),
        _ => month.to_string(),
    }
}

struct UsageRecord {
    conversation_id: String,
    conversation_title: String,
    provider_id: Option<String>,
    provider_name: Option<String>,
    model_id: Option<String>,
    created_at: String,
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    total_tokens: Option<u64>,
    usage_reported: bool,
    price_input: Option<f64>,
    price_output: Option<f64>,
    price_currency: Option<String>,
}
