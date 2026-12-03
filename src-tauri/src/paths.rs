//! 配置放哪儿。
//!
//! 全部放在 exe 同目录，整个文件夹拷走就能带走配置（绿色版）。
//! 老版本用的是 `%APPDATA%\ZoKey`，启动时做一次搬迁。

use std::fs;
use std::path::PathBuf;

/// exe 所在目录；拿不到就退回当前工作目录
pub fn base() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 老版本的数据目录
fn legacy() -> PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(appdata).join("ZoKey")
}

/// 把 `%APPDATA%\ZoKey` 下的东西搬到 exe 旁边，只搬一次：
/// 目标已存在就不动，免得覆盖用户在新位置改过的配置。
pub fn migrate() {
    let old = legacy();
    let new = base();
    if old == new || !old.exists() {
        return;
    }

    for name in ["menu.json", "verb.log"] {
        let from = old.join(name);
        let to = new.join(name);
        if from.exists() && !to.exists() {
            let _ = fs::copy(&from, &to);
        }
    }

    for dir in ["icons", "disabled"] {
        let from = old.join(dir);
        let to = new.join(dir);
        if from.exists() && !to.exists() {
            let _ = fs::rename(&from, &to);
        }
    }
}
