use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// 「发送到」里的一个条目；关掉的会被挪到 ZoKey 自己的存放目录
#[derive(Serialize, Clone, Debug)]
pub struct Entry {
    pub file: String,
    pub name: String,
    pub target: String,
    pub enabled: bool,
}

pub fn sendto_dir() -> PathBuf {
    appdata().join("Microsoft\\Windows\\SendTo")
}

pub fn store_dir() -> PathBuf {
    super::paths::base().join("disabled").join("sendto")
}

fn appdata() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into()))
}

fn read_dir(dir: &Path, enabled: bool, out: &mut Vec<Entry>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(file) = path.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
        // desktop.ini 之类的隐藏文件不算
        if file.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        let name = Path::new(&file)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| file.clone());
        out.push(Entry { file: file.clone(), name, target: file, enabled });
    }
}

pub fn list() -> Vec<Entry> {
    let mut out = Vec::new();
    read_dir(&sendto_dir(), true, &mut out);
    read_dir(&store_dir(), false, &mut out);
    out.sort_by(|a, b| b.enabled.cmp(&a.enabled).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

pub fn set_enabled(file: &str, enabled: bool) -> Result<(), String> {
    let from = if enabled { store_dir().join(file) } else { sendto_dir().join(file) };
    let to = if enabled { sendto_dir().join(file) } else { store_dir().join(file) };
    if !from.exists() {
        return Err(format!("找不到 {}", file));
    }
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::rename(&from, &to).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn remove(file: &str) -> Result<(), String> {
    for dir in [sendto_dir(), store_dir()] {
        let path = dir.join(file);
        if path.exists() {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.').to_string();
    if trimmed.is_empty() { "佐键目标".into() } else { trimmed }
}

/// 用 WScript.Shell 建一个 .lnk。COM 的 IShellLink 代码更啰嗦，
/// v1 先用系统自带的 PowerShell 完成这一步。
pub fn add(name: &str, target: &str) -> Result<(), String> {
    let target_path = Path::new(target);
    if !target_path.exists() {
        return Err("目标路径不存在".into());
    }
    fs::create_dir_all(sendto_dir()).map_err(|e| e.to_string())?;
    let dest = sendto_dir().join(format!("{}.lnk", sanitize(name)));
    if dest.exists() {
        return Err("已经有同名目标".into());
    }
    let esc = |s: &str| s.replace('\'', "''");
    let script = format!(
        "$w=New-Object -ComObject WScript.Shell;$s=$w.CreateShortcut('{}');$s.TargetPath='{}';$s.Save()",
        esc(&dest.to_string_lossy()),
        esc(target)
    );
    // 走 hidden_command：powershell 是控制台程序，直接 spawn 会闪一个黑框，
    // `-WindowStyle Hidden` 只藏它自己的窗口，藏不住这层控制台
    let out = super::verbs::hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .output()
        .map_err(|e| format!("调用 PowerShell 失败：{}", e))?;
    if !dest.exists() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(())
}
