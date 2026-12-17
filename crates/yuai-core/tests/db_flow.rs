//! 本地数据层联调：对话、消息版本、检索、用量估算、备份恢复与重启恢复。

use std::fs;
use yuai_core::db::Store;
use yuai_core::error::ErrorKind;
use yuai_core::models::{
    ModelPrice, NewVersion, Preset, Provider, ProviderCaps, VersionFinal, STATUS_COMPLETE,
    STATUS_ERROR, STATUS_INTERRUPTED, STATUS_STOPPED, STATUS_STREAMING,
};

fn provider(id: &str, name: &str, preset: Preset, model: &str) -> Provider {
    Provider {
        id: id.into(),
        name: name.into(),
        preset: preset.clone(),
        base_url: preset.default_base_url().to_string(),
        model_id: model.into(),
        models: vec![model.into()],
        caps: ProviderCaps::for_preset(&preset),
        key_configured: true,
        key_masked: Some("sk-••••••abcd".into()),
        last_checked_at: None,
        last_check: None,
        created_at: "2025-01-01T00:00:00.000+08:00".into(),
        updated_at: "2025-01-01T00:00:00.000+08:00".into(),
    }
}

fn tmpdir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("yuai-test-{name}-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn versions_usage_and_price_snapshots_survive_reopen() {
    let dir = tmpdir("usage");
    let db_path = dir.join("yuai.sqlite");
    let mut store = Store::open(&db_path).expect("open");
    store
        .insert_provider(&provider(
            "p-ds",
            "DeepSeek",
            Preset::Deepseek,
            "deepseek-chat",
        ))
        .unwrap();

    let conv = store
        .create_conversation(Some("p-ds"), Some("deepseek-chat"), "新对话")
        .unwrap();
    store
        .set_system_prompt(&conv.id, "你是严谨的中文助手。")
        .unwrap();
    store.save_draft(&conv.id, "还没写完的草稿").unwrap();

    store
        .add_message(
            &conv.id,
            "user",
            &NewVersion::text_user("请解释一下潮汐锁定的成因"),
        )
        .unwrap();

    // 第一次请求时还没有设置单价，因此没有单价快照
    let mut first = NewVersion::empty_assistant(STATUS_STREAMING);
    first.model_id = Some("deepseek-chat".into());
    first.provider_id = Some("p-ds".into());
    first.provider_name = Some("DeepSeek".into());
    let assistant = store.add_message(&conv.id, "assistant", &first).unwrap();
    let v1_id = assistant.versions[0].id.clone();
    store
        .update_version_progress(&v1_id, "潮汐锁定是指……", None)
        .unwrap();
    store
        .finalize_version(
            &v1_id,
            &VersionFinal {
                content: "潮汐锁定是指卫星的自转周期与公转周期相同。".into(),
                reasoning: Some("先解释定义，再举例。".into()),
                status: STATUS_COMPLETE.into(),
                prompt_tokens: Some(1_000_000),
                completion_tokens: Some(500_000),
                total_tokens: Some(1_500_000),
                usage_reported: true,
                error_kind: None,
                error_message: None,
                error_hint: None,
            },
        )
        .unwrap();

    // 重新生成：追加新版本，旧版本保留；这次请求已经带有单价快照（2 元 / 8 元 每百万 Token）
    let mut second = first.clone();
    second.content.clear();
    second.status = STATUS_STREAMING.into();
    second.request_id = Some("req-2".into());
    second.price_input = Some(2.0);
    second.price_output = Some(8.0);
    second.price_currency = Some("CNY".into());
    let with_second = store.append_version(&assistant.id, &second).unwrap();
    assert_eq!(with_second.versions.len(), 2);
    let v2_id = with_second.versions[1].id.clone();
    assert_eq!(
        with_second.active_version_id.as_deref(),
        Some(v2_id.as_str())
    );
    store
        .finalize_version(
            &v2_id,
            &VersionFinal {
                content: "更简短的答案：自转与公转同步。".into(),
                reasoning: None,
                status: STATUS_STOPPED.into(),
                prompt_tokens: Some(1_000_000),
                completion_tokens: Some(100_000),
                total_tokens: Some(1_100_000),
                usage_reported: true,
                error_kind: None,
                error_message: None,
                error_hint: None,
            },
        )
        .unwrap();

    // 上下文只使用当前激活版本（系统提示词由发送流程单独拼接）
    let context = store.context_messages(&conv.id, None).unwrap();
    assert_eq!(context.len(), 2);
    assert_eq!(context[0].role, "user");
    assert_eq!(context[0].content, "请解释一下潮汐锁定的成因");
    assert_eq!(context[1].role, "assistant");
    assert_eq!(context[1].content, "更简短的答案：自转与公转同步。");

    // 切回第一版后，上下文随之切换
    let switched = store.set_active_version(&assistant.id, &v1_id).unwrap();
    assert_eq!(switched.active_version_id.as_deref(), Some(v1_id.as_str()));
    let context = store.context_messages(&conv.id, None).unwrap();
    assert_eq!(
        context[1].content,
        "潮汐锁定是指卫星的自转周期与公转周期相同。"
    );
    // 只取指定位置之前的上下文（重新生成助手回复时传入该回复的位置，只保留此前的内容）
    let before = store
        .context_messages(&conv.id, Some(assistant.position))
        .unwrap();
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].role, "user");
    assert_eq!(before[0].content, "请解释一下潮汐锁定的成因");

    // 一个未返回用量、也没有单价的回答，用于验证「无法估算」而不是 0 元
    let conv2 = store
        .create_conversation(Some("p-ds"), Some("deepseek-chat"), "无用量对话")
        .unwrap();
    store
        .add_message(&conv2.id, "user", &NewVersion::text_user("你好"))
        .unwrap();
    let mut unknown = NewVersion::empty_assistant(STATUS_STREAMING);
    unknown.model_id = Some("deepseek-chat".into());
    unknown.provider_id = Some("p-ds".into());
    unknown.provider_name = Some("DeepSeek".into());
    let msg2 = store.add_message(&conv2.id, "assistant", &unknown).unwrap();
    store
        .finalize_version(
            &msg2.versions[0].id,
            &VersionFinal {
                content: "你好，有什么可以帮你？".into(),
                reasoning: None,
                status: STATUS_COMPLETE.into(),
                prompt_tokens: None,
                completion_tokens: None,
                total_tokens: None,
                usage_reported: false,
                error_kind: None,
                error_message: None,
                error_hint: None,
            },
        )
        .unwrap();

    // 关闭并重新打开，数据仍在
    store.close();
    let mut reopened = Store::open(&db_path).unwrap();
    let detail = reopened.get_messages(&conv.id).unwrap();
    assert_eq!(detail.len(), 2);
    let assistant_msg = detail.iter().find(|m| m.role == "assistant").unwrap();
    assert_eq!(assistant_msg.versions.len(), 2);
    assert_eq!(assistant_msg.active_version().unwrap().seq, 1);
    assert_eq!(
        reopened.get_conversation(&conv.id).unwrap().draft,
        "还没写完的草稿"
    );
    assert_eq!(
        reopened.get_conversation(&conv.id).unwrap().system_prompt,
        "你是严谨的中文助手。"
    );

    let summary = reopened.usage_summary("all").unwrap();
    assert_eq!(summary.totals.requests, 3);
    assert_eq!(summary.totals.prompt_tokens, 2_000_000);
    assert_eq!(summary.totals.completion_tokens, 600_000);
    assert_eq!(summary.totals.missing_usage, 1);
    assert_eq!(
        summary.totals.unknown_cost, 2,
        "缺用量的 1 次 + 缺单价的 1 次（v1 没有单价快照）"
    );
    // v2：1,000,000 输入 × 2 元/百万 + 100,000 输出 × 8 元/百万 = 2 + 0.8 = 2.8 元
    let cny = summary
        .totals
        .costs
        .iter()
        .find(|c| c.currency == "CNY")
        .expect("CNY 费用");
    assert!(
        (cny.amount - 2.8).abs() < 1e-9,
        "实际 CNY 费用 {}",
        cny.amount
    );
    assert_eq!(summary.by_model.len(), 1);
    assert_eq!(summary.by_model[0].key, "p-ds|deepseek-chat");
    assert_eq!(summary.by_conversation.len(), 2);
    assert_eq!(summary.by_month.len(), 1);

    // 设置单价后，仅影响之后的新请求（快照不回溯）
    reopened
        .set_price(&ModelPrice {
            provider_id: "p-ds".into(),
            model_id: "deepseek-chat".into(),
            input_per_million: 4.0,
            output_per_million: 16.0,
            currency: "CNY".into(),
            updated_at: String::new(),
        })
        .unwrap();
    let price = reopened
        .get_price("p-ds", "deepseek-chat")
        .unwrap()
        .expect("price");
    assert_eq!(price.input_per_million, 4.0);
    let known = reopened.known_models().unwrap();
    assert!(known
        .iter()
        .any(|m| m.model_id == "deepseek-chat" && m.price.is_some()));

    // 新建请求按新单价计费
    let conv3 = reopened
        .create_conversation(Some("p-ds"), Some("deepseek-chat"), "新单价")
        .unwrap();
    reopened
        .add_message(&conv3.id, "user", &NewVersion::text_user("再来一次"))
        .unwrap();
    let mut nv = NewVersion::empty_assistant(STATUS_STREAMING);
    nv.model_id = Some("deepseek-chat".into());
    nv.provider_id = Some("p-ds".into());
    nv.price_input = Some(4.0);
    nv.price_output = Some(16.0);
    nv.price_currency = Some("CNY".into());
    let m3 = reopened.add_message(&conv3.id, "assistant", &nv).unwrap();
    reopened
        .finalize_version(
            &m3.versions[0].id,
            &VersionFinal {
                content: "好的".into(),
                reasoning: None,
                status: STATUS_COMPLETE.into(),
                prompt_tokens: Some(1_000_000),
                completion_tokens: Some(0),
                total_tokens: Some(1_000_000),
                usage_reported: true,
                error_kind: None,
                error_message: None,
                error_hint: None,
            },
        )
        .unwrap();
    let summary = reopened.usage_summary("all").unwrap();
    let cny = summary
        .totals
        .costs
        .iter()
        .find(|c| c.currency == "CNY")
        .unwrap();
    assert!(
        (cny.amount - 6.8).abs() < 1e-9,
        "实际 CNY 费用 {}",
        cny.amount
    );
    // 月份统计与总量一致
    assert_eq!(summary.by_month[0].requests, summary.totals.requests);

    // 错误回答也计入请求次数，但未返回用量时记为缺失
    let conv4 = reopened
        .create_conversation(None, None, "失败对话")
        .unwrap();
    reopened
        .add_message(&conv4.id, "user", &NewVersion::text_user("会失败的问题"))
        .unwrap();
    let mut bad = NewVersion::empty_assistant(STATUS_STREAMING);
    bad.model_id = Some("deepseek-chat".into());
    let bad_msg = reopened.add_message(&conv4.id, "assistant", &bad).unwrap();
    reopened
        .finalize_version(
            &bad_msg.versions[0].id,
            &VersionFinal {
                content: "已生成的一部分".into(),
                reasoning: None,
                status: STATUS_ERROR.into(),
                prompt_tokens: None,
                completion_tokens: None,
                total_tokens: None,
                usage_reported: false,
                error_kind: Some("rate_limit".into()),
                error_message: Some("请求过于频繁".into()),
                error_hint: Some("稍后重试".into()),
            },
        )
        .unwrap();
    let failed = reopened.get_messages(&conv4.id).unwrap();
    let v = failed[1].active_version().unwrap();
    assert_eq!(v.status, STATUS_ERROR);
    assert_eq!(v.error_kind.as_deref(), Some("rate_limit"));
    assert_eq!(v.content, "已生成的一部分");
    let summary = reopened.usage_summary("all").unwrap();
    assert_eq!(summary.totals.requests, 5);
    assert_eq!(summary.totals.missing_usage, 2);

    drop(reopened);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn search_rename_pin_and_delete_cleanup() {
    let dir = tmpdir("search");
    let mut store = Store::open(dir.join("yuai.sqlite")).unwrap();
    store
        .insert_provider(&provider(
            "p1",
            "DeepSeek",
            Preset::Deepseek,
            "deepseek-chat",
        ))
        .unwrap();

    let a = store
        .create_conversation(Some("p1"), Some("deepseek-chat"), "新对话")
        .unwrap();
    let b = store
        .create_conversation(Some("p1"), Some("deepseek-chat"), "量子计算入门")
        .unwrap();
    let c = store
        .create_conversation(Some("p1"), Some("deepseek-chat"), "周报润色")
        .unwrap();

    store
        .add_message(
            &a.id,
            "user",
            &NewVersion::text_user("帮我写一段介绍潮汐锁定的文字"),
        )
        .unwrap();
    store
        .add_message(
            &a.id,
            "user",
            &NewVersion::text_user("再短一些，控制在 100 字以内"),
        )
        .unwrap();
    store.rename_conversation(&a.id, "潮汐锁定介绍").unwrap();

    // 中文子串检索：标题与消息内容都可命中，大小写不敏感
    assert_eq!(store.search_conversations("潮汐").unwrap().len(), 1);
    assert_eq!(store.search_conversations("潮汐锁定").unwrap()[0].id, a.id);
    assert_eq!(store.search_conversations("100 字").unwrap()[0].id, a.id);
    assert_eq!(store.search_conversations("量子").unwrap()[0].id, b.id);
    assert_eq!(store.search_conversations("QUANTUM").unwrap().len(), 0);
    assert!(store
        .search_conversations("不存在的关键词")
        .unwrap()
        .is_empty());
    // 空白查询等价于不过滤，返回全部会话
    assert_eq!(store.search_conversations("   ").unwrap().len(), 3);

    // 重命名：去空白并截断到 80 字符；空标题被拒绝
    let long = "标".repeat(120);
    store
        .rename_conversation(&b.id, &format!("  {long}  "))
        .unwrap();
    assert_eq!(
        store.get_conversation(&b.id).unwrap().title.chars().count(),
        80
    );
    let err = store.rename_conversation(&b.id, "   ").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Config);

    // 置顶
    store.set_pinned(&c.id, true).unwrap();
    let pinned: Vec<String> = store
        .list_conversations()
        .unwrap()
        .into_iter()
        .filter(|x| x.pinned)
        .map(|x| x.id)
        .collect();
    assert_eq!(pinned, vec![c.id.clone()]);

    // 删除会话会同时清理消息与版本
    let before = store.data_info().unwrap();
    assert_eq!(before.conversations, 3);
    assert_eq!(before.messages, 2);
    store.delete_conversation(&a.id).unwrap();
    let after = store.data_info().unwrap();
    assert_eq!(after.conversations, 2);
    assert_eq!(after.messages, 0);
    assert!(store.get_conversation(&a.id).is_err());

    // 删除服务商：会话保留但不再引用该服务商
    store.delete_provider("p1").unwrap();
    assert!(store.list_providers().unwrap().is_empty());
    let conv_b = store.get_conversation(&b.id).unwrap();
    assert!(conv_b.provider_id.is_none());
    assert_eq!(store.get_messages(&b.id).unwrap().len(), 0);

    drop(store);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn unfinished_streams_are_marked_interrupted_on_restart() {
    let dir = tmpdir("interrupt");
    let db_path = dir.join("yuai.sqlite");
    let mut store = Store::open(&db_path).unwrap();
    let conv = store.create_conversation(None, None, "中断测试").unwrap();
    store
        .add_message(&conv.id, "user", &NewVersion::text_user("讲个长故事"))
        .unwrap();
    let msg = store
        .add_message(
            &conv.id,
            "assistant",
            &NewVersion::empty_assistant(STATUS_STREAMING),
        )
        .unwrap();
    let vid = msg.versions[0].id.clone();
    store
        .update_version_progress(&vid, "从前有座山，山里有座庙……", None)
        .unwrap();

    // 模拟进程异常退出后重新打开
    store.close();
    let reopened = Store::open(&db_path).unwrap();
    let messages = reopened.get_messages(&conv.id).unwrap();
    let v = messages[1].active_version().unwrap();
    assert_eq!(v.status, STATUS_INTERRUPTED);
    assert_eq!(v.content, "从前有座山，山里有座庙……");
    // 中断的部分内容不会作为上下文再次发送
    let context = reopened.context_messages(&conv.id, None).unwrap();
    assert_eq!(context.len(), 1);
    assert_eq!(context[0].content, "讲个长故事");

    drop(reopened);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn backup_validate_restore_keeps_pre_restore_copy_and_rejects_bad_files() {
    let dir = tmpdir("backup");
    let db_path = dir.join("yuai.sqlite");
    let backup_path = dir.join("snapshot.sqlite");
    let mut store = Store::open(&db_path).unwrap();
    store
        .insert_provider(&provider(
            "p1",
            "DeepSeek",
            Preset::Deepseek,
            "deepseek-chat",
        ))
        .unwrap();
    let conv = store
        .create_conversation(Some("p1"), Some("deepseek-chat"), "备份前的对话")
        .unwrap();
    store
        .add_message(&conv.id, "user", &NewVersion::text_user("你好"))
        .unwrap();
    store
        .add_message(
            &conv.id,
            "assistant",
            &NewVersion::empty_assistant(STATUS_COMPLETE),
        )
        .unwrap();
    store.save_draft(&conv.id, "重要草稿").unwrap();

    let info = store.backup_to(&backup_path).unwrap();
    assert!(info.size_bytes > 0);
    assert_eq!(Store::validate_backup(&backup_path).unwrap(), 1);

    // 备份之后继续改动数据
    store
        .create_conversation(Some("p1"), Some("deepseek-chat"), "备份后新增")
        .unwrap();
    assert_eq!(store.data_info().unwrap().conversations, 2);

    // 恢复：数据回到备份时刻，同时生成恢复前副本
    let outcome = store.restore_from(&backup_path).unwrap();
    assert_eq!(outcome.conversations, 1);
    assert_eq!(outcome.messages, 2);
    let pre = std::path::Path::new(&outcome.pre_restore_backup);
    assert!(pre.is_file(), "恢复前必须保留当前数据的快照");
    assert_eq!(Store::validate_backup(pre).unwrap(), 1);
    assert_eq!(store.data_info().unwrap().conversations, 1);
    assert_eq!(store.get_conversation(&conv.id).unwrap().draft, "重要草稿");
    assert_eq!(store.list_providers().unwrap().len(), 1);

    // 恢复前副本中保存的是恢复前的 2 个会话
    let pre_store = Store::open(pre).unwrap();
    assert_eq!(pre_store.data_info().unwrap().conversations, 2);
    drop(pre_store);

    // 非法备份文件
    let not_db = dir.join("not-db.sqlite");
    fs::write(&not_db, b"hello world, this is not a sqlite database file").unwrap();
    let err = Store::validate_backup(&not_db).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Config);
    let truncated = dir.join("truncated.sqlite");
    let bytes = fs::read(&backup_path).unwrap();
    fs::write(&truncated, &bytes[..40]).unwrap();
    assert_eq!(
        Store::validate_backup(&truncated).unwrap_err().kind,
        ErrorKind::Config
    );
    let missing = dir.join("missing.sqlite");
    assert_eq!(
        Store::validate_backup(&missing).unwrap_err().kind,
        ErrorKind::Config
    );

    // 恢复一个损坏的文件不应破坏当前数据
    let err = store.restore_from(&not_db).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Config);
    assert_eq!(store.data_info().unwrap().conversations, 1);

    // 清空数据：业务表清空，结构保留
    store.clear_all().unwrap();
    let info = store.data_info().unwrap();
    assert_eq!(info.conversations, 0);
    assert_eq!(info.messages, 0);
    assert_eq!(info.providers, 0);
    assert_eq!(info.schema_version, 1);

    drop(store);
    let _ = fs::remove_dir_all(&dir);
}
