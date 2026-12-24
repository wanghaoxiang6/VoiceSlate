//! 依托现有历史库保存成长记录。所有界面操作使用当前资料范围。
use super::*;
use anyhow::{bail, ensure, Context};
use chrono::{Days, Local, NaiveDate};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
use tauri::Manager;
use uuid::Uuid;
#[cfg(test)]
mod tests;
mod vault;

fn today() -> NaiveDate {
    Local::now().date_naive()
}
fn now() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}
pub(super) fn owner(c: &Connection) -> Result<String> {
    Ok(c.query_row("SELECT owner FROM active_owner", [], |r| r.get(0))?)
}
fn id_of(user: Option<&str>) -> String {
    user.map(|x| format!("u:{x}"))
        .unwrap_or_else(|| "guest".into())
}
fn uid() -> String {
    Uuid::new_v4().to_string()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    enabled: bool,
    future: bool,
    private: bool,
    excluded: Vec<String>,
    keep: i64,
    aliases: BTreeMap<String, Vec<String>>,
    paused: bool,
}
fn prefs(c: &Connection) -> Result<Preferences> {
    let text: Option<String> = c
        .query_row(
            "SELECT data FROM growth_prefs WHERE owner=(SELECT owner FROM active_owner)",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match text {
        Some(t) => serde_json::from_str(&t)?,
        None => Preferences::default(),
    })
}
fn save_prefs(c: &Connection, p: &Preferences) -> Result<()> {
    c.execute(
        "UPDATE growth_prefs SET data=?1,rev=rev+1 WHERE owner=(SELECT owner FROM active_owner)",
        [serde_json::to_string(p)?],
    )?;
    Ok(())
}
fn skip(p: &Preferences, app: &str) -> bool {
    p.private
        || p.excluded
            .iter()
            .any(|x| x.trim().eq_ignore_ascii_case(app.trim()))
}

pub(super) fn init(c: &Connection) -> Result<()> {
    let tx = c.unchecked_transaction()?;
    super::ensure_history_column(&tx, "growth_uid", "TEXT")?;
    super::ensure_history_column(&tx, "growth_scope", "INTEGER NOT NULL DEFAULT 0")?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS growth_prefs(owner TEXT PRIMARY KEY,data TEXT NOT NULL DEFAULT '{}',rev INTEGER DEFAULT 0, saved INTEGER DEFAULT -1, last TEXT DEFAULT '', failed TEXT DEFAULT '');
 CREATE TABLE IF NOT EXISTS growth_notes(owner TEXT NOT NULL,uid TEXT PRIMARY KEY,data TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS growth_removed(owner TEXT NOT NULL,uid TEXT NOT NULL,PRIMARY KEY(owner,uid));
 CREATE TABLE IF NOT EXISTS growth_seen(owner TEXT NOT NULL,day TEXT NOT NULL,uid TEXT NOT NULL,PRIMARY KEY(owner,day,uid));
 UPDATE history SET growth_uid=lower(hex(randomblob(16))) WHERE growth_uid IS NULL;
 CREATE UNIQUE INDEX IF NOT EXISTS idx_guid ON history(growth_uid);
 CREATE INDEX IF NOT EXISTS idx_scope ON history(account_user_id,id);
 CREATE INDEX IF NOT EXISTS idx_participation ON history(account_user_id,growth_scope,id);
 CREATE TEMP TABLE active_owner(owner TEXT PRIMARY KEY);
 INSERT INTO active_owner VALUES('guest');
 CREATE TEMP VIEW mine AS SELECT * FROM history WHERE account_user_id IS (SELECT CASE WHEN owner='guest' THEN NULL ELSE substr(owner,3) END FROM active_owner);
 CREATE TEMP VIEW eligible AS SELECT * FROM mine WHERE learning_eligible=1 AND growth_scope>=0;
 CREATE TRIGGER IF NOT EXISTS growth_remove AFTER DELETE ON history BEGIN
 INSERT OR IGNORE INTO growth_removed VALUES(coalesce('u:'||OLD.account_user_id,'guest'),OLD.growth_uid);
 DELETE FROM growth_notes WHERE uid=OLD.growth_uid;
 DELETE FROM growth_seen WHERE uid=OLD.growth_uid;
 END;
 INSERT OR IGNORE INTO growth_prefs(owner) VALUES('guest');
 INSERT OR IGNORE INTO growth_prefs(owner) SELECT DISTINCT coalesce('u:'||account_user_id,'guest') FROM history;
 DELETE FROM corpus_learning_state;")?;
    tx.commit()?;
    Ok(())
}

fn scope(c: &Connection, key: &str) -> Result<()> {
    c.execute("UPDATE active_owner SET owner=?1", [key])?;
    c.execute(
        "INSERT OR IGNORE INTO growth_prefs(owner) VALUES(?1)",
        [key],
    )?;
    Ok(())
}
pub(super) fn dirty(c: &Connection) -> Result<()> {
    c.execute(
        "UPDATE growth_prefs SET rev=rev+1 WHERE owner=(SELECT owner FROM active_owner)",
        [],
    )?;
    Ok(())
}
pub(super) fn invalidate(c: &Connection) -> Result<()> {
    c.execute_batch("DELETE FROM corpus_learning_state; DELETE FROM memory_learning_state;
 DELETE FROM memory_entries WHERE coalesce('u:'||account_user_id,'guest')=(SELECT owner FROM active_owner) AND trim(origin,'\"')!='manual';")?;
    dirty(c)
}
pub(super) fn clear(c: &Connection) -> Result<()> {
    let tx = c.unchecked_transaction()?;
    tx.execute_batch("DELETE FROM history WHERE id IN(SELECT id FROM mine);
 DELETE FROM memory_entries WHERE coalesce('u:'||account_user_id,'guest')=(SELECT owner FROM active_owner);
 UPDATE growth_prefs SET data=json_remove(data,'$.aliases') WHERE owner=(SELECT owner FROM active_owner);")?;
    invalidate(&tx)?;
    tx.commit()?;
    Ok(())
}

// 旧版继续使用旧数据库。只有副本校验和升级前的受保护快照都通过才切换。
pub fn prepare(dir: &Path) -> Result<PathBuf> {
    let old = dir.join("voiceslate.db");
    let db = dir.join("voiceslate-growth.db");
    if db.exists() {
        return Ok(db);
    }
    let tmp = dir.join(format!("upgrade-{}.tmp", uid()));
    let result = (|| -> Result<()> {
        let count = if old.exists() {
            let origin =
                Connection::open_with_flags(&old, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let n: i64 = origin.query_row("SELECT count(*) FROM history", [], |r| r.get(0))?;
            origin.execute("VACUUM INTO ?1", [tmp.to_string_lossy().as_ref()])?;
            n
        } else {
            0
        };
        {
            let s = HistoryStore::new(tmp.clone())?;
            let c = s.conn.lock().unwrap_or_else(|e| e.into_inner());
            let test: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
            ensure!(
                test == "ok"
                    && count
                        == c.query_row("SELECT count(*) FROM history", [], |r| r.get::<_, i64>(0))?,
                "升级副本未通过检查"
            );
            if cfg!(windows) && count > 0 {
                let mut stmt = c.prepare("SELECT owner FROM growth_prefs")?;
                let owners = stmt
                    .query_map([], |r| r.get::<_, String>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                drop(stmt);
                for who in owners {
                    scope(&c, &who)?;
                    vault::automatic(&c, dir, true)?;
                }
            }
            c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode=DELETE;")?;
        }
        fs::rename(&tmp, &db)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result?;
    Ok(db)
}

impl HistoryStore {
    pub fn change_owner(&self, user: Option<&str>) -> Result<()> {
        let c = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let who = id_of(user);
        if who != owner(&c)? {
            let tx = c.unchecked_transaction()?;
            scope(&tx, &who)?;
            tx.execute_batch(
                "DELETE FROM corpus_learning_state; DELETE FROM memory_learning_state;",
            )?;
            tx.commit()?;
        }
        Ok(())
    }
    pub fn private_for(&self, app: &str) -> bool {
        let c = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        prefs(&c).map(|p| skip(&p, app)).unwrap_or(true)
    }
    pub fn current_scope(&self) -> String {
        owner(&self.conn.lock().unwrap_or_else(|e| e.into_inner())).unwrap_or_default()
    }
    pub fn maintain(&self) -> Result<()> {
        let path = self.path.clone();
        let c = Connection::open(&path)?;
        c.busy_timeout(std::time::Duration::from_secs(2))?;
        let me = self.current_scope();
        c.execute_batch("CREATE TEMP TABLE active_owner(owner TEXT PRIMARY KEY); INSERT INTO active_owner VALUES('guest');
  CREATE TEMP VIEW mine AS SELECT * FROM history WHERE account_user_id IS (SELECT CASE WHEN owner='guest' THEN NULL ELSE substr(owner,3) END FROM active_owner);")?;
        scope(&c, &me)?;
        let tx = c.unchecked_transaction()?;
        let p = prefs(&tx)?;
        if p.keep > 0 {
            let affected=tx.execute("DELETE FROM history WHERE id IN(SELECT id FROM mine WHERE substr(created_at,1,10) < ?1)",[(today()-Days::new(p.keep as u64)).to_string()])?;
            if affected > 0 {
                invalidate(&tx)?;
            }
        }
        tx.commit()?;
        if !cfg!(windows) {
            return Ok(());
        }
        if let Err(e) = vault::automatic(&c, path.parent().context("没有备份目录")?, false) {
            c.execute("UPDATE growth_prefs SET failed='本机备份失败，请检查存储空间或另存备份' WHERE owner=?1",[me])?;
            return Err(e);
        }
        Ok(())
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Thread {
    title: String,
    reason: String,
    due: String,
    state: String,
    tags: Vec<String>,
    hidden: Vec<String>,
    updates: Vec<Update>,
    shown: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Update {
    key: String,
    at: String,
    text: String,
    state: String,
}
fn note(c: &Connection, key: &str) -> Result<Thread> {
    let data: Option<String> = c
        .query_row(
            "SELECT data FROM growth_notes WHERE uid=?1 AND owner=(SELECT owner FROM active_owner)",
            [key],
            |r| r.get(0),
        )
        .optional()?;
    Ok(if let Some(x) = data {
        serde_json::from_str(&x)?
    } else {
        Thread::default()
    })
}
fn store(c: &Connection, key: &str, n: &Thread) -> Result<()> {
    c.execute("INSERT INTO growth_notes VALUES(?1,?2,?3) ON CONFLICT(uid) DO UPDATE SET data=excluded.data WHERE owner=excluded.owner",params![owner(c)?,key,serde_json::to_string(n)?])?;
    dirty(c)
}
fn field<'a>(a: &'a Value, k: &str) -> &'a str {
    a[k].as_str().unwrap_or("").trim()
}
fn date(s: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").context("请选择日期")
}

fn mutate(c: &Connection, a: &Value) -> Result<()> {
    let op = field(a, "op");
    let tx = c.unchecked_transaction()?;
    let mut p = prefs(&tx)?;
    let who = owner(&tx)?;
    let id = a["id"].as_i64().unwrap_or(0);
    let title = field(a, "title");
    match op {
        "settings" => {
            if let Some(b) = a["enabled"].as_bool() {
                p.enabled = b;
            }
            if let Some(b) = a["future"].as_bool() {
                p.future = b;
            }
            if let Some(b) = a["private"].as_bool() {
                p.private = b;
            }
            if let Some(b) = a["paused"].as_bool() {
                p.paused = b;
            }
            if let Some(keep) = a["keep"].as_i64() {
                ensure!([0, 30, 90, 365].contains(&keep), "无效期限");
                p.keep = keep;
            }
            if let Some(apps) = a["excluded"].as_array() {
                p.excluded = apps
                    .iter()
                    .filter_map(|x| x.as_str())
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect();
                for name in &p.excluded {
                    tx.execute("DELETE FROM growth_seen WHERE uid IN(SELECT growth_uid FROM mine WHERE app_name=?1 COLLATE NOCASE)",[name])?;
                    tx.execute("DELETE FROM growth_notes WHERE uid IN(SELECT growth_uid FROM mine WHERE app_name=?1 COLLATE NOCASE)",[name])?;
                    tx.execute("UPDATE history SET growth_scope=-1 WHERE id IN(SELECT id FROM mine WHERE app_name=?1 COLLATE NOCASE)",[name])?;
                }
                invalidate(&tx)?;
            }
            save_prefs(&tx, &p)?;
        }
        "alias" => {
            ensure!(p.enabled && !title.is_empty(), "请先开启成长并填写主题");
            let list: Vec<String> = a["aliases"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str())
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
            if list.is_empty() {
                p.aliases.remove(title);
            } else {
                p.aliases.insert(title.to_string(), list);
            }
            save_prefs(&tx, &p)?;
        }
        "range" => {
            ensure!(p.enabled, "请先启用");
            let from = date(field(a, "from"))?;
            let to = date(field(a, "to"))?;
            ensure!(from <= to, "日期顺序错误");
            tx.execute("UPDATE history SET growth_scope=1 WHERE id IN (SELECT id FROM mine WHERE learning_eligible=1 AND growth_scope=0 AND substr(created_at,1,10) BETWEEN ?1 AND ?2)",params![from.to_string(),to.to_string()])?;
            dirty(&tx)?;
        }
        _ => {
            let (key,status,app,allowed):(String,i64,String,i64)=tx.query_row("SELECT growth_uid,growth_scope,app_name,learning_eligible FROM mine WHERE id=?1",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).context("来源已移除或切换了使用者")?;
            if op == "remove" {
                tx.execute("DELETE FROM history WHERE id=?1", [id])?;
                invalidate(&tx)?;
            } else if op == "exclude" {
                tx.execute("UPDATE history SET growth_scope=-1 WHERE id=?1", [id])?;
                tx.execute("DELETE FROM growth_notes WHERE uid=?1", [&key])?;
                tx.execute("DELETE FROM growth_seen WHERE uid=?1", [&key])?;
                invalidate(&tx)?;
            } else {
                ensure!(
                    p.enabled
                        && allowed == 1
                        && !p.excluded.iter().any(|s| s.eq_ignore_ascii_case(&app)),
                    "请确认已开启成长，此记录可参与分析"
                );
                ensure!(
                    status == 1 || op == "include" || op == "track",
                    "请先将记录加入成长"
                );
                let mut n = note(&tx, &key)?;
                match op {
                    "include" | "track" => {
                        tx.execute("UPDATE history SET growth_scope=1 WHERE id=?1", [id])?;
                        if op == "track" {
                            ensure!(
                                !title.is_empty() && title.chars().count() <= 120,
                                "请填写简短标题"
                            );
                            n.title = title.into();
                            n.reason = field(a, "reason").into();
                            n.due = date(field(a, "due"))?.to_string();
                            n.state = "待回顾".into();
                            n.shown.clear();
                        }
                    }
                    "tag" | "unlink" => {
                        ensure!(!title.is_empty(), "请填写主题");
                        n.tags.retain(|s| s != title);
                        n.hidden.retain(|s| s != title);
                        if op == "tag" {
                            n.tags.push(title.into());
                        } else {
                            n.hidden.push(title.into());
                        }
                    }
                    "later" => {
                        n.due = date(field(a, "due"))?.to_string();
                        n.shown.clear();
                        n.state = "待回顾".into();
                    }
                    "mute" => {
                        n.state = "不再问".into();
                        n.due.clear();
                    }
                    "seen" => {
                        let d = today().to_string();
                        if n.shown != d {
                            tx.execute(
                                "INSERT OR IGNORE INTO growth_seen VALUES(?1,?2,?3)",
                                params![who, d, key],
                            )?;
                            n.shown = d;
                        }
                    }
                    "answer" => {
                        let state = field(a, "state");
                        let text = field(a, "text");
                        let k = field(a, "key");
                        ensure!(
                            !n.title.is_empty()
                                && !k.is_empty()
                                && !text.is_empty()
                                && ["进行中", "已完成", "改主意", "暂时搁置"].contains(&state),
                            "请补充实际进展并选择状态"
                        );
                        if !n.updates.iter().any(|u| u.key == k) {
                            n.updates.push(Update {
                                key: k.into(),
                                text: text.into(),
                                at: now(),
                                state: state.into(),
                            });
                            n.state = state.into();
                            n.due = if state == "进行中" {
                                (today() + Days::new(7)).to_string()
                            } else {
                                String::new()
                            };
                            n.shown.clear();
                        }
                    }
                    "forget" => {
                        n = Thread {
                            tags: n.tags,
                            hidden: n.hidden,
                            ..Default::default()
                        };
                    }
                    _ => bail!("不支持此操作"),
                }
                store(&tx, &key, &n)?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

#[derive(Default)]
struct Term {
    total: i64,
    days: BTreeSet<String>,
    recent: i64,
    before: i64,
    week: BTreeSet<String>,
    source: i64,
}
fn board(c: &Connection, a: &Value) -> Result<Value> {
    let p = prefs(c)?;
    let me = owner(c)?;
    let (last, failed): (String, String) = c.query_row(
        "SELECT last,failed FROM growth_prefs WHERE owner=?1",
        [&me],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let count: i64 = c.query_row("SELECT count(*) FROM mine", [], |r| r.get(0))?;
    let mut out = json!({"prefs":p,"count":count,"last":last,"failed":failed,"terms":[],"entries":[],"week":[],"follow":[],"total":0,"matches":0,"selected":[],"excluded":[],"today":today().to_string()});
    if !p.enabled || field(a, "op") == "info" {
        return Ok(out);
    }
    let home = field(a, "op") == "home";
    if home {
        out["total"] = json!(c.query_row(
            "SELECT count(*) FROM mine WHERE growth_scope=1 AND learning_eligible=1",
            [],
            |r| r.get::<_, i64>(0)
        )?);
        if p.paused {
            return Ok(out);
        }
    }
    let day = today();
    let week = (day - Days::new(6)).to_string();
    let today = day.to_string();
    let recent = (day - Days::new(29)).to_string();
    let before = (day - Days::new(59)).to_string();
    let seen: i64 = c.query_row(
        "SELECT count(distinct uid) FROM growth_seen WHERE owner=?1 AND day>=?2",
        params![me, week],
        |r| r.get(0),
    )?;
    let today_uid: Option<String> = c
        .query_row(
            "SELECT uid FROM growth_seen WHERE owner=?1 AND day=?2 LIMIT 1",
            params![me, today],
            |r| r.get(0),
        )
        .optional()?;
    let query = field(a, "query").to_lowercase();
    let offset = a["offset"].as_u64().unwrap_or(0) as usize;
    let focus = a["focus"].as_i64().unwrap_or(0);
    let mut terms: BTreeMap<String, Term> = BTreeMap::new();
    let mut entries = Vec::new();
    let mut follow = Vec::new();
    let mut selected = 0u64;

    let mut matches = 0;
    let mut size = [0, 0];
    let mut days = [BTreeSet::new(), BTreeSet::new()];
    let mut due: Option<(String, Value)> = None;
    let mut latest: Option<(String, Value)> = None;
    let mut stmt=c.prepare("SELECT h.id,h.created_at,h.raw_text,h.polished_text,h.corrected_text,h.app_name,h.growth_scope,h.growth_uid,n.data
   FROM mine h LEFT JOIN growth_notes n ON h.growth_uid=n.uid AND n.owner=(SELECT owner FROM active_owner)
   WHERE h.growth_scope!=0 AND h.learning_eligible=1 AND (?1=0 OR (n.data IS NOT NULL AND json_extract(n.data,'$.title')!='')) ORDER BY h.created_at DESC,h.id DESC")?;
    let mut rows = stmt.query([home as i64])?;
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        if r.get::<_, i64>(6)? < 0 {
            continue;
        }
        let key: String = r.get(7)?;
        let n: Thread = if let Some(t) = r.get::<_, Option<String>>(8)? {
            serde_json::from_str(&t)?
        } else {
            Thread::default()
        };
        let time: String = r.get(1)?;
        let d = time.get(..10).unwrap_or("");
        let raw: String = r.get(2)?;
        let fix: Option<String> = r.get(4)?;
        let text = fix
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&raw)
            .trim()
            .to_lowercase();
        selected += 1;
        let mut tags = BTreeSet::new();
        if !home && !text.is_empty() {
            tags.extend(corpus::tokenize_text(&text, "zh"));
            tags.extend(n.tags.clone());
            for (name, alias) in &p.aliases {
                if text.contains(&name.to_lowercase())
                    || alias
                        .iter()
                        .any(|s| text.contains(&s.to_lowercase()) || tags.contains(s))
                {
                    tags.insert(name.clone());
                }
            }
            for list in p.aliases.values() {
                for alias in list {
                    tags.remove(alias);
                    tags.remove(&alias.to_lowercase());
                }
            }
            for hide in &n.hidden {
                tags.remove(hide);
            }
            let bucket = if d >= recent.as_str() && d <= today.as_str() {
                Some(0)
            } else if d >= before.as_str() && d < recent.as_str() {
                Some(1)
            } else {
                None
            };
            if let Some(i) = bucket {
                size[i] += 1;
                days[i].insert(d.to_string());
            }
            for t in &tags {
                let b = terms.entry(t.clone()).or_default();
                b.total += 1;
                b.days.insert(d.to_owned());
                if bucket == Some(0) {
                    b.recent += 1;
                } else if bucket == Some(1) {
                    b.before += 1;
                }
                if d >= week.as_str() && d <= today.as_str() {
                    b.week.insert(d.to_string());
                    if b.source == 0 {
                        b.source = id;
                    }
                }
            }
        }
        let hit = if focus > 0 {
            id == focus
        } else if query.is_empty() {
            true
        } else if a["exact"] == true {
            tags.iter().any(|s| s.to_lowercase() == query)
        } else {
            (text.contains(&query)
                || tags.iter().any(|s| s.to_lowercase().contains(&query))
                || n.title.to_lowercase().contains(&query))
                && !n.hidden.iter().any(|s| s.to_lowercase() == query)
        };
        let visible = hit && matches >= offset && entries.len() < 25;
        if hit {
            matches += 1;
        }
        if !visible && n.title.is_empty() {
            continue;
        }
        let row = json!({"id":id,"at":time,"raw":raw,"polished":r.get::<_,String>(3)?,"corrected":fix,"app":r.get::<_,String>(5)?,"note":n});
        if !n.title.is_empty() {
            if !p.paused
                && !n.due.is_empty()
                && n.due <= today
                && (today_uid.as_ref().map(|k| k == &key).unwrap_or(seen < 2))
                && (n.shown.is_empty() || n.shown == today || n.shown < week)
                && due.as_ref().is_none_or(|x| x.0 < n.due)
            {
                due = Some((n.due.clone(), row.clone()));
            }
            if let Some(update) = n.updates.last() {
                if update.at >= week && latest.as_ref().is_none_or(|x| x.0 < update.at) {
                    latest = Some((update.at.clone(), row.clone()));
                }
            }
            follow.push(row.clone());
        }
        if visible {
            entries.push(row);
        }
    }
    if home {
        out["due"] = json!(due.map(|x| x.1));
        return Ok(out);
    }
    let mut terms: Vec<_> = terms.into_iter().collect();
    terms.sort_by(|a, b| b.1.total.cmp(&a.1.total).then_with(|| a.0.cmp(&b.0)));
    let mut report = vec![];
    if let Some((name, b)) = terms
        .iter()
        .filter(|(_, b)| b.week.len() >= 2)
        .max_by_key(|(_, b)| b.week.len())
    {
        report.push(json!({"label":"反复提到","text":format!("{} · {} 天",name,b.week.len()),"id":b.source,"topic":name}));
    }
    if let Some((_, ref row)) = latest {
        let u = row["note"]["updates"].as_array().unwrap().last().unwrap();
        report.push(json!({"label":u["state"],"text":u["text"],"id":row["id"]}));
    }
    if let Some(row) = follow.iter().find(|x| {
        !field(&x["note"], "due").is_empty()
            && field(&x["note"], "due") <= today.as_str()
            && latest.as_ref().is_none_or(|v| v.1["id"] != x["id"])
    }) {
        report.push(json!({"label":"还有下文吗","text":row["note"]["title"],"id":row["id"]}));
    }
    out["terms"]=Value::Array(terms.into_iter().filter(|(k,_)|query.is_empty()||k.to_lowercase().contains(&query)).take(24).map(|(k,b)|json!({"name":k,"count":b.total,"days":b.days.len(),"recent":b.recent,"before":b.before})).collect());
    out["period"] = json!({"from":before,"mid":recent,"last":(day-Days::new(30)).to_string(),"start":week,"sizes":size,"enough":size.iter().all(|x|*x>=5)&&days.iter().all(|s|s.len()>=2)});
    out["entries"] = json!(entries);
    out["matches"] = json!(matches);
    out["total"] = json!(selected);
    out["follow"] = json!(follow);
    out["week"] = json!(report);
    out["due"] = json!(due.map(|x| x.1));
    Ok(out)
}

pub fn start_maintenance(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        let store = app.state::<HistoryStore>();
        if store.maintain().is_err() {
            tracing::warn!("未完成本地存档，请在历史记录查看备份状态");
        }
        std::thread::sleep(std::time::Duration::from_secs(90));
    });
}

#[tauri::command]
pub async fn growth_action(
    window: tauri::Window,
    app: tauri::AppHandle,
    request: Value,
) -> Result<Value, String> {
    if window.label() != "main" {
        return Err("请在主窗口中操作".into());
    }
    let me = app.state::<HistoryStore>().current_scope();
    tauri::async_runtime::spawn_blocking(move||->Result<Value>{
  let store=app.state::<HistoryStore>();
  let op=field(&request,"op");
  if matches!(op,"backup"|"restore"|"export"|"preview"|"auto"|"backups"){
   return vault::action(&store,&me,&request)
  }
  if matches!(op,"board"|"info"|"home"){
   let c=Connection::open(&store.path)?;
   c.execute_batch("CREATE TEMP TABLE active_owner(owner TEXT PRIMARY KEY); INSERT INTO active_owner VALUES('guest');
    CREATE TEMP VIEW mine AS SELECT * FROM history WHERE account_user_id IS (SELECT CASE WHEN owner='guest' THEN NULL ELSE substr(owner,3) END FROM active_owner);")?;
   c.execute("UPDATE active_owner SET owner=?1",[&me])?;
   let t=c.unchecked_transaction()?;
   let data=board(&t,&request)?;
   ensure!(me==store.current_scope(),"使用者已切换，请重新打开");return Ok(data)
  }
  let c=store.conn.lock().unwrap_or_else(|e|e.into_inner());
  ensure!(owner(&c)?==me,"使用者已切换，请重新打开");
  mutate(&c,&request)?;
  Ok(json!({"ok":true}))
 }).await.map_err(|_|"本机任务未完成".to_string())?.map_err(|e|e.to_string())
}

pub(super) fn matches_user(c: &Connection, user: Option<&str>) -> Result<bool> {
    Ok(owner(c)? == id_of(user))
}
pub(super) fn participation(c: &Connection, app: &str, eligible: bool) -> Result<Option<i64>> {
    let p = prefs(c)?;
    Ok(
        (!skip(&p, app)).then_some(if eligible && p.enabled && p.future {
            1
        } else {
            0
        }),
    )
}
