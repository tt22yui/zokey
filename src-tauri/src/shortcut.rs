//! 建 / 读 Windows 快捷方式（.lnk）。
//!
//! 只走 COM 的 `IShellLinkW` + `IPersistFile`，Explorer 自己也是这么建的。
//! `sendto.rs` 那版借 `WScript.Shell` 绕了 PowerShell：代码短，但代价是起一个
//! 进程（一两秒），而且只能"写"，失败时只能靠"文件在不在"猜。
//! 这个动作用的是"读回目标 → 判冲突 → 再写"，拼两段 PowerShell 等于起两次进程，
//! 用户点完菜单马上就会去开始菜单里看，等不起。

use std::path::{Path, PathBuf};
use windows::core::{IUnknown, Interface, HSTRING, PCWSTR};
use windows::Win32::Storage::FileSystem::GetLongPathNameW;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

/// 本线程已经被别人以别的单元模型初始化过（不能由我们释放）
const RPC_E_CHANGED_MODE: i32 = 0x8001_0106u32 as i32;

/// 读回目标路径的缓冲区。`GetPath` 会静默截断，给够长路径的余量
const PATH_BUF: usize = 4096;

/// COM 的初始化凭证，Drop 时配对释放。
///
/// `--verb` 那条路径在 Tauri 起来之前就跑了，进程里没人初始化过 COM，
/// 所以这里自己 `CoInitializeEx`，不能指望别处已经做好。
/// 用 STA（APARTMENTTHREADED）是因为 `IShellLink` 就是按 apartment 模型设计的老组件。
pub struct Com {
    /// 只有"这次调用真的初始化成功"才需要 `CoUninitialize`；
    /// 被别人抢了模型（RPC_E_CHANGED_MODE）时 COM 照样能用，但不能由我们释放。
    owned: bool,
}

impl Com {
    pub fn init() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        // S_OK / S_FALSE（本线程早先初始化过）都算成功，且都要求配对一次 CoUninitialize
        if hr.is_ok() {
            return Ok(Com { owned: true });
        }
        if hr.0 == RPC_E_CHANGED_MODE {
            return Ok(Com { owned: false });
        }
        Err(format!("初始化 COM 失败（0x{:08X}）", hr.0))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.owned {
            unsafe { CoUninitialize() };
        }
    }
}

/// 转成 COM 要的宽字符串；`HSTRING` 自带结尾的 0，不用自己补
fn text(value: &str) -> HSTRING {
    HSTRING::from(value)
}

fn wide(path: &Path) -> HSTRING {
    text(path.to_string_lossy().as_ref())
}

/// 把 8.3 短名（`C:\Users\RUNNER~1\...`）展开成真实长名（`C:\Users\runneradmin\...`）。
///
/// 必须做：`IShellLink` 存的是字面值，但 `GetPath` 读回来的是 shell 命名空间规范化过的
/// 长名。写短名、读长名，两边比字面值就永远不相等 —— CI runner 的用户名 `runneradmin`
/// 有 8.3 别名 `RUNNER~1`，`%TEMP%` 正是那个短名，本地用户名没有别名所以看不出来。
///
/// 存短名本身也脆弱：哪天用户用 `fsutil 8dot3name` 关掉短名生成，快捷方式就指空。
/// 路径不存在（新建 .lnk 时它还没落地）或拿不到长名，原样返回，不报错。
pub fn long_name(path: &Path) -> PathBuf {
    let src: Vec<u16> = path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        // 先问要多大。返回 0 = 没什么可展开的（路径不存在、无权限、本来就没有别名）
        let need = GetLongPathNameW(PCWSTR(src.as_ptr()), None);
        if need == 0 {
            return path.to_path_buf();
        }
        let mut buf = vec![0u16; need as usize];
        let got = GetLongPathNameW(PCWSTR(src.as_ptr()), Some(&mut buf));
        // need 不含结尾的 0，但缓冲区不够时它会返回所需长度（含 0），两种情况都当失败
        if got == 0 || got as usize > buf.len() {
            return path.to_path_buf();
        }
        PathBuf::from(String::from_utf16_lossy(&buf[..got as usize]))
    }
}

fn shell_link() -> windows::core::Result<IShellLinkW> {
    unsafe { CoCreateInstance(&ShellLink, None::<&IUnknown>, CLSCTX_INPROC_SERVER) }
}

/// 在 `lnk` 处写一个指向 `target` 的快捷方式（同名文件直接整份覆盖）。
///
/// `workdir` 是快捷方式的"起始位置"：文件传它所在的目录，文件夹传它自己，
/// 这样从开始菜单点开时落在对的地方。
///
/// 三处路径都必须是绝对路径 —— `SetPath` 存的是字面值，存成相对的就指错了。
///
/// 写之前一律先展开成长名：读回来的一定是长名（`GetPath` 走 shell 命名空间），
/// 存短名的话调用方拿 `same_target` 一比就会被判成「指向别处」。
pub fn create(lnk: &Path, target: &Path, workdir: &Path, desc: &str) -> Result<(), String> {
    let target = long_name(target);
    let workdir = long_name(workdir);
    let lnk = long_name(lnk);
    let link = shell_link().map_err(|e| format!("建不了快捷方式对象：{e}"))?;
    unsafe {
        link.SetPath(&wide(&target)).map_err(|e| {
            // 超长路径时 SetPath 只会吐一个 0x80004005，写了等于没写
            long_path_hint(&target).unwrap_or_else(|| format!("设置目标路径失败：{e}"))
        })?;
        link.SetWorkingDirectory(&wide(&workdir)).map_err(|e| format!("设置工作目录失败：{e}"))?;
        // 备注只是"属性"对话框里的一句说明，设不上不影响快捷方式本身
        if !desc.is_empty() {
            let _ = link.SetDescription(&text(desc));
        }
        let file: IPersistFile = link.cast().map_err(|e| format!("取不到 IPersistFile：{e}"))?;
        // fremember = true：让这个 IPersistFile 记住新文件名（写回同一份）
        file.Save(&wide(&lnk), true).map_err(|e| format!("写入快捷方式失败：{e}"))
    }
}

/// 读一个 .lnk 现在指向哪。不是快捷方式、文件坏了、读不出来都返回 None。
pub fn target_of(lnk: &Path) -> Option<PathBuf> {
    let link = shell_link().ok()?;
    let file: IPersistFile = link.cast().ok()?;
    unsafe {
        file.Load(&wide(lnk), STGM_READ).ok()?;
        let mut buf = vec![0u16; PATH_BUF];
        // fflags = 0：要展开后的完整路径，好跟我们准备建的目标直接比字面值
        link.GetPath(&mut buf[..], std::ptr::null_mut(), 0).ok()?;
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        if end == 0 {
            // 空路径：可能指向的是个 PIDL（比如「此电脑」），没有能当文件路径用的目标
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..end])))
    }
}

/// 路径长到 `IShellLink` 收不下时给一句人话。
///
/// 260 是 `IShellLink` 自己的上限（不是 `MAX_PATH`），加 `\\?\` 前缀也绕不过去 ——
/// 它存的是给资源管理器用的路径字符串，不认那个前缀。所以这里只负责把报错说清楚，
/// 不做"想办法绕过"。
fn long_path_hint(target: &Path) -> Option<String> {
    const LIMIT: usize = 260;
    let text = target.to_string_lossy();
    let verbatim = text.starts_with(r"\\?\");
    if verbatim || text.chars().count() > LIMIT {
        return Some(format!("路径太长，Windows 快捷方式最多支持 {} 个字符", LIMIT));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zokey-lnk-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 比较路径时抹掉大小写和分隔符差异：GetPath 回来的是它自己那一套写法
    fn flat(p: &Path) -> String {
        p.to_string_lossy().replace('/', "\\").to_lowercase()
    }

    #[test]
    fn writes_then_reads_back_the_same_target() {
        // 测试进程里没人初始化过 COM（跟 --verb 那条路径一样），得自己来
        let com = Com::init().unwrap();
        let dir = scratch("roundtrip");
        let file = dir.join("季度报告.docx");
        fs::write(&file, "x").unwrap();
        let lnk = dir.join("季度报告.docx.lnk");

        create(&lnk, &file, &dir, "指向 季度报告.docx").unwrap();
        assert!(lnk.exists(), "没有落下文件");

        let back = target_of(&lnk).expect("读不回来");
        // 期望值也得过一遍 long_name：CI 上 %TEMP% 是 `RUNNER~1` 那种 8.3 短名，
        // 而 GetPath 回来的一定是展开后的 `runneradmin`
        assert_eq!(flat(&back), flat(&long_name(&file)));
        drop(com);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn garbage_file_has_no_target() {
        let com = Com::init().unwrap();
        let dir = scratch("garbage");
        let fake = dir.join("假的.lnk");
        fs::write(&fake, vec![0x41u8; 400]).unwrap();
        assert!(target_of(&fake).is_none());
        drop(com);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_or_non_shortcut_path_has_no_target() {
        let com = Com::init().unwrap();
        let dir = scratch("absent");
        // 不存在
        assert!(target_of(&dir.join("不存在.lnk")).is_none());
        // 是目录，不是快捷方式
        assert!(target_of(&dir).is_none());
        drop(com);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn short_names_expand_to_long_names() {
        // `C:\PROGRA~1` 几乎每台 Windows 都有；真没有（关掉了短名生成）就跳过，
        // 不让测试依赖环境
        let short = Path::new(r"C:\PROGRA~1");
        if !short.exists() {
            return;
        }
        assert_eq!(flat(&long_name(short)), r"c:\program files");
    }

    #[test]
    fn long_paths_get_a_readable_hint() {
        let ok = Path::new(r"C:\Users\me\Desktop\报告.docx");
        assert!(long_path_hint(ok).is_none());

        // 正好 260 个字符还不算超
        let exact = format!(r"C:\{}", "a".repeat(257));
        assert_eq!(exact.chars().count(), 260);
        assert!(long_path_hint(Path::new(&exact)).is_none());

        // 261 才超；此时 SetPath 只会吐 0x80004005
        let over = format!(r"C:\{}", "a".repeat(258));
        assert_eq!(over.chars().count(), 261);
        let hint = long_path_hint(Path::new(&over)).unwrap();
        assert!(hint.contains("260"), "{}", hint);

        // \\?\ 前缀也救不了：IShellLink 不认
        assert!(long_path_hint(Path::new(r"\\?\C:\a\b.txt")).is_some());
    }
}
