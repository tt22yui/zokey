use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// 开始菜单里的一个快捷方式。隐藏 = 文件名加后缀，仍留在原目录。
#[derive(Serialize, Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub name: String,
    pub target: String,
    pub group: String,
    pub enabled: bool,
}

pub const HIDDEN: &str = ".zokeyhidden";

fn appdata() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into()))
}

/// 用户自己的「开始菜单 → 程序」目录。
///
/// 往里写东西只用这一份：全局那份在 `ProgramData` 下，动它要管理员权限，
/// 而且会影响到这台机器上所有账户。
pub(crate) fn user_programs() -> PathBuf {
    appdata().join("Microsoft\\Windows\\Start Menu\\Programs")
}

fn roots() -> Vec<PathBuf> {
    let mut out = vec![user_programs()];
    if let Ok(pd) = std::env::var("ProgramData") {
        out.push(PathBuf::from(pd).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    out
}

fn walk(dir: &Path, group: &str, depth: usize, out: &mut Vec<Entry>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(fname) = path.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
        if path.is_dir() {
            if depth > 0 {
                walk(&path, if depth == 2 { fname.as_str() } else { group }, depth - 1, out);
            }
            continue;
        }
        if !fname.to_lowercase().ends_with(".lnk") {
            continue;
        }
        let hidden = fname.ends_with(HIDDEN);
        let visible = fname.trim_end_matches(HIDDEN).to_string();
        let name = Path::new(&visible)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| visible.clone());
        out.push(Entry {
            path: path.to_string_lossy().to_string(),
            name,
            target: visible,
            group: group.to_string(),
            enabled: !hidden,
        });
    }
}

pub fn list() -> Vec<Entry> {
    let mut out = Vec::new();
    for root in roots() {
        walk(&root, "顶层", 2, &mut out);
    }
    out.sort_by(|a, b| a.group.cmp(&b.group).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

pub fn set_enabled(path: &str, enabled: bool) -> Result<(), String> {
    let from = PathBuf::from(path);
    if !from.exists() {
        return Err("找不到这个快捷方式".into());
    }
    let name = from.file_name().map(|n| n.to_string_lossy().to_string()).ok_or("路径不对")?;
    let next = if enabled {
        if !name.ends_with(HIDDEN) {
            return Ok(());
        }
        from.with_file_name(name.trim_end_matches(HIDDEN).to_string())
    } else {
        if name.ends_with(HIDDEN) {
            return Ok(());
        }
        from.with_file_name(format!("{}{}", name, HIDDEN))
    };
    fs::rename(&from, &next).map_err(|e| e.to_string())
}

pub fn remove(path: &str) -> Result<(), String> {
    let file = PathBuf::from(path);
    if file.exists() {
        fs::remove_file(&file).map_err(|e| e.to_string())?;
    }
    Ok(())
}
