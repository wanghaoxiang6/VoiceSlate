use super::*;
use ring::{
    aead, digest, pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use std::{io::Write, num::NonZeroU32};
const MAGIC: &[u8] = b"VSLATE1P";
const LOCAL: &[u8] = b"VSLATE1W";

fn label(who: &str) -> String {
    digest::digest(&digest::SHA256, who.as_bytes())
        .as_ref()
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect()
}
#[cfg(windows)]
fn local(data: &[u8], protect: bool) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let blob = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into()?,
        pbData: data.as_ptr() as *mut _,
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &blob,
                null(),
                null(),
                null_mut(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &blob,
                null_mut(),
                null(),
                null_mut(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        ensure!(
            ok != 0 && !out.pbData.is_null(),
            "无法打开本机备份，请使用创建时的 Windows 身份"
        );
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(v)
    }
}
#[cfg(not(windows))]
fn local(_data: &[u8], _protect: bool) -> Result<Vec<u8>> {
    bail!("此功能仅限 Windows")
}
fn password_key(pass: &str, salt: &[u8]) -> Result<aead::LessSafeKey> {
    ensure!(pass.chars().count() >= 10, "请使用至少 10 个字符的备份密码");
    let mut buf = [0; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(600000).unwrap(),
        salt,
        pass.as_bytes(),
        &mut buf,
    );
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, &buf)
        .map_err(|_| anyhow::anyhow!("无法初始化备份"))?;
    Ok(aead::LessSafeKey::new(key))
}
pub(super) fn seal(src: &[u8], pass: Option<&str>) -> Result<Vec<u8>> {
    if let Some(p) = pass {
        let mut nonce = [0; 12];
        let mut salt = [0; 16];
        let rng = SystemRandom::new();
        rng.fill(&mut nonce)
            .and_then(|_| rng.fill(&mut salt))
            .map_err(|_| anyhow::anyhow!("系统随机源不可用"))?;
        let mut data = src.to_vec();
        password_key(p, &salt)?
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::from(MAGIC),
                &mut data,
            )
            .map_err(|_| anyhow::anyhow!("备份保护失败"))?;
        Ok([MAGIC, &salt, &nonce, &data].concat())
    } else {
        Ok([LOCAL, &local(src, true)?].concat())
    }
}
pub(super) fn open(b: &[u8], pass: &str) -> Result<Vec<u8>> {
    if let Some(v) = b.strip_prefix(LOCAL) {
        return local(v, false);
    }
    ensure!(b.starts_with(MAGIC) && b.len() > 52, "不是有效的成长备份");
    let mut d = b[36..].to_vec();
    let r = password_key(pass, &b[8..24])?
        .open_in_place(
            aead::Nonce::try_assume_unique_for_key(&b[24..36]).unwrap(),
            aead::Aad::from(MAGIC),
            &mut d,
        )
        .map_err(|_| anyhow::anyhow!("密码错误或文件损坏，原记录未改变"))?;
    Ok(r.to_vec())
}
#[cfg(windows)]
fn choose(save: bool, export: bool) -> Result<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut path = vec![0u16; 32768];
    let ext = if export { "json" } else { "vsl" };
    let filter: Vec<_> = format!("VoiceSlate (*.{ext})\0*.{ext}\0\0")
        .encode_utf16()
        .collect();
    let ext: Vec<_> = format!("{ext}\0").encode_utf16().collect();
    if save {
        let name: Vec<_> = format!("VoiceSlate-{}\0", Local::now().format("%Y%m%d-%H%M%S"))
            .encode_utf16()
            .collect();
        path[..name.len()].copy_from_slice(&name);
    }
    unsafe {
        let mut of: OPENFILENAMEW = std::mem::zeroed();
        of.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        of.lpstrFile = path.as_mut_ptr();
        of.nMaxFile = path.len() as u32;
        of.lpstrFilter = filter.as_ptr();
        of.lpstrDefExt = ext.as_ptr();
        of.Flags = OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_EXPLORER
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            };
        let ok = if save {
            GetSaveFileNameW(&mut of)
        } else {
            GetOpenFileNameW(&mut of)
        };
        ensure!(ok != 0, "已取消文件选择");
    }
    let path = PathBuf::from(String::from_utf16(
        &path[..path.iter().position(|&x| x == 0).context("无效文件名")?],
    )?);
    ensure!(
        path.extension()
            .is_some_and(|s| s.eq_ignore_ascii_case(if export { "json" } else { "vsl" })),
        "文件扩展名不正确"
    );
    Ok(path)
}
#[cfg(not(windows))]
fn choose(_: bool, _: bool) -> Result<PathBuf> {
    bail!("请使用 Windows 桌面版")
}
fn write_checked(file: &Path, bytes: &[u8]) -> Result<()> {
    ensure!(!file.exists(), "请另存为新文件，已有文件未覆盖");
    let temp = file.with_extension(format!("{}.partial", uid()));
    let result = (|| -> Result<()> {
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        ensure!(fs::read(&temp)? == bytes, "备份校验失败");
        fs::rename(&temp, file)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.context("写入失败，检查磁盘剩余空间和保存权限")
}
fn root(dir: &Path, who: &str) -> PathBuf {
    dir.join("growth-backups").join(label(who))
}
pub(super) fn files(dir: &Path, who: &str) -> Result<Vec<PathBuf>> {
    let path = root(dir, who);
    if !path.exists() {
        return Ok(vec![]);
    }
    let mut list = vec![];
    for item in fs::read_dir(path)? {
        let item = item?;
        let name = item.file_name();
        let name = name.to_string_lossy();
        if item.file_type()?.is_file()
            && name.starts_with("auto-")
            && name.ends_with(".vsl")
            && name.len() == 34
            && name[5..30].bytes().all(|x| x == 45 || x.is_ascii_digit())
        {
            list.push(item.path());
        }
    }
    list.sort();
    list.reverse();
    Ok(list)
}
pub(super) fn snapshot(c: &Connection) -> Result<Value> {
    let who = owner(c)?;
    let mut stmt=c.prepare("SELECT json_object('id',h.id,'uid',h.growth_uid,'created_at',h.created_at,
 'app_name',h.app_name,'app_type',h.app_type,'raw_text',h.raw_text,'polished_text',h.polished_text,
 'corrected_text',h.corrected_text,'corrected_at',h.corrected_at,'language',h.language,'duration_ms',h.duration_ms,
 'stt_provider',h.stt_provider,'llm_provider',h.llm_provider,'prompt_mode',h.prompt_mode,
 'eligible',h.learning_eligible,'scope',h.growth_scope,'note',json(n.data))
 FROM mine h LEFT JOIN growth_notes n ON h.growth_uid=n.uid AND n.owner=?1 ORDER BY h.id")?;
    let mut rows = stmt.query([&who])?;
    let mut entries: Vec<Value> = Vec::new();
    while let Some(r) = rows.next()? {
        entries.push(serde_json::from_str(&r.get::<_, String>(0)?)?);
    }
    let mut stmt = c.prepare("SELECT uid FROM growth_removed WHERE owner=?1")?;
    let removed = stmt
        .query_map([&who], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut stmt=c.prepare("SELECT json_object('key',stable_key,'kind',memory_type,'source',source,'summary',summary,'tags',tags_json,'confidence',confidence,'at',created_at,'enabled',enabled) FROM memory_entries WHERE coalesce('u:'||account_user_id,'guest')=?1 AND trim(origin,'\"')='manual'")?;
    let mut manual: Vec<Value> = vec![];
    for item in stmt.query_map([&who], |r| r.get::<_, String>(0))? {
        manual.push(serde_json::from_str(&item?)?);
    }
    Ok(
        json!({"format":"VoiceSlate/1","owner":label(&who),"date":now(),"entries":entries,"preferences":prefs(c)?,"removed":removed,"manual":manual}),
    )
}
pub(super) fn automatic(c: &Connection, dir: &Path, initial: bool) -> Result<()> {
    let who = owner(c)?;
    let (rev, saved, last): (i64, i64, String) = c.query_row(
        "SELECT rev,saved,last FROM growth_prefs WHERE owner=?1",
        [&who],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    if !initial && rev == saved && !last.is_empty() && !files(dir, &who)?.is_empty() {
        return Ok(());
    }
    let tx = c.unchecked_transaction()?;
    let data = snapshot(&tx)?;
    tx.commit()?;
    if data["entries"].as_array().unwrap().is_empty()
        && data["manual"].as_array().unwrap().is_empty()
        && rev == 0
    {
        return Ok(());
    }
    let buf = serde_json::to_vec(&data)?;
    let b = seal(&buf, None)?;
    ensure!(open(&b, "")? == buf, "本机备份恢复校验失败");
    let folder = root(dir, &who);
    fs::create_dir_all(&folder)?;
    let file = folder.join(format!(
        "auto-{}.vsl",
        Local::now().format("%Y%m%d-%H%M%S-%f")
    ));
    write_checked(&file, &b)?;
    c.execute(
        "UPDATE growth_prefs SET saved=?1,last=?2,failed='' WHERE owner=?3",
        params![rev, now(), who],
    )?;
    let mut dates = BTreeSet::new();
    for old in files(dir, &who)? {
        let name = old.file_name().unwrap().to_string_lossy();
        if name.len() != 34
            || !name[5..name.len() - 4]
                .bytes()
                .all(|x| x == 45 || x.is_ascii_digit())
        {
            continue;
        }
        if let Some(day) = name.get(5..13) {
            if day.bytes().all(|x| x.is_ascii_digit())
                && (!dates.insert(day.to_string()) || dates.len() > 7)
            {
                fs::remove_file(old)?;
            }
        }
    }
    Ok(())
}

fn verify(data: &Value, who: &str) -> Result<()> {
    ensure!(
        data["format"] == "VoiceSlate/1" && data["owner"] == label(who),
        "文件不属于当前使用者，已隔离"
    );
    ensure!(
        data["entries"].is_array() && data["removed"].is_array(),
        "备份内容不完整"
    );
    Ok(())
}
pub(super) fn merge(c: &Connection, data: &Value) -> Result<usize> {
    let who = owner(c)?;
    verify(data, &who)?;
    let tx = c.unchecked_transaction()?;
    let empty:bool=tx.query_row("SELECT NOT EXISTS(SELECT 1 FROM mine) AND NOT EXISTS(SELECT 1 FROM growth_removed WHERE owner=?1)",[&who],|r|r.get(0))?;
    let mut p = prefs(&tx)?;
    if empty {
        p = serde_json::from_value(data["preferences"].clone())?;
        p.enabled = false;
        p.future = false;
        p.keep = 0;
        p.paused = true;
        save_prefs(&tx, &p)?;
    }
    let account = who.strip_prefix("u:");
    for key in data["removed"].as_array().unwrap() {
        let id = key.as_str().context("删除清单不完整")?;
        tx.execute("INSERT OR IGNORE INTO growth_removed SELECT ?1,?2 WHERE NOT EXISTS(SELECT 1 FROM history WHERE growth_uid=?2)",params![who,id])?;
    }
    let mut n = 0;
    for row in data["entries"].as_array().unwrap() {
        let key = field(row, "uid");
        ensure!(
            !key.is_empty() && row["raw_text"].is_string() && row["created_at"].is_string(),
            "备份记录损坏"
        );
        let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM growth_removed WHERE owner=?1 AND uid=?2) OR EXISTS(SELECT 1 FROM history WHERE growth_uid=?2)",params![who,key],|r|r.get(0))?;
        if exists {
            continue;
        }
        let entry: HistoryEntry = serde_json::from_value(row.clone())?;
        let scope = if p
            .excluded
            .iter()
            .any(|a| a.eq_ignore_ascii_case(&entry.app_name))
        {
            -1
        } else {
            row["scope"].as_i64().context("缺少授权范围")?
        };
        tx.execute("INSERT INTO history(id,growth_uid,created_at,app_name,app_type,raw_text,polished_text,corrected_text,corrected_at,language,duration_ms,stt_provider,llm_provider,prompt_mode,account_user_id,learning_eligible,growth_scope)
  VALUES(CASE WHEN EXISTS(SELECT 1 FROM history WHERE id=?1) THEN NULL ELSE ?1 END,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
  params![entry.id,key,entry.created_at,entry.app_name,entry.app_type,entry.raw_text,entry.polished_text,entry.corrected_text,entry.corrected_at,entry.language,entry.duration_ms,entry.stt_provider,entry.llm_provider,entry.prompt_mode,account,row["eligible"].as_i64().unwrap_or(0),scope])?;
        if scope == 1 && !row["note"].is_null() {
            let note: Thread = serde_json::from_value(row["note"].clone())?;
            store(&tx, key, &note)?;
        }
        n += 1;
    }
    if empty {
        for item in data["manual"].as_array().into_iter().flatten() {
            tx.execute("INSERT OR IGNORE INTO memory_entries(stable_key,memory_type,source,summary,tags_json,confidence,created_at,enabled,origin,account_user_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,'\"manual\"',?9)",params![field(item,"key"),field(item,"kind"),field(item,"source"),field(item,"summary"),field(item,"tags"),item["confidence"].as_f64(),field(item,"at"),item["enabled"].as_i64(),account])?;
        }
    }
    invalidate(&tx)?;
    tx.commit()?;
    Ok(n)
}
type Preview = Option<(String, PathBuf, String)>;
static PENDING: Mutex<Preview> = Mutex::new(None);
pub(super) fn action(s: &HistoryStore, me: &str, a: &Value) -> Result<Value> {
    let op = field(a, "op");
    let dir = s.path.parent().context("未找到本机目录")?;
    let pass = a["password"].as_str().unwrap_or("");
    if op == "backups" {
        let names = files(dir, me)?
            .iter()
            .filter_map(|p| p.file_name()?.to_str().map(str::to_owned))
            .collect::<Vec<_>>();
        return Ok(json!({"names":names}));
    }
    if matches!(op, "backup" | "export") {
        let export = op == "export";
        ensure!(export || pass.chars().count() >= 10, "密码至少 10 个字符");
        let path = choose(true, export)?;
        let mut data = {
            let c = s.conn.lock().unwrap_or_else(|e| e.into_inner());
            ensure!(owner(&c)? == me, "使用者已切换");
            let tx = c.unchecked_transaction()?;
            let v = snapshot(&tx)?;
            tx.commit()?;
            v
        };
        let b = if export {
            data.as_object_mut().unwrap().remove("owner");
            data["说明"] = json!({"raw_text":"首次识别","polished_text":"整理稿","corrected_text":"我的修订","note":"关联主题、决定和后续"});
            serde_json::to_vec_pretty(&data)?
        } else {
            let plain = serde_json::to_vec(&data)?;
            let bytes = seal(&plain, Some(pass))?;
            ensure!(open(&bytes, pass)? == plain, "备份校验未通过");
            bytes
        };
        write_checked(&path, &b)?;
        return Ok(json!({"count":data["entries"].as_array().unwrap().len()}));
    }
    let (path, expected) = if op == "restore" {
        let (token, path, checksum) = PENDING.lock().unwrap().take().context("请重新预览")?;
        ensure!(token == field(a, "token"), "请重新预览");
        (path, Some(checksum))
    } else if op == "auto" {
        (
            files(dir, me)?
                .into_iter()
                .find(|p| p.file_name().is_some_and(|s| s == field(a, "name")))
                .context("备份已更新，请刷新")?,
            None,
        )
    } else {
        (choose(false, false)?, None)
    };
    let bytes = fs::read(&path).context("无法读取备份")?;
    let hash = format!("{:?}", digest::digest(&digest::SHA256, &bytes));
    let data: Value = serde_json::from_slice(&open(&bytes, pass)?)?;
    verify(&data, me)?;
    let c = s.conn.lock().unwrap_or_else(|e| e.into_inner());
    ensure!(owner(&c)? == me, "使用者已切换");
    if let Some(expected) = expected {
        ensure!(hash == expected, "文件已变化，请重新预览");
        let recovered = merge(&c, &data)?;
        return Ok(json!({"count":recovered}));
    }
    let token = uid();
    *PENDING.lock().unwrap() = Some((token.clone(), path, hash));
    let rows = data["entries"].as_array().unwrap();
    Ok(
        json!({"date":data["date"],"count":rows.len(),"token":token,"first":rows.first().map(|r|&r["created_at"]),"latest":rows.last().map(|r|&r["created_at"])}),
    )
}
