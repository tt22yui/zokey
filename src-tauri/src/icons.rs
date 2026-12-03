//! 内置动作图标。
//!
//! 每个动作一枚多尺寸 .ico，编译进 exe；同步注册表时写到
//! exe 目录下的 `icons\`，菜单项的 Icon 值指向对应文件。
//! 之前所有项都指 zokey.exe，所以右键菜单里全长成应用图标。

use std::fs;
use std::path::{Path, PathBuf};

const ACTIONS: [(&str, &[u8]); 9] = [
    ("copy-name", include_bytes!("../icons/actions/copy-name.ico")),
    ("copy-path", include_bytes!("../icons/actions/copy-path.ico")),
    ("duplicate", include_bytes!("../icons/actions/duplicate.ico")),
    ("open-terminal", include_bytes!("../icons/actions/open-terminal.ico")),
    ("collect", include_bytes!("../icons/actions/collect.ico")),
    ("send-to-start", include_bytes!("../icons/actions/send-to-start.ico")),
    ("scatter", include_bytes!("../icons/actions/scatter.ico")),
    ("unblock", include_bytes!("../icons/actions/unblock.ico")),
    ("zokey", include_bytes!("../icons/actions/zokey.ico")),
];

pub fn dir() -> PathBuf {
    super::paths::base().join("icons")
}

/// 把内置图标落到磁盘，内容没变就跳过
pub fn ensure() -> Option<PathBuf> {
    let dir = dir();
    fs::create_dir_all(&dir).ok()?;
    for (name, bytes) in ACTIONS.iter() {
        let path = dir.join(format!("{}.ico", name));
        // 比内容而不是比长度：图标重新生成后长度可能撞上，那样就会一直用旧的
        let same = fs::read(&path).map(|old| old == *bytes).unwrap_or(false);
        if !same {
            let _ = fs::write(&path, bytes);
        }
    }
    Some(dir)
}

/// 某个动作的图标文件路径；动作没配图标（自定义项）就返回 None
pub fn for_action(dir: &Path, action: Option<&str>) -> Option<String> {
    let action = action?;
    let path = dir.join(format!("{}.ico", action));
    if path.exists() {
        Some(path.to_string_lossy().to_string())
    } else {
        None
    }
}
