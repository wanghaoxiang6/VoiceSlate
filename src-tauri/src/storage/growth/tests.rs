use super::*;
use vault::*;

struct Sandbox(PathBuf);
impl Sandbox {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("voiceslate-test-{}", uid()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn store(&self) -> HistoryStore {
        HistoryStore::new(self.0.join("voiceslate.db")).unwrap()
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self
                .0
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("voiceslate-test-")
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
fn add(c: &Connection, txt: &str, days: u64) {
    c.execute("INSERT INTO history(growth_uid,created_at,raw_text,app_name,polished_text) VALUES(?1,?2,?3,'Example','整理稿新增内容')",params![uid(),(today()-Days::new(days)).to_string(),txt]).unwrap();
}
fn enable(c: &Connection) {
    mutate(c, &json!({"op":"settings","enabled":true})).unwrap();
    mutate(
        c,
        &json!({"op":"range","from":"2000-01-01","to":today().to_string()}),
    )
    .unwrap();
}
fn fake(n: i64) -> HistoryEntry {
    serde_json::from_value(json!({"id":n,"created_at":"2026-01-02T12:00:00","app_name":"Example","app_type":"chat","raw_text":format!("样例{n}"),"polished_text":"整理文字"})).unwrap()
}
#[test]
fn scope_and_privacy() -> Result<()> {
    let d = Sandbox::new();
    let s = d.store();
    let c = s.conn.lock().unwrap();
    add(&c, "讨论", 0);
    assert_eq!(board(&c, &json!({}))?["total"], 0);
    enable(&c);
    assert_eq!(board(&c, &json!({}))?["total"], 1);
    mutate(&c, &json!({"op":"settings","excluded":["Example"]}))?;
    assert_eq!(participation(&c, "example", true)?, None);
    assert_eq!(board(&c, &json!({}))?["total"], 0);
    assert!(fetch_memory_history_rows(&c, None)?.is_empty());
    scope(&c, "u:test")?;
    assert!(fetch_memory_history_rows(&c, Some("test"))?.is_empty());
    assert_eq!(board(&c, &json!({}))?["count"], 0);
    assert!(mutate(&c, &json!({"id":1,"op":"remove"})).is_err());
    clear(&c)?;
    scope(&c, "guest")?;
    assert_eq!(board(&c, &json!({}))?["count"], 1);
    mutate(&c, &json!({"op":"settings","private":true}))?;
    assert_eq!(participation(&c, "other", true)?, None);
    Ok(())
}
#[test]
fn review_and_limits() -> Result<()> {
    let d = Sandbox::new();
    let s = d.store();
    let c = s.conn.lock().unwrap();
    for _ in 0..3 {
        add(&c, "有意向，还未决定", 7);
    }
    enable(&c);
    assert!(board(&c, &json!({}))?["due"].is_null());
    for id in 1..=3 {
        mutate(
            &c,
            &json!({"op":"track","id":id,"title":"访谈五位","due":today().to_string()}),
        )?;
    }
    let row = &board(&c, &json!({}))?["due"];
    let id = row["id"].as_i64().unwrap();
    mutate(&c, &json!({"op":"seen","id":id}))?;
    for _ in 0..2 {
        mutate(
            &c,
            &json!({"op":"answer","id":id,"state":"进行中","text":"只聊了三位","key":"same"}),
        )?;
    }
    let b = board(&c, &json!({}))?;
    assert!(b["due"].is_null());
    assert_eq!(
        b["follow"][0]["note"]["updates"].as_array().unwrap().len(),
        1
    );
    assert!(!b["week"].to_string().contains("已完成"));
    assert!(b["week"].to_string().contains("三位"));
    c.execute(
        "UPDATE growth_seen SET day=?1",
        [(today() - Days::new(1)).to_string()],
    )?;
    let second = board(&c, &json!({}))?["due"]["id"].as_i64().unwrap();
    assert_ne!(id, second);
    mutate(&c, &json!({"op":"seen","id":second}))?;
    mutate(&c, &json!({"op":"mute","id":second}))?;
    c.execute(
        "UPDATE growth_seen SET day=?1",
        [(today() - Days::new(2)).to_string()],
    )?;
    assert!(board(&c, &json!({}))?["due"].is_null());
    mutate(&c, &json!({"op":"remove","id":id}))?;
    assert!(!board(&c, &json!({}))?.to_string().contains("三位"));
    Ok(())
}
#[test]
fn terms_and_versions() -> Result<()> {
    let d = Sandbox::new();
    let s = d.store();
    let c = s.conn.lock().unwrap();
    add(&c, "写作 写作 写作", 0);
    add(&c, "写作", 0);
    add(&c, "试做", 1);
    enable(&c);
    let search = json!({"query":"写作","exact":true});
    let b = board(&c, &search)?;
    assert_eq!(b["matches"], 2);
    assert_eq!(b["terms"][0]["days"], 1);
    assert_eq!(b["period"]["enough"], false);
    assert_eq!(board(&c, &json!({"query":"整理稿"}))?["matches"], 0);
    mutate(&c, &json!({"op":"alias","title":"写作","aliases":["试做"]}))?;
    assert_eq!(board(&c, &search)?["matches"], 3);
    mutate(&c, &json!({"op":"alias","title":"写作","aliases":[]}))?;
    assert_eq!(board(&c, &search)?["matches"], 2);
    mutate(&c, &json!({"op":"unlink","title":"写作","id":2}))?;
    assert_eq!(board(&c, &search)?["matches"], 1);
    c.execute("UPDATE history SET corrected_text='别的' WHERE id=1", [])?;
    assert_eq!(board(&c, &search)?["matches"], 0);
    Ok(())
}
#[test]
fn snapshot_integrity() -> Result<()> {
    let d = Sandbox::new();
    let s = d.store();
    let c = s.conn.lock().unwrap();
    add(&c, "一条", 0);
    add(&c, "第二条", 2);
    enable(&c);
    mutate(
        &c,
        &json!({"op":"track","id":1,"title":"决定","due":today().to_string()}),
    )?;
    let v = snapshot(&c)?;
    let plain = serde_json::to_vec(&v)?;
    let pass = uid();
    let mut b = seal(&plain, Some(&pass))?;
    assert_eq!(open(&b, &pass)?, plain);
    assert!(open(&b, &uid()).is_err());
    b[38] ^= 1;
    assert!(open(&b, &pass).is_err());
    #[cfg(windows)]
    let raw = {
        automatic(&c, &d.0, false)?;
        assert_eq!(files(&d.0, "guest")?.len(), 1);
        open(&fs::read(&files(&d.0, "guest")?[0])?, "")?
    };
    #[cfg(not(windows))]
    let raw = plain;
    let d2 = Sandbox::new();
    let s2 = d2.store();
    let other = s2.conn.lock().unwrap();
    let mut bad = v.clone();
    bad["entries"][1]["uid"] = json!("");
    assert!(merge(&other, &bad).is_err());
    assert_eq!(board(&other, &json!({}))?["count"], 0);
    assert_eq!(merge(&other, &serde_json::from_slice(&raw)?)?, 2);
    assert_eq!(snapshot(&other)?["entries"], v["entries"]);
    assert_eq!(merge(&other, &v)?, 0);
    mutate(&other, &json!({"op":"remove","id":1}))?;
    assert_eq!(merge(&other, &v)?, 0);
    scope(&other, "u:test")?;
    assert!(merge(&other, &v).is_err());
    Ok(())
}
#[test]
fn legacy_migration_retry() -> Result<()> {
    let d = Sandbox::new();
    let old = d.0.join("voiceslate.db");
    {
        let c = Connection::open(&old)?;
        c.execute_batch("CREATE TABLE history(id INTEGER PRIMARY KEY AUTOINCREMENT,created_at TEXT,app_name TEXT,app_type TEXT,raw_text TEXT,polished_text TEXT,language TEXT,duration_ms INTEGER);
 INSERT INTO history VALUES(1,'2026-03-01','Example','chat','首次','整理',NULL,NULL);")?;
    }
    #[cfg(windows)]
    {
        let backupdir = d.0.join("growth-backups");
        fs::write(&backupdir, b"test")?;
        assert!(prepare(&d.0).is_err());
        assert!(!d.0.join("voiceslate-growth.db").exists());
        fs::remove_file(&backupdir)?;
    }
    let upgraded = prepare(&d.0)?;
    assert_eq!(prepare(&d.0)?, upgraded);
    let s = HistoryStore::new(upgraded)?;
    let c = s.conn.lock().unwrap();
    assert_eq!(snapshot(&c)?["entries"][0]["raw_text"], "首次");
    let old = Connection::open(old)?;
    assert!(old.prepare("SELECT growth_uid FROM history").is_err());
    Ok(())
}
#[test]
fn retained_and_searchable() -> Result<()> {
    let d = Sandbox::new();
    let s = d.store();
    tauri::async_runtime::block_on(async {
        for i in 1..=10000 {
            s.add(fake(i)).await.unwrap();
            if [5001, 10000].contains(&i) {
                assert_eq!(s.list(1, 0).await.unwrap()[0].id, i);
                assert_eq!(s.list(1, (i - 1) as u32).await.unwrap()[0].id, 1);
            }
        }
        {
            let c = s.conn.lock().unwrap();
            c.execute_batch("WITH RECURSIVE seq(n) AS (VALUES(10001) UNION ALL SELECT n+1 FROM seq WHERE n<50000)
     INSERT INTO history(growth_uid,created_at,raw_text) SELECT lower(hex(randomblob(16))),'2026-04-06','测试序号'||n FROM seq;").unwrap();
        }
        let mut time = vec![];
        for i in 0..30 {
            let t = std::time::Instant::now();
            let r = s
                .search(&format!("样例{}", 3100 + i), 25, None, None)
                .await
                .unwrap();
            assert_eq!(r[0].id, i + 3100);
            time.push(t.elapsed().as_millis());
        }
        time.sort();
        println!("五万条检索第29次 {} ms", time[28]);
        assert!(time[28] < 1000);
    });
    Ok(())
}

#[test]
fn home_limits_and_pause_survive_restart() -> Result<()> {
    let d = Sandbox::new();
    {
        let s = d.store();
        let c = s.conn.lock().unwrap();
        add(&c, "最初的想法", 15);
        enable(&c);
        mutate(
            &c,
            &json!({"op":"track","id":1,"title":"读者访谈","due":today().to_string()}),
        )?;
        let home = board(&c, &json!({"op":"home"}))?;
        assert_eq!(home["total"], 1);
        assert_eq!(home["due"]["id"], 1);
        assert_eq!(home["entries"], json!([]));
        mutate(
            &c,
            &json!({"op":"later","id":1,"due":(today()+Days::new(3)).to_string()}),
        )?;
        assert!(board(&c, &json!({"op":"home"}))?["due"].is_null());
        mutate(
            &c,
            &json!({"op":"track","id":1,"title":"读者访谈","due":today().to_string()}),
        )?;
        mutate(&c, &json!({"op":"settings","paused":true}))?;
        assert!(board(&c, &json!({"op":"home"}))?["due"].is_null());
        mutate(&c, &json!({"op":"mute","id":1}))?;
        mutate(&c, &json!({"op":"settings","paused":false}))?;
    }
    let s = d.store();
    let c = s.conn.lock().unwrap();
    assert!(board(&c, &json!({"op":"home"}))?["due"].is_null());
    Ok(())
}

#[cfg(windows)]
#[test]
fn maintenance_keeps_seven_distinct_days_and_excludes_deleted() -> Result<()> {
    let d = Sandbox::new();
    let s = d.store();
    {
        let c = s.conn.lock().unwrap();
        add(&c, "以前的想法", 50);
        add(&c, "今天的决定", 0);
        enable(&c);
    }
    s.maintain()?;
    let path = files(&d.0, "guest")?.pop().unwrap();
    let old: Value = serde_json::from_slice(&open(&fs::read(&path)?, "")?)?;
    for day in 1..=9 {
        fs::copy(
            &path,
            path.parent()
                .unwrap()
                .join(format!("auto-200004{day:02}-000000-000000000.vsl")),
        )?;
    }
    let unrelated = path.parent().unwrap().join("auto-other.vsl");
    fs::write(&unrelated, "无关文件")?;
    {
        let c = s.conn.lock().unwrap();
        mutate(&c, &json!({"op":"settings","keep":30}))?;
    }
    s.maintain()?;
    assert!(unrelated.exists());
    assert_eq!(
        files(&d.0, "guest")?
            .iter()
            .filter(|p| *p != &unrelated)
            .count(),
        7
    );
    let c = s.conn.lock().unwrap();
    assert_eq!(board(&c, &json!({}))?["total"], 1);
    assert_eq!(merge(&c, &old)?, 0);
    Ok(())
}
#[test]
fn ordinary_voice_private_and_consent() -> Result<()> {
    let d = Sandbox::new();
    let s = d.store();
    tauri::async_runtime::block_on(async {
        s.add(fake(1)).await.unwrap();
        {
            let c = s.conn.lock().unwrap();
            mutate(&c, &json!({"op":"settings","private":true})).unwrap();
        }
        s.add(fake(2)).await.unwrap();
        {
            let c = s.conn.lock().unwrap();
            mutate(
                &c,
                &json!({"op":"settings","private":false,"enabled":true,"future":true}),
            )
            .unwrap();
        }
        s.add(fake(3)).await.unwrap();
        {
            let c = s.conn.lock().unwrap();
            let b = board(&c, &json!({})).unwrap();
            assert_eq!(b["count"], 2);
            assert_eq!(b["total"], 1);
        }
        s.change_owner(Some("test")).unwrap();
        assert_eq!(s.list(200, 0).await.unwrap().len(), 0);
        s.add_with_learning_metadata(fake(4), Some("test"), true, None)
            .await
            .unwrap();
        assert_eq!(s.stats().await.unwrap().total_entries, 1);
        s.clear().await.unwrap();
        s.change_owner(None).unwrap();
        assert_eq!(s.list(200, 0).await.unwrap().len(), 2);
    });
    Ok(())
}

#[tokio::test]
async fn corrections_follow_their_source_and_require_confirmation() {
    let tmp = Sandbox::new();
    let store = tmp.store();
    add(&store.conn.lock().unwrap(), "测试原文", 0);
    store
        .update_correction(1, Some("修正后的文字"))
        .await
        .unwrap();
    let items = store.list_stt_correction_suggestions(1, 10).await.unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].status, "pending");
    let switch = |owner: &str| {
        store
            .conn
            .lock()
            .unwrap()
            .execute("UPDATE active_owner SET owner=?1", [owner])
            .unwrap();
    };
    switch("u:test");
    assert!(store
        .list_stt_correction_suggestions(1, 10)
        .await
        .unwrap()
        .is_empty());
    switch("guest");
    store
        .mark_stt_correction_suggestion(items[0].id, "ignored")
        .await
        .unwrap();
    assert!(store
        .list_stt_correction_suggestions(1, 10)
        .await
        .unwrap()
        .is_empty());
    store.update_correction(1, Some("再次修正")).await.unwrap();
    assert_eq!(
        store
            .list_stt_correction_suggestions(1, 10)
            .await
            .unwrap()
            .len(),
        1
    );
    store
        .conn
        .lock()
        .unwrap()
        .execute("DELETE FROM history WHERE id=1", [])
        .unwrap();
    assert!(store
        .list_stt_correction_suggestions(1, 10)
        .await
        .unwrap()
        .is_empty());
}

#[test]
fn stable_config_loads_without_opt_in_or_losing_shortcuts() {
    let config: crate::storage::AppConfig = serde_json::from_str("{}").unwrap();
    assert_eq!(config.stt_provider, "cloud-opus");
    assert!(config.stt_api_key.is_empty() && config.llm_api_key.is_empty());
    assert!(
        !config.voice_profile_enabled
            && !config.stt_correction_enabled
            && !config.capsule_auto_hide
    );
    #[cfg(target_os = "windows")]
    assert_eq!(
        (
            config.hotkey.as_str(),
            config.stop_hotkey.as_str(),
            config.hotkey_mode.as_str(),
            config.output_mode.as_str()
        ),
        ("AltRight", "AltRight", "toggle", "keyboard")
    );
}
