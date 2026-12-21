//! 本地文档库：所有在写的程序文件集中存在一个目录里，随时打开、另存、删除。
//! 位置：优先 exe 同目录 library\，不可写时退 %APPDATA%\QuandingDocGen\library。
//! library\.autosave\draft.json 是自动保存草稿，library\.backup\ 是覆盖/删除/破坏性操作前的备份。

use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibItem {
    pub id: String,
    pub file: String,
    pub name: String,
    pub doc_no: String,
    pub title: String,
    pub version: String,
    /// 2026-12-21 18:04
    pub updated: String,
    pub size: u64,
}

/// 文档库目录：优先放在 exe 同目录的 library\ 子目录（整个文件夹可以随便搬），
/// exe 目录不可写（如装在 Program Files）时退回 %APPDATA%\QuandingDocGen\library。
pub fn lib_dir() -> PathBuf {
    static CACHE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    CACHE.get_or_init(resolve_lib_dir).clone()
}

fn resolve_lib_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("library");
            if std::fs::create_dir_all(&p).is_ok() {
                // 真写一次才认可（有些目录能 create 不能写）
                let probe = p.join(".write_test");
                if std::fs::write(&probe, b"1").is_ok() {
                    let _ = std::fs::remove_file(&probe);
                    return p;
                }
            }
        }
    }
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    let p = PathBuf::from(base).join("QuandingDocGen").join("library");
    let _ = std::fs::create_dir_all(&p);
    p
}

fn fmt_time(t: std::time::SystemTime) -> String {
    // 不引 chrono：按 1970 起的秒数粗算本地日期
    let secs = t
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (y, m, d, hh, mm) = civil_from_unix(secs + 8 * 3600);
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}")
}

fn civil_from_unix(secs: i64) -> (i64, u32, u32, u32, u32) {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let hh = (rem / 3600) as u32;
    let mm = ((rem % 3600) / 60) as u32;
    // Howard Hinnant 的 civil_from_days
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as i64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (if m <= 2 { y + 1 } else { y }, m, d, hh, mm)
}

fn meta_of(content: &str) -> (String, String, String) {
    let v: serde_json::Value = serde_json::from_str(content).unwrap_or(serde_json::Value::Null);
    let doc = v.get("doc").cloned().unwrap_or(serde_json::Value::Null);
    let meta = doc.get("meta").cloned().unwrap_or(serde_json::Value::Null);
    let g = |k: &str| {
        meta.get(k)
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string()
    };
    (g("docNo"), g("title"), g("version"))
}


fn stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (y, m, d, hh, mm) = civil_from_unix(secs + 8 * 3600);
    let ss = (secs + 8 * 3600).rem_euclid(60);
    format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}")
}

/// 原子写：先写同目录临时文件再改名，断电/崩溃不会把原文件写坏一半
pub fn atomic_write(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("目标路径没有父目录")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("创建目录失败：{e}"))?;
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = dir.join(format!(".tmp-{}-{n}", std::process::id()));
    std::fs::write(&tmp, bytes).map_err(|e| format!("写入失败：{e}"))?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("写入失败：{e}"));
    }
    Ok(())
}

fn backup_dir() -> PathBuf {
    let d = lib_dir().join(".backup");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn prune_backups(keep: usize) {
    let dir = backup_dir();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("json"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    if files.len() > keep {
        for f in &files[..files.len() - keep] {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// 覆盖已有文件前把旧版留一份到 .backup
fn backup_existing(path: &std::path::Path) {
    if !path.exists() { return; }
    let stem = path
        .file_stem()
        .and_then(|x| x.to_str())
        .unwrap_or("doc")
        .to_string();
    let dest = backup_dir().join(format!("{}-{}.json", stamp(), safe(&stem)));
    let _ = std::fs::copy(path, dest);
    prune_backups(30);
}

/// 自动保存草稿：落在文档库里，随整个文件夹搬移
#[tauri::command]
pub fn draft_save(content: String) -> Result<String, String> {
    let p = lib_dir().join(".autosave").join("draft.json");
    atomic_write(&p, content.as_bytes())?;
    Ok(p.display().to_string())
}

#[tauri::command]
pub fn draft_load() -> Option<String> {
    std::fs::read_to_string(lib_dir().join(".autosave").join("draft.json")).ok()
}

/// 破坏性操作（打开/导入/一键修复/新建）前的快照备份，保留最近 30 份
#[tauri::command]
pub fn backup_snapshot(content: String, label: String) -> Result<String, String> {
    let name = format!("{}-{}.json", stamp(), safe(label.trim()));
    let p = backup_dir().join(name);
    atomic_write(&p, content.as_bytes())?;
    prune_backups(30);
    Ok(p.display().to_string())
}

#[tauri::command]
pub fn library_list() -> Vec<LibItem> {
    let dir = lib_dir();
    let mut out: Vec<LibItem> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let file = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let content = std::fs::read_to_string(&p).unwrap_or_default();
            let (doc_no, title, version) = meta_of(&content);
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            let updated = e
                .metadata()
                .and_then(|m| m.modified())
                .map(fmt_time)
                .unwrap_or_default();
            let name = if title.is_empty() {
                file.clone()
            } else {
                format!("{}《{}》", doc_no.trim(), title.trim())
            };
            out.push(LibItem { id: file.clone(), file: file.clone(), name, doc_no, title, version, updated, size });
        }
    }
    out.sort_by(|a, b| b.updated.cmp(&a.updated));
    out
}

fn safe(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect()
}

#[tauri::command]
pub fn library_save(content: String, file_name: String) -> Result<String, String> {
    let dir = lib_dir();
    let mut f = safe(file_name.trim());
    if !f.ends_with(".json") {
        f.push_str(".qdproj.json");
    }
    let p = dir.join(&f);
    backup_existing(&p);
    atomic_write(&p, content.as_bytes())?;
    Ok(p.display().to_string())
}

#[tauri::command]
pub fn library_load(id: String) -> Result<String, String> {
    let p = lib_dir().join(safe(&id));
    std::fs::read_to_string(&p).map_err(|e| format!("读取失败：{e}"))
}

#[tauri::command]
pub fn library_delete(id: String) -> Result<(), String> {
    // 不真删：移到 .backup，可找回
    let p = lib_dir().join(safe(&id));
    if !p.exists() {
        return Err("文件不存在".to_string());
    }
    let dest = backup_dir().join(format!("{}-deleted-{}", stamp(), safe(&id)));
    std::fs::rename(&p, &dest)
        .or_else(|_| std::fs::copy(&p, &dest).and_then(|_| std::fs::remove_file(&p)).map(|_| ()))
        .map_err(|e| format!("删除失败：{e}"))?;
    prune_backups(30);
    Ok(())
}

#[tauri::command]
pub fn library_dir_path() -> String {
    lib_dir().display().to_string()
}

/// 在资源管理器里打开文档库目录
#[tauri::command]
pub fn library_open_dir() -> Result<(), String> {
    let dir = lib_dir();
    std::process::Command::new("explorer")
        .arg(dir.as_os_str())
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
