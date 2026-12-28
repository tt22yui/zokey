use crate::dialog;
use crate::shell;
use crate::shortcut;
use crate::startmenu;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// `CREATE_NO_WINDOW`：让控制台子系统程序在自己的窗口之外跑
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `CREATE_NEW_CONSOLE`：给子进程一个新控制台窗口（要看得见的终端用）
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// 起一个「不闪黑框」的子进程。
///
/// 佐键自己是 GUI 子系统（没有控制台），但它拉起来的多半是控制台程序
/// （cmd / wt / powershell）—— 创建时不带 `CREATE_NO_WINDOW`，Windows 就得为它们
/// 新分配一个控制台，用户看到的就是右键之后一闪而过的黑窗口。
///
/// 注意 `-WindowStyle Hidden` 之类只管程序自己的窗口，管不到这层控制台，
/// 只能在 CreateProcess 这一步拦，所以统一走这个入口。
///
/// `program` 收 `AsRef<OsStr>`：既要能传 `"cmd.exe"` 这种名字，也要能传
/// `wt.exe` 的绝对路径（应用执行别名不在 PATH 里，只能按路径起）。
pub fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new(program);
    // 必须是 Command 上手设，`CommandExt` 只对本进程起的子进程生效
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// 右键菜单命令行的执行端。带 --verb 启动时走这里，不开窗口。
///
/// `quoted` 由注册表命令行里的 `--quoted` 带进来（目前只有「复制路径」用它）。
pub fn run(verb: &str, args: &[String], quoted: bool) -> Result<(), String> {
    match verb {
        // 多选时每行一个，粘贴到表格或命令行都还能用
        "copy-name" => {
            let names: Result<Vec<String>, String> = args.iter().map(|a| file_name(a)).collect();
            copy(names?.join("\r\n"))
        }
        "copy-path" => copy(path_text(args, quoted)),
        "duplicate" => duplicate(args),
        "open-terminal" => open_terminal(args),
        "collect" => collect(args),
        "send-to-start" => send_to_start(args),
        "scatter" => {
            let mut done = Ok(());
            for path in args.iter().filter(|a| !a.trim().is_empty()) {
                if let Err(err) = scatter(path) {
                    done = Err(err);
                    break;
                }
            }
            done
        }
        "unblock" => unblock(args),
        other => Err(format!("未知动作 {}", other)),
    }
}

fn log(text: &str) {
    let dir = super::paths::base();
    // 脱敏放在唯一出口，而不是分散在各个调用点：以后新加一条日志也漏不出去
    let line = format!("{}\t{}\n", now(), redact(text));
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir.join("verb.log")) {
        use std::io::Write;
        let _ = f.write_all(line.as_bytes());
    }
}

/// 日志里不留真名：`「…」`里的项目名、`C:\…` 这类带用户名的绝对路径，一律打成占位符。
///
/// 弹框和返回给界面的报错保持原文 —— 用户得知道是哪一项出的问题；
/// 只有落盘的那一份走这里。`verb.log` 会跟着 exe 一起被拷走、被贴进 issue，
/// 用户整理过的资料名不该跟着流出去。
fn redact(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];

        // 「…」里放的永远是被操作的那一项的名字（本文件所有报错都这么写）
        if c == '「' {
            out.push_str("「…」");
            i += 1;
            while i < chars.len() && chars[i] != '」' {
                i += 1;
            }
            i += 1; // 跳过 」
            continue;
        }

        // 盘符路径（C:\ 、C:/）与 UNC 路径（\\server\share）
        let next = chars.get(i + 1).copied();
        let drive = c.is_ascii_alphabetic()
            && next == Some(':')
            && matches!(chars.get(i + 2).copied(), Some('\\') | Some('/'));
        let unc = c == '\\' && next == Some('\\');
        let word_start = i == 0
            || !(chars[i - 1].is_alphanumeric() || matches!(chars[i - 1], '_' | '.' | '-'));
        if word_start && (drive || unc) {
            out.push_str("<路径>");
            i += 2;
            while i < chars.len() && !is_path_end(chars[i]) {
                i += 1;
            }
            continue;
        }

        out.push(c);
        i += 1;
    }
    out
}

/// 路径在哪儿算结束：空白、引号、各种括号与分隔符
fn is_path_end(c: char) -> bool {
    c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | ')' | ']' | '}' | '>' | '|' | '」' | '。')
}

fn now() -> String {
    // 只用于日志前缀，取系统时间的秒级字符串
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    secs.to_string()
}

fn copy(text: String) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text).map_err(|e| e.to_string())
}

/// 多选时一行一项。带引号那一路输出 `"C:\a b.txt"`，
/// 贴进 cmd / 终端不会被路径里的空格截断；不带引号适合塞进 Excel 或别的程序。
fn path_text(args: &[String], quoted: bool) -> String {
    args.iter()
        .filter(|a| !a.trim().is_empty())
        .map(|a| if quoted { format!("\"{}\"", a) } else { a.clone() })
        .collect::<Vec<_>>()
        .join("\r\n")
}

/// 建副本：每个参数各拷一份到自己旁边，名字是「原名 - 副本.ext」。
///
/// 不走 collect 那套批量合并队列：每项独立、文件名也不冲突，资源管理器拆成几次
/// 调用结果一样，多选中途取消掉某一项也不会留下半成品。
fn duplicate(args: &[String]) -> Result<(), String> {
    let items: Vec<&String> = args.iter().filter(|a| !a.trim().is_empty()).collect();
    if items.is_empty() {
        return Err("没有选中任何项目".into());
    }

    // 一项失败不该让后面几项白跑，全做完再汇总
    let mut done = 0usize;
    let mut failed: Vec<String> = Vec::new();
    for item in &items {
        match duplicate_one(Path::new(item)) {
            Ok(_) => done += 1,
            Err(err) => failed.push(err),
        }
    }
    log(&format!("duplicate 收到 {} 项，成功 {} 失败 {}", items.len(), done, failed.len()));
    if failed.is_empty() {
        return Ok(());
    }
    Err(summarize(done, &failed))
}

fn duplicate_one(src: &Path) -> Result<PathBuf, String> {
    let label = name_of(src);
    if !src.exists() {
        return Err(format!("「{}」找不到了", label));
    }
    // 整棵目录树拷一份没有进度可看，与其让资源管理器像卡死一样等，不如直说
    if src.is_dir() {
        return Err(format!("「{}」是文件夹，建副本只处理文件", label));
    }
    let parent = src.parent().ok_or("没有上级目录")?;

    for n in 1..=99u32 {
        let dest = parent.join(copy_name(src, n)?);
        if dest.exists() {
            continue;
        }
        fs::copy(src, &dest).map_err(|e| format!("「{}」复制失败：{}", label, e))?;
        return Ok(dest);
    }
    Err(format!("「{}」的同名副本太多了，先清理一下", label))
}

/// 「a.txt」→「a - 副本.txt」，再撞名就是「a - 副本 (2).txt」——
/// 和资源管理器里 Ctrl+C / Ctrl+V 的命名习惯一致，用户不用重新认识一套规则。
fn copy_name(src: &Path, n: u32) -> Result<String, String> {
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .ok_or("拿不到名称")?;
    let ext = src.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    Ok(if n <= 1 {
        format!("{} - 副本{}", stem, ext)
    } else {
        format!("{} - 副本 ({}){}", stem, n, ext)
    })
}

/// 存「来自网络」标记的那个 NTFS 可选数据流
const ZONE_STREAM: &str = "Zone.Identifier";

/// 解除锁定：删掉 `:Zone.Identifier` 流。Windows 只把它藏在文件属性的一个复选框里，
/// 从压缩包解出来的一整棵目录得逐个点，所以文件夹按整棵子树处理。
///
/// 删不掉通常意味着本来就没有这个流 —— 那不算失败，也不弹窗打扰。
fn unblock(args: &[String]) -> Result<(), String> {
    let items: Vec<&String> = args.iter().filter(|a| !a.trim().is_empty()).collect();
    if items.is_empty() {
        return Err("没有选中任何项目".into());
    }

    let mut cleaned = 0usize;
    let mut missing: Vec<String> = Vec::new();
    for item in &items {
        let path = Path::new(item);
        if !path.exists() {
            missing.push(format!("「{}」找不到了", name_of(path)));
            continue;
        }
        cleaned += if path.is_dir() { unblock_tree(path) } else { usize::from(strip_zone(path)) };
    }
    log(&format!("unblock 收到 {} 项，清掉 {} 个文件的标记", items.len(), cleaned));
    if missing.is_empty() {
        return Ok(());
    }
    Err(missing.join("；"))
}

/// 清掉一个文件上的标记；本来就没有（或删不掉）返回 false
fn strip_zone(path: &Path) -> bool {
    let ads = format!("{}:{}", path.to_string_lossy(), ZONE_STREAM);
    fs::remove_file(ads).is_ok()
}

/// 递归清理一棵子树，返回清掉的个数
fn unblock_tree(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut cleaned = 0;
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        // 联接点 / 符号链接不跟进去：可能绕圈，也可能跨到别的盘上去
        if kind.is_symlink() {
            continue;
        }
        let path = entry.path();
        cleaned += if kind.is_dir() { unblock_tree(&path) } else { usize::from(strip_zone(&path)) };
    }
    // 目录自己也可能带标记（少见，但整包解开时会有）
    cleaned + usize::from(strip_zone(dir))
}

fn file_name(path: &str) -> Result<String, String> {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "拿不到名称".to_string())
}

/// 打开终端：多选时一个窗口开多个标签页（`wt -d A ; new-tab -d B`），
/// 而不是像以前那样只认第一个参数、把其余项默默丢掉。
///
/// 目标目录的推导：选文件夹用自己，选文件用它的上级；同一目录只留一个 ——
/// 在同一个文件夹里选 20 个文件，不该开出 20 个一模一样的标签页。
fn open_terminal(args: &[String]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let dirs = terminal_dirs(args);

    // Windows Terminal 优先。两个候选都是控制台程序，一律走 hidden_command，
    // 免得先闪一个黑框再出现真终端。
    for candidate in wt_candidates() {
        match hidden_command(&candidate).args(wt_args(&dirs)).spawn() {
            Ok(_) => {
                log(&format!("open-terminal 用 {}，{} 个目录", name_of(&candidate), dirs.len()));
                return Ok(());
            }
            Err(err) => log(&format!("open-terminal 起不了 wt：{}", err)),
        }
    }

    // 没有 Windows Terminal 的老机器：每个目录各开一个 cmd 窗口（和以前一样）。
    //
    // 工作目录交给 CreateProcess（`current_dir`），**不**在命令行里拼 `cd /d "…"`：
    // 那样得让一层 cmd 的引号穿过 `/C`、`start`、再一层 `/K` 的解析，Rust 拼出来的
    // `\"C:\a b\"` 到内层 cmd 已经不成样子，`cd` 收到一个带反斜杠引号的路径，
    // 报「文件名、目录名或卷标语法不正确」。
    // `CREATE_NEW_CONSOLE` 用来换掉 hidden_command 的隐藏控制台：这条路要的正是
    // 一个看得见的窗口（用户把默认终端设成 Windows Terminal 时，这个窗口也会被
    // 交给 Windows Terminal 托管）。
    let mut opened = 0usize;
    for dir in &dirs {
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.current_dir(dir).creation_flags(CREATE_NEW_CONSOLE);
        match cmd.spawn() {
            Ok(_) => opened += 1,
            Err(err) => log(&format!("open-terminal 起不了 cmd：{}", err)),
        }
    }
    if opened == 0 {
        return Err("打不开终端：没找到 Windows Terminal，也没能启动 cmd".into());
    }
    Ok(())
}

/// `wt.exe` 的候选位置，按优先级排：应用执行别名 → PATH 里的名字。
///
/// 为什么不能只写 `wt.exe` 让系统自己找：Store 装的 Windows Terminal 只是一个
/// **应用执行别名**，落在 `%LOCALAPPDATA%\Microsoft\WindowsApps\wt.exe`，而那个目录
/// **不保证在 PATH 里**（实测本机就没有）—— 按名字找只会 `program not found`，
/// 于是永远退到 cmd，用户看到的是一个没有标签页的老式窗口。
///
/// 反过来，便携版解压出来的 wt.exe 在用户自己加的目录里、不在别名位置上，
/// 所以两条都得试。
fn wt_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        out.push(alias_path(Path::new(&local)));
    }
    out.push(PathBuf::from("wt.exe"));
    out
}

/// 应用执行别名的固定位置：`%LOCALAPPDATA%\Microsoft\WindowsApps\wt.exe`
fn alias_path(local_appdata: &Path) -> PathBuf {
    local_appdata.join("Microsoft").join("WindowsApps").join("wt.exe")
}

/// wt 的命令行参数：第一段 `-d <目录>`，后面每段 `; new-tab -d <目录>`
fn wt_args(dirs: &[String]) -> Vec<String> {
    let mut argv = Vec::new();
    for (index, dir) in dirs.iter().enumerate() {
        if index > 0 {
            // `;` 必须是独立的一个参数，wt 靠它切分子命令
            argv.push(";".to_string());
            argv.push("new-tab".to_string());
        }
        argv.push("-d".to_string());
        argv.push(dir.clone());
    }
    argv
}

/// 选中项 → 要打开的目录列表（去重、保序）
fn terminal_dirs(args: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in args.iter().filter(|a| !a.trim().is_empty()) {
        let path = Path::new(raw);
        let dir = if path.is_dir() { path } else { path.parent().unwrap_or(Path::new(".")) };
        let text = dir.to_string_lossy().to_string();
        if !out.iter().any(|seen| seen.eq_ignore_ascii_case(&text)) {
            out.push(text);
        }
    }
    // 一个参数都没有（比如从命令行手敲）时退回当前目录
    if out.is_empty() {
        out.push(".".to_string());
    }
    out
}

/// 收进目录：一次用户操作可能被资源管理器拆成多次调用（每个选中的项目一次），
/// 所以先把路径塞进队列，抢到「主控」的那个等一小会儿，把整批一起处理。
fn collect(args: &[String]) -> Result<(), String> {
    let Some(paths) = take_batch(args) else {
        return Ok(()); // 不是主控：路径已经进队列，交给主控处理
    };
    // 留一行记录：这次收到几个参数、最终合并成几项（排查多选用）。
    // 只记数量 —— 原来的实现顺手记了前三项的文件名，用户整理过什么资料全在里面
    log(&format!("collect 收到 {} 个参数，合并 {} 项", args.len(), paths.len()));

    let lock = pending_dir().join(LEADER);
    let result = do_collect(&paths);
    let _ = fs::remove_file(&lock);
    result
}

fn pending_dir() -> PathBuf {
    super::paths::base().join("pending")
}

const LEADER: &str = "leader.lock";

/// 把这一批路径写进队列；只有抢到锁的那个返回整批，其余返回 None
fn take_batch(args: &[String]) -> Option<Vec<PathBuf>> {
    let dir = pending_dir();
    let _ = fs::create_dir_all(&dir);

    // 先把上一次遗留的（超过 2 秒的）清掉，免得被这次误收
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|x| x == "path").unwrap_or(false) {
                let old = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .map(|t| t.elapsed().map(|e| e.as_secs() > 2).unwrap_or(false))
                    .unwrap_or(false);
                if old {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }

    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    for (i, a) in args.iter().enumerate() {
        if a.trim().is_empty() {
            continue;
        }
        let name = format!("{:013}-{:06}-{}.path", stamp, std::process::id(), i);
        let _ = fs::write(dir.join(name), a);
    }

    let lock = dir.join(LEADER);
    let mut leader = fs::OpenOptions::new().write(true).create_new(true).open(&lock).is_ok();
    if !leader {
        // 锁太旧说明上一个主控异常退出，清掉再试一次
        let stale = fs::metadata(&lock)
            .and_then(|m| m.modified())
            .map(|t| t.elapsed().map(|e| e.as_secs() > 30).unwrap_or(false))
            .unwrap_or(false);
        if stale {
            let _ = fs::remove_file(&lock);
            leader = fs::OpenOptions::new().write(true).create_new(true).open(&lock).is_ok();
        }
    }
    if !leader {
        return None;
    }

    // 等其余调用把路径写完（资源管理器是连着调用的，几毫秒一个）
    std::thread::sleep(Duration::from_millis(350));

    let mut paths = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().map(|x| x == "path").unwrap_or(false))
            .collect();
        files.sort();
        for file in files {
            if let Ok(text) = fs::read_to_string(&file) {
                let text = text.trim().to_string();
                if !text.is_empty() {
                    let path = PathBuf::from(text);
                    if !paths.contains(&path) {
                        paths.push(path);
                    }
                }
            }
            let _ = fs::remove_file(&file);
        }
    }
    Some(paths)
}

/// 框里预填的名字：拿第一个文件的名字（不带扩展名）。
/// 第一个是文件夹时不预填它自己 —— 那会变成「自己装自己」，直接报错。
fn suggest_name(paths: &[PathBuf]) -> String {
    let stem = paths.first().filter(|p| p.is_file()).and_then(|p| p.file_stem());
    match stem {
        Some(name) if !name.is_empty() => name.to_string_lossy().to_string(),
        _ => "新建文件夹".to_string(),
    }
}

fn do_collect(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Err("没有选中任何项目".into());
    }

    let parent = paths[0].parent().ok_or("没有上级目录")?.to_path_buf();
    if paths.iter().any(|p| p.parent() != Some(parent.as_path())) {
        return Err("这些项目不在同一个文件夹里，先分开处理".into());
    }

    let label = if paths.len() == 1 {
        format!("把「{}」放进哪个文件夹？", name_of(&paths[0]))
    } else {
        format!("把这 {} 项放进哪个文件夹？", paths.len())
    };
    let hint = suggest_name(paths);

    // 设置了 ZOKEY_COLLECT_NAME 就不弹框，直接拿它当输入（自动化测试用）
    let raw = match std::env::var("ZOKEY_COLLECT_NAME") {
        Ok(name) => name,
        Err(_) => match dialog::ask("收进目录", &label, &hint)? {
            Some(text) => text,
            None => return Ok(()), // 取消
        },
    };

    let name = raw.trim().trim_end_matches(&['.', ' '][..]).to_string();
    if name.is_empty() {
        return Err("文件夹名不能为空".into());
    }
    if name == "." || name == ".." {
        return Err("这个名字不能用".into());
    }
    if name.chars().any(|c| "\\/:*?\"<>|".contains(c)) {
        return Err("文件夹名里不能有 \\ / : * ? \" < > | 这些字符".into());
    }

    collect_into(paths, &parent, &name)
}

/// 真正的搬运部分：建文件夹 + 逐个改名，先整体检查重名再动手
fn collect_into(paths: &[PathBuf], parent: &Path, name: &str) -> Result<(), String> {
    let target = parent.join(name);
    if paths.iter().any(|p| p == &target) {
        return Err("不能把项目放进它自己".into());
    }
    if target.exists() && !target.is_dir() {
        return Err(format!("已经有同名的文件「{}」", name));
    }

    for src in paths {
        if target.join(src.file_name().ok_or("拿不到名称")?).exists() {
            return Err(format!("「{}」里已经有同名的项目，换一个名字", name));
        }
    }

    fs::create_dir_all(&target).map_err(|e| format!("建不了文件夹：{}", e))?;
    for src in paths {
        let dest = target.join(src.file_name().ok_or("拿不到名称")?);
        fs::rename(src, &dest).map_err(|e| format!("移动「{}」失败：{}", name_of(src), e))?;
    }
    Ok(())
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

fn scatter(path: &str) -> Result<(), String> {
    let dir = Path::new(path);
    let parent = dir.parent().ok_or("没有上级目录")?;
    let name = dir.file_name().ok_or("拿不到名称")?.to_string_lossy().to_string();

    // 先给目录本身加一个随机 5 位后缀再解散：临时名字和同级都不重名，
    // 后面的搬运流程就按这个新名字的目录走，结束后整个目录删掉
    let staged = parent.join(suffixed(parent, &name)?);
    fs::rename(dir, &staged).map_err(|e| format!("给「{}」加后缀失败：{}", name, e))?;

    let children: Vec<PathBuf> = match fs::read_dir(&staged) {
        Ok(entries) => entries.flatten().map(|e| e.path()).collect(),
        Err(e) => {
            // 还没动过里面的东西，把名字改回去，别让失败留下一个改过名的目录
            let _ = fs::rename(&staged, dir);
            return Err(e.to_string());
        }
    };

    // 先检查再动手，避免移一半
    for child in &children {
        if parent.join(child.file_name().ok_or("拿不到名称")?).exists() {
            // 同样还没搬运，改回原名再报错
            let _ = fs::rename(&staged, dir);
            return Err(format!("「{}」已存在，先处理它", child.file_name().unwrap().to_string_lossy()));
        }
    }
    for child in &children {
        let dest = parent.join(child.file_name().ok_or("拿不到名称")?);
        fs::rename(child, dest).map_err(|e| e.to_string())?;
    }
    fs::remove_dir(&staged).map_err(|e| e.to_string())
}

/// 目录加后缀后的名字：`原名-a3f9k`。同级撞名就再抽一次。
fn suffixed(parent: &Path, name: &str) -> Result<String, String> {
    for _ in 0..16 {
        let candidate = format!("{}-{}", name, random_suffix());
        if !parent.join(&candidate).exists() {
            return Ok(candidate);
        }
    }
    Err(format!("给「{}」起临时名失败了，再试一次", name))
}

/// 随机 5 位小写字母 + 数字。种子取自标准库 `RandomState`（系统随机源），
/// 不额外引 rand 依赖；只用小写，避免 Windows 不区分大小写带来的撞名。
fn random_suffix() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut state = RandomState::new().build_hasher().finish() | 1;
    let mut out = String::with_capacity(5);
    for _ in 0..5 {
        // xorshift64：把一份随机种子展开成 5 个独立取值
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.push(CHARS[(state % CHARS.len() as u64) as usize] as char);
    }
    out
}

/// 「发送到开始菜单」：给每个选中项在用户开始菜单里放一个同名快捷方式。
///
/// 不需要 `collect` 那套批量合并：每个参数各建一个 .lnk，重复调用天然幂等
/// （同名且指向同一目标就覆盖），资源管理器拆成几次调用也不影响结果。
///
/// 这一层没有单元测试：它必然往真实的开始菜单目录里写东西，放进 CI 就是灾难。
/// 纯逻辑（名称推导、落点拼接、冲突判定、失败汇总）都拆成了下面的小函数单测，
/// 这里剩下的只有"读环境、要 COM、逐个跑"，由人工验证覆盖。
fn send_to_start(args: &[String]) -> Result<(), String> {
    let items: Vec<&String> = args.iter().filter(|a| !a.trim().is_empty()).collect();
    if items.is_empty() {
        return Err("没有选中任何项目".into());
    }

    let dir = startmenu::user_programs();
    fs::create_dir_all(&dir).map_err(|e| format!("打不开开始菜单目录：{}", e))?;

    // --verb 这条路径在 Tauri 起来之前跑，进程里没人初始化过 COM
    let com = shortcut::Com::init()?;

    // 逐项处理：一项失败不该让后面几项白跑，全做完再把失败汇总成一条
    let mut done = 0usize;
    let mut failed: Vec<String> = Vec::new();
    for item in &items {
        match publish(&dir, Path::new(item)) {
            Ok(()) => done += 1,
            Err(err) => failed.push(err),
        }
    }
    drop(com);

    log(&format!("send-to-start 收到 {} 项，成功 {} 失败 {}", items.len(), done, failed.len()));
    if failed.is_empty() {
        return Ok(());
    }
    Err(summarize(done, &failed))
}

/// 处理其中一项。失败时返回的这句话要能直接拼进给用户看的汇总里。
fn publish(dir: &Path, item: &Path) -> Result<(), String> {
    let label = name_of(item);
    if label.is_empty() {
        // 盘根这种没有名字的路径做不出同名快捷方式
        return Err("这个位置不在开始菜单里处理".into());
    }
    if !item.exists() {
        return Err(format!("「{}」找不到了", label));
    }

    let target = absolute(item);
    let is_dir = target.is_dir();
    let lnk = shortcut_path(dir, &target, is_dir)?;

    // 同名 .lnk 的处理：指向同一个目标就覆盖（等于重复点一次刷新），
    // 指向别处一律不动 —— 那可能是别人的快捷方式，也可能是用户自己建的
    let exists = lnk.exists();
    let existing = if exists { shortcut::target_of(&lnk) } else { None };
    match clash(exists, existing.as_deref(), &target) {
        Clash::Free | Clash::Same => {}
        Clash::Other => {
            return Err(format!("「{}」已存在同名快捷方式且指向别处，未覆盖", label));
        }
        Clash::Unreadable => {
            return Err(format!("「{}」已存在同名快捷方式，但读不出它指向哪，未覆盖", label));
        }
    }

    // 文件拿它所在的目录、文件夹拿它自己当"起始位置"，从开始菜单点开时落在对的地方
    let workdir = match target.parent() {
        Some(parent) if !is_dir => parent.to_path_buf(),
        _ => target.clone(),
    };
    let desc = format!("指向 {}", label);
    shortcut::create(&lnk, &target, &workdir, &desc)
        .map_err(|e| format!("「{}」建快捷方式失败：{}", label, e))?;
    // 开始菜单要是正开着，得让它知道多了这一项，否则要关掉重开才看见
    shell::notify_created(&lnk);
    Ok(())
}

/// 同名 .lnk 的处置方式
#[derive(Debug, PartialEq)]
enum Clash {
    /// 没有同名文件，直接建
    Free,
    /// 有同名快捷方式，指向同一个目标 —— 覆盖它，等于刷新
    Same,
    /// 有同名快捷方式，但目标读不出来
    Unreadable,
    /// 有同名快捷方式，指向别的目标 —— 不覆盖
    Other,
}

fn clash(exists: bool, existing: Option<&Path>, target: &Path) -> Clash {
    if !exists {
        return Clash::Free;
    }
    match existing {
        Some(found) if same_target(found, target) => Clash::Same,
        Some(_) => Clash::Other,
        None => Clash::Unreadable,
    }
}

/// 两个路径是不是指同一个东西：Windows 路径不分大小写，目录还可能带个尾斜杠。
///
/// 分隔符也得先统一：`--verb send-to-start "C:/Users/me/a.txt"` 和资源管理器给的
/// `C:\Users\me\a.txt` 是同一个文件，不归一化就会被判成「指向别处」、白拒一次。
///
/// 8.3 短名同样得先展开：`RUNNER~1` 和 `runneradmin` 是同一个目录，但 `target_of`
/// 读回来的一定是长名，命令行那头给的可能是短名，不展开就又是一次误拒。
fn same_target(a: &Path, b: &Path) -> bool {
    fn norm(p: &Path) -> String {
        shortcut::long_name(p).to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
    }
    norm(a) == norm(b)
}

/// 快捷方式的名字：原名称去掉扩展名，再加 .lnk。
///
/// `报告.docx` → `报告.lnk`，开始菜单里显示成「报告」。文件类型也就是个 docx，
/// 把它顶在名字里反而占位置，同一个目录下的报告.docx / 报告.xlsx 看起来也更像一族。
///
/// 代价是要知道它是不是文件夹：`2024.06` 这种带点的**文件夹**不能被当成
/// "扩展名是 .06"。所以调用方把 `is_dir` 传进来（此时路径已确认存在，
/// 结果可靠），而不是在这儿猜。
///
/// 副作用：同目录下 `报告.docx` 与 `报告.xlsx` 会算成同一个 `报告.lnk`。
/// 后到的那个走进 `Clash::Other`，报「已存在同名快捷方式且指向别处，未覆盖」——
/// 宁可让用户知道撞名了，也不覆盖掉前一个。
fn shortcut_file_name(item: &Path, is_dir: bool) -> Result<String, String> {
    let full = item.file_name().map(|n| n.to_string_lossy().to_string()).ok_or("拿不到名称")?;
    if full.is_empty() {
        return Err("拿不到名称".into());
    }
    let name = if is_dir {
        full
    } else {
        // file_stem 只砍最后一个点之后的部分：`v1.2 报告.final.docx` → `v1.2 报告.final`
        item.file_stem().map(|s| s.to_string_lossy().to_string()).filter(|s| !s.is_empty()).unwrap_or(full)
    };
    Ok(format!("{}.lnk", name))
}

/// 落在开始菜单目录下的哪个位置
fn shortcut_path(dir: &Path, item: &Path, is_dir: bool) -> Result<PathBuf, String> {
    Ok(dir.join(shortcut_file_name(item, is_dir)?))
}

/// 手工在命令行敲相对路径时补成绝对的：`SetPath` 存的是字面值，
/// 存成相对的就换个工作目录指错了
fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir().map(|dir| dir.join(path)).unwrap_or_else(|_| path.to_path_buf())
}

/// 失败汇总：成功的报个数，失败的逐条列出来，中间用分号隔开
fn summarize(done: usize, failed: &[String]) -> String {
    let head = if done > 0 { format!("{} 项已加入开始菜单，", done) } else { String::new() };
    format!("{}{}", head, failed.join("；"))
}

/// 命令行入口：失败时既写日志，也弹一个提示框（不然用户完全不知道发生了什么）
pub fn run_quiet(verb: &str, args: &[String], quoted: bool) {
    if let Err(err) = run(verb, args, quoted) {
        // 只记动作名和参数个数。原来这里把整个 args 用 `{:?}` 打出来，
        // 一条失败记录里就是 `["C:\\Users\\张三\\Desktop\\…"]` —— 连用户名一起进日志
        report(&format!("{} 失败（{} 项）：{}", verb, args.len(), err));
    }
}

/// 出错时的统一出口：写日志 + 弹提示框（自动化测试只写日志，不打扰）
///
/// 两边内容不一样：弹框用原文（用户得看清是哪一项出的问题），日志在 `log` 里脱敏。
pub fn report(err: &str) {
    log(err);
    if std::env::var_os("ZOKEY_COLLECT_NAME").is_none() {
        dialog::alert("佐键", err);
    }
}

/// 读进程内扩展写下的选择清单：一行一个路径，读完就删。
///
/// 扩展在 explorer 进程里写、exe 在这里读。用临时文件而不是管道，是为了不把
/// 资源管理器的菜单线程卡在同步写上 —— PowerRename 那条管道就有这个隐患。
pub fn read_batch(path: &str) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(path);
    Ok(text
        .lines()
        .map(|line| line.trim_end_matches('\r').to_string())
        .filter(|line| !line.is_empty())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zokey-test-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn redacts_names_and_paths() {
        // 「…」里是项目名，一律抹掉；外面的说明文字保留，排查还得靠它
        assert_eq!(
            redact("duplicate 收到 2 项，成功 0 失败 1；「2026年度考核表.docx」找不到了"),
            "duplicate 收到 2 项，成功 0 失败 1；「…」找不到了"
        );
        // 失败的参数列表曾经是 `["C:\\Users\\张三\\Desktop\\a.txt"]`，现在整段换成 <路径>
        assert_eq!(
            redact(r#"collect 失败（1 项）：["C:\Users\张三\Desktop\a.txt"] 已被占用"#),
            r#"collect 失败（1 项）：["<路径>"] 已被占用"#
        );
        // 正斜杠、UNC 一样处理
        assert_eq!(redact("在 C:/Users/me/文档 里打开失败"), "在 <路径> 里打开失败");
        assert_eq!(redact(r"读不到 \\nas\团队\资料.xlsx"), r"读不到 <路径>");
        // 不含名字的报错原样保留
        assert_eq!(redact("没有选中任何项目"), "没有选中任何项目");
        assert_eq!(redact("未知动作 foo"), "未知动作 foo");
        // 不是词首的冒号不算盘符（别把 `见 a:1` 这种误伤）
        assert_eq!(redact("见 a:1"), "见 a:1");
    }

    #[test]
    fn suggests_first_file_name() {
        let dir = scratch("suggest");
        let file = dir.join("季度报告.docx");
        fs::write(&file, "x").unwrap();
        let folder = dir.join("相册");
        fs::create_dir_all(&folder).unwrap();

        // 单个文件 → 预填它的名字（不带扩展名）
        assert_eq!(suggest_name(&[file.clone()]), "季度报告");
        // 多个文件时看第一个
        let other = dir.join("b.txt");
        fs::write(&other, "y").unwrap();
        assert_eq!(suggest_name(&[file, other]), "季度报告");
        // 第一个是文件夹 → 不预填它自己，用占位名
        assert_eq!(suggest_name(&[folder]), "新建文件夹");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn moves_files_into_new_folder() {
        let dir = scratch("files");
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        fs::write(&a, "1").unwrap();
        fs::write(&b, "2").unwrap();

        collect_into(&[a.clone(), b.clone()], &dir, "归档").unwrap();

        assert!(!a.exists() && !b.exists());
        assert!(dir.join("归档").join("a.txt").exists());
        assert!(dir.join("归档").join("b.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn moves_a_folder_too() {
        let dir = scratch("folder");
        let inner = dir.join("inner");
        fs::create_dir_all(&inner).unwrap();
        fs::write(inner.join("x.txt"), "x").unwrap();

        collect_into(&[inner.clone()], &dir, "打包").unwrap();

        assert!(dir.join("打包").join("inner").join("x.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_when_target_has_same_name() {
        let dir = scratch("clash");
        let a = dir.join("a.txt");
        fs::write(&a, "1").unwrap();
        fs::create_dir_all(dir.join("归档")).unwrap();
        fs::write(dir.join("归档").join("a.txt"), "旧的").unwrap();

        let err = collect_into(&[a.clone()], &dir, "归档").unwrap_err();
        assert!(err.contains("同名"), "{}", err);
        assert!(a.exists(), "失败时不能动原文件");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_to_move_into_itself() {
        let dir = scratch("self");
        let inner = dir.join("inner");
        fs::create_dir_all(&inner).unwrap();

        let err = collect_into(&[inner.clone()], &dir, "inner").unwrap_err();
        assert!(err.contains("自己"), "{}", err);
        assert!(inner.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn existing_folder_is_reused() {
        let dir = scratch("reuse");
        let a = dir.join("a.txt");
        fs::write(&a, "1").unwrap();
        fs::create_dir_all(dir.join("已有的")).unwrap();

        collect_into(&[a.clone()], &dir, "已有的").unwrap();
        assert!(dir.join("已有的").join("a.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shortcut_name_drops_extension() {
        // 文件：砍掉扩展名，开始菜单里显示成「报告」
        let file = Path::new(r"C:\Users\me\Desktop\报告.docx");
        assert_eq!(shortcut_file_name(file, false).unwrap(), "报告.lnk");
        // 只砍最后一个点，前面那些点属于名字本身
        let dotted = Path::new(r"C:\Users\me\Desktop\v1.2 报告.final.docx");
        assert_eq!(shortcut_file_name(dotted, false).unwrap(), "v1.2 报告.final.lnk");
        // 没有扩展名的文件原样加 .lnk
        let bare = Path::new(r"C:\Users\me\Desktop\Makefile");
        assert_eq!(shortcut_file_name(bare, false).unwrap(), "Makefile.lnk");
        // 文件夹：不砍。「2024.06」里的 .06 不是扩展名
        let folder = Path::new(r"C:\Users\me\Desktop\相册");
        assert_eq!(shortcut_file_name(folder, true).unwrap(), "相册.lnk");
        let dotted_folder = Path::new(r"C:\Users\me\图片\2024.06");
        assert_eq!(shortcut_file_name(dotted_folder, true).unwrap(), "2024.06.lnk");
        // 没有文件名的路径（盘根）报错，而不是拼出一个空名的 .lnk
        assert!(shortcut_file_name(Path::new("C:\\"), false).is_err());
    }

    #[test]
    fn shortcut_path_joins_into_start_menu_dir() {
        let dir = Path::new(r"C:\Users\me\AppData\Roaming\Microsoft\Windows\Start Menu\Programs");
        let item = Path::new(r"C:\Users\me\Desktop\报告.docx");
        assert_eq!(
            shortcut_path(dir, item, false).unwrap(),
            Path::new(r"C:\Users\me\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\报告.lnk")
        );
        // 同名不同类型的两个文件会撞在同一个落点上 —— 后到的走 Clash::Other 被拒，
        // 不会静默覆盖。这个断言是给"去掉扩展名"这个决定的代价留个记录。
        let other = Path::new(r"C:\Users\me\Desktop\报告.xlsx");
        assert_eq!(shortcut_path(dir, other, false).unwrap(), shortcut_path(dir, item, false).unwrap());
    }

    #[test]
    fn clash_follows_existing_shortcut_target() {
        let target = Path::new(r"C:\Users\me\Desktop\报告.docx");

        // 目录里没有同名 .lnk → 随便建
        assert_eq!(clash(false, None, target), Clash::Free);

        // 指向同一个目标 → 覆盖（重复点一次就是刷新）
        assert_eq!(clash(true, Some(target), target), Clash::Same);
        // 大小写不同还是同一个文件
        let upper = Path::new(r"C:\USERS\ME\DESKTOP\报告.DOCX");
        assert_eq!(clash(true, Some(upper), target), Clash::Same);

        // 指向别的目标 → 不覆盖
        let other = Path::new(r"C:\Users\me\Desktop\别的.docx");
        assert_eq!(clash(true, Some(other), target), Clash::Other);

        // 有同名文件但读不出目标 → 也不动，宁可报错也别乱覆盖
        assert_eq!(clash(true, None, target), Clash::Unreadable);
    }

    #[test]
    fn folder_shortcut_ignores_trailing_slash() {
        let folder = Path::new(r"C:\Users\me\Desktop\相册");
        let stored = Path::new(r"C:\Users\me\Desktop\相册\");
        assert_eq!(clash(true, Some(stored), folder), Clash::Same);
    }

    #[test]
    fn forward_slashes_count_as_the_same_target() {
        // 第三方/命令行传正斜杠是常事：判成「指向别处」就会白拒一次刷新
        let win = Path::new(r"C:\Users\me\Desktop\报告.docx");
        assert!(same_target(Path::new("C:/Users/me/Desktop/报告.docx"), win));
        assert_eq!(clash(true, Some(Path::new("C:/Users/me/Desktop/报告.docx")), win), Clash::Same);
        // 大小写混着来也一样
        assert!(same_target(Path::new("c:/users/ME/desktop/报告.DOCX"), win));
        // 但真的换了目标还是得拒
        assert_eq!(clash(true, Some(Path::new("C:/Users/me/Desktop/别的.docx")), win), Clash::Other);
    }

    #[test]
    fn relative_path_is_made_absolute() {
        let abs = Path::new(r"C:\Users\me\Desktop\报告.docx");
        assert_eq!(absolute(abs), abs.to_path_buf());

        let rel = absolute(Path::new("报告.docx"));
        assert!(rel.is_absolute(), "{:?}", rel);
        assert_eq!(rel.file_name().unwrap(), std::ffi::OsStr::new("报告.docx"));
    }

    #[test]
    fn failure_summary_lists_each_item() {
        // 一条都没成功时不提"0 项已加入"
        let failed = vec!["「照片」已存在同名快捷方式且指向别处，未覆盖".to_string()];
        assert_eq!(summarize(0, &failed), "「照片」已存在同名快捷方式且指向别处，未覆盖");

        // 有成功的先报个数，失败项用分号隔开
        let failed = vec![
            "「照片」已存在同名快捷方式且指向别处，未覆盖".to_string(),
            "「报告.docx」找不到了".to_string(),
        ];
        assert_eq!(
            summarize(2, &failed),
            "2 项已加入开始菜单，「照片」已存在同名快捷方式且指向别处，未覆盖；「报告.docx」找不到了"
        );
    }

    #[test]
    fn batch_list_is_read_and_removed() {
        let dir = scratch("batch");
        let file = dir.join("list.txt");
        // 扩展写的是 CRLF 结尾，末尾还会多一个空行
        fs::write(&file, "C:\\a\\一.txt\r\nC:\\a\\二.txt\r\nC:\\a b\\三.txt\r\n").unwrap();

        let list = read_batch(&file.to_string_lossy()).unwrap();
        assert_eq!(list, vec!["C:\\a\\一.txt", "C:\\a\\二.txt", "C:\\a b\\三.txt"]);
        assert!(!file.exists(), "读完要自己删掉，否则临时目录里全是残渣");

        // 文件没了要报错，而不是悄悄返回空列表（那会变成「静默什么都不做」）
        assert!(read_batch(&file.to_string_lossy()).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn batch_list_ignores_blank_lines() {
        let dir = scratch("batch-blank");
        let file = dir.join("list.txt");
        fs::write(&file, "\r\nC:\\a.txt\r\n\r\n").unwrap();

        assert_eq!(read_batch(&file.to_string_lossy()).unwrap(), vec!["C:\\a.txt"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn terminal_dirs_dedupes_and_maps_files_to_parent() {
        let dir = scratch("terminal-dirs");
        let sub = dir.join("子目录");
        fs::create_dir_all(&sub).unwrap();
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        fs::write(&a, "1").unwrap();
        fs::write(&b, "2").unwrap();

        let list = |paths: &[&Path]| -> Vec<String> {
            let args: Vec<String> = paths.iter().map(|p| p.to_string_lossy().to_string()).collect();
            terminal_dirs(&args)
        };

        // 同目录的两个文件 → 只开一个标签页
        assert_eq!(list(&[&a, &b]).len(), 1);
        // 文件夹用它自己，文件用它上级：两个不同目录 → 两个标签页，顺序按传入
        let dirs = list(&[&a, &sub]);
        assert_eq!(dirs.len(), 2);
        assert!(dirs[0].eq_ignore_ascii_case(&dir.to_string_lossy()));
        assert!(dirs[1].ends_with("子目录"));
        // 大小写不同的同一个目录不该算两项
        let upper = dir.to_string_lossy().to_uppercase().to_string();
        assert_eq!(terminal_dirs(&[dir.to_string_lossy().to_string(), upper]).len(), 1);
        // 一个参数都没有 → 退回当前目录
        assert_eq!(terminal_dirs(&[]), vec![".".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn wt_args_chain_tabs_with_semicolon() {
        let dirs = vec![r"C:\a".to_string(), r"C:\b c".to_string()];
        assert_eq!(
            wt_args(&dirs),
            vec!["-d", r"C:\a", ";", "new-tab", "-d", r"C:\b c"]
        );
        // 单个目录保持老写法：wt -d <目录>
        assert_eq!(wt_args(&dirs[..1]), vec!["-d", r"C:\a"]);
    }

    /// 应用执行别名的位置是死的：`%LOCALAPPDATA%\Microsoft\WindowsApps\wt.exe`
    #[test]
    fn wt_alias_lives_under_local_appdata() {
        assert_eq!(
            alias_path(Path::new(r"C:\Users\me\AppData\Local")),
            Path::new(r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\wt.exe")
        );
    }

    /// 候选表必须**始终**留一条按名字起的退路（便携版 wt.exe 不在别名位置上），
    /// 别名那条则按 `LOCALAPPDATA` 有没有来决定 —— 两者任一缺失都会让「打开终端」
    /// 悄悄退成 cmd 窗口。
    #[test]
    fn wt_candidates_keep_the_path_fallback_last() {
        let list = wt_candidates();
        assert_eq!(list.last().unwrap(), Path::new("wt.exe"), "{:?}", list);
        assert!(!list.is_empty());
        if std::env::var_os("LOCALAPPDATA").is_some() {
            assert!(list.len() == 2, "有 LOCALAPPDATA 时别名排在前面：{:?}", list);
            assert!(list[0].ends_with(r"Microsoft\WindowsApps\wt.exe"), "{:?}", list[0]);
        }
    }

    #[test]
    fn copy_name_matches_windows_habits() {
        let file = Path::new(r"C:\a\报告.docx");
        assert_eq!(copy_name(file, 1).unwrap(), "报告 - 副本.docx");
        assert_eq!(copy_name(file, 2).unwrap(), "报告 - 副本 (2).docx");
        // 只砍最后一个点：前面的点是名字的一部分
        let dotted = Path::new(r"C:\a\v1.2 报告.final.docx");
        assert_eq!(copy_name(dotted, 1).unwrap(), "v1.2 报告.final - 副本.docx");
        // 没有扩展名就不加多余的点
        let bare = Path::new(r"C:\a\Makefile");
        assert_eq!(copy_name(bare, 1).unwrap(), "Makefile - 副本");
    }

    #[test]
    fn duplicates_beside_the_original() {
        let dir = scratch("dup");
        let a = dir.join("a.txt");
        fs::write(&a, "1").unwrap();

        let first = duplicate_one(&a).unwrap();
        assert_eq!(first, dir.join("a - 副本.txt"));
        assert_eq!(fs::read_to_string(&first).unwrap(), "1");
        assert!(a.exists(), "原文件不能动");

        // 再点一次：不覆盖上一份，编号往后排
        let second = duplicate_one(&a).unwrap();
        assert_eq!(second, dir.join("a - 副本 (2).txt"));
        assert!(first.exists() && second.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_refuses_folders() {
        let dir = scratch("dup-dir");
        let inner = dir.join("inner");
        fs::create_dir_all(&inner).unwrap();

        let err = duplicate_one(&inner).unwrap_err();
        assert!(err.contains("文件夹"), "{}", err);
        assert!(inner.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn paths_are_quoted_only_when_asked() {
        let args = vec![r"C:\a b\报告.docx".to_string(), r"C:\c.txt".to_string(), "  ".into()];

        assert_eq!(path_text(&args, false), "C:\\a b\\报告.docx\r\nC:\\c.txt");
        assert_eq!(path_text(&args, true), "\"C:\\a b\\报告.docx\"\r\n\"C:\\c.txt\"");
        // 一个参数都没有时是空串，不该粘出一行空行
        assert_eq!(path_text(&[], true), "");
    }

    #[test]
    fn unblock_strips_the_zone_stream() {
        let dir = scratch("zone");
        let file = dir.join("downloaded.zip");
        fs::write(&file, "x").unwrap();
        // Windows 允许用「文件:流名」直接写到可选数据流
        let ads = format!("{}:{}", file.to_string_lossy(), ZONE_STREAM);
        fs::write(&ads, "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();

        assert!(strip_zone(&file), "有标记时要能删掉");
        assert!(!strip_zone(&file), "本来就没有标记时返回 false，不当成失败");
        assert!(file.exists(), "原文件不能动");

        // 文件夹：整棵子树一起清
        let sub = dir.join("sub");
        fs::create_dir_all(&sub).unwrap();
        let inner = sub.join("b.txt");
        fs::write(&inner, "y").unwrap();
        let inner_ads = format!("{}:{}", inner.to_string_lossy(), ZONE_STREAM);
        fs::write(&inner_ads, "z").unwrap();

        assert_eq!(unblock_tree(&dir), 1);
        assert!(fs::read(&inner_ads).is_err(), "子树里的标记也该没了");
        assert!(inner.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scatter_suffix_is_five_lowercase_alnum() {
        for _ in 0..50 {
            let s = random_suffix();
            assert_eq!(s.len(), 5);
            assert!(s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
        }
        // 两次连续取值不应该总是一样（种子确实是随机的）
        let picks: std::collections::HashSet<String> = (0..8).map(|_| random_suffix()).collect();
        assert!(picks.len() > 1);
    }

    #[test]
    fn suffixed_skips_names_already_taken() {
        let dir = scratch("suffix");
        fs::create_dir_all(dir.join("资料")).unwrap();
        let first = suffixed(&dir, "资料").unwrap();
        assert!(first.starts_with("资料-"));
        assert_eq!(first.len(), "资料-".len() + 5);
        assert!(!dir.join(&first).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scatter_moves_children_up_and_removes_folder() {
        let dir = scratch("scatter");
        let folder = dir.join("待拆");
        fs::create_dir_all(folder.join("子目录")).unwrap();
        fs::write(folder.join("a.txt"), "1").unwrap();
        fs::write(folder.join("子目录").join("b.txt"), "2").unwrap();

        scatter(&folder.to_string_lossy()).unwrap();

        assert!(!folder.exists(), "解散完原目录要消失");
        assert!(dir.join("a.txt").exists());
        assert!(dir.join("子目录").join("b.txt").exists());
        // 上一层只留下搬上来的东西，不留带随机后缀的空壳
        let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scatter_conflict_restores_original_name() {
        let dir = scratch("scatter-clash");
        let folder = dir.join("待拆");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.txt"), "1").unwrap();
        fs::write(dir.join("a.txt"), "outer").unwrap();

        assert!(scatter(&folder.to_string_lossy()).is_err());
        // 失败时不能把子项搬出去，也不能留下带后缀的改名目录
        assert!(folder.exists(), "冲突时要改回原名");
        assert!(folder.join("a.txt").exists());
        assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "outer");
        let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
