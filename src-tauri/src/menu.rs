use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use winreg::enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS};
use winreg::RegKey;

/// 一条佐键自己的右键菜单项
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Item {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub desc: String,
    pub scopes: Vec<String>,
    #[serde(default)]
    pub enabled: bool,
    /// 内置动作：copy-name / copy-path / duplicate / open-terminal / collect /
    /// send-to-start / scatter / unblock
    #[serde(default)]
    pub action: Option<String>,
    /// 「复制路径」要不要给每项包上双引号：带空格的路径贴进终端时不会被截断。
    /// 只有 copy-path 用得上，其余动作读了也无视
    #[serde(default)]
    pub quoted: bool,
    /// 是否「只支持单选」：选中多项时这一项不出现。
    ///
    /// `None` = 配置里没有这个字段（老配置，或者刚从上一版升级上来）—— 按动作取默认值，
    /// 见 `default_single()`。`Some(true/false)` = 用户在界面上明确选过，**任何地方都不许
    /// 覆盖**：它曾经是 `bool`、每次 `load()` 都按动作重算，界面上关掉/打开的选择会被
    /// 下一次启动静默改回去。
    #[serde(default)]
    pub single: Option<bool>,
}

fn default_title() -> String {
    "佐键".into()
}

fn default_true() -> bool {
    true
}

/// 右键菜单页的完整状态：条目 + 结构（收进一个子菜单，或平铺到一级菜单）
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MenuState {
    pub items: Vec<Item>,
    #[serde(default = "default_title")]
    pub title: String,
    /// 总开关：关着就不往注册表写任何东西，右键菜单里也不会有佐键
    #[serde(default)]
    pub enabled: bool,
    /// 子菜单末尾那项「打开佐键」：它不在 items 里（不能改名/排序），
    /// 但界面上要能看见、能关；老配置没有这个字段时按开着处理
    #[serde(default = "default_true")]
    pub open: bool,
}

impl Default for MenuState {
    fn default() -> Self {
        MenuState { items: defaults(), title: default_title(), enabled: false, open: true }
    }
}

/// 每个作用域对应注册表里的一段路径
const SCOPES: [(&str, &str, &str); 4] = [
    ("file", "*", "Software\\Classes\\*\\shell"),
    ("folder", "Directory", "Software\\Classes\\Directory\\shell"),
    ("bg", "Directory\\Background", "Software\\Classes\\Directory\\Background\\shell"),
    ("desktop", "DesktopBackground", "Software\\Classes\\DesktopBackground\\shell"),
];

/// 折叠时那个父菜单的键名
const PARENT: &str = "ZoKey";

/// 进程内扩展的 DLL 文件名：必须和 exe 放在同一目录（绿色版解压即用）
const SHELL_EXT_DLL: &str = "zokey_shell_ext.dll";

/// 扩展的 CLSID，**必须与 `shell-ext/src/lib.rs` 里的 `CLSID` 逐位一致**
const SHELL_EXT_CLSID: &str = "{6E1F4B62-9D3A-4F71-8C0B-2A5D7E3B9C41}";

/// 子菜单末尾固定多出来的那一项：打开本程序
const OPEN_LABEL: &str = "打开佐键";

pub fn config_path() -> PathBuf {
    super::paths::base().join("menu.json")
}

/// 一项「是否只支持单选」的**默认值**，由动作决定：目前只有「打开终端」默认关掉多选。
///
/// 这是**产品取舍**，不是执行能力限制：`verbs::open_terminal` 本身支持多选 ——
/// 命令行 `--verb open-terminal A B` 会把 A、B 各开成一个标签页放在同一个窗口里。
/// 但从右键一次选中一堆文件夹时，开出来就是满屏标签页，纯属噪音；所以默认只在
/// 单选时给。想改这里之前先想清楚是"做不到"还是"不想给"。
///
/// 注意它只是**默认值**：`single` 已经是用户可改的配置项，这里算出来的东西只用来
/// 填 `None`（从没设置过的项），绝不覆盖用户选过的 `Some(true/false)` —— 见 `fill_single()`。
pub(crate) fn default_single(action: &str) -> bool {
    action == "open-terminal"
}

/// 给「没设置过」的项填默认值：`None` 按动作取默认，`Some(_)` 原样保留。
///
/// 为什么必须区分 `None` 和 `Some(false)`：老配置里根本没有 `single` 字段，
/// 用 `bool` 读出来一律是 `false`，那就分不清"用户明确要求支持多选"和"从没设置过"，
/// 结果要么把用户的选择冲掉，要么把「打开终端」的默认值弄丢。
fn fill_single(items: &mut [Item]) {
    for item in items.iter_mut() {
        let fallback = item.action.as_deref().is_some_and(default_single);
        item.single = Some(item.single.unwrap_or(fallback));
    }
}

fn defaults() -> Vec<Item> {
    let mk = |id: &str, name: &str, desc: &str, scopes: &[&str], on: bool| Item {
        id: id.into(),
        name: name.into(),
        desc: desc.into(),
        scopes: scopes.iter().map(|s| s.to_string()).collect(),
        enabled: on,
        action: Some(id.into()),
        quoted: false,
        // 默认值一律由动作决定（「打开终端」是 true，其余是 false）：别在闭包里写死，
        // 否则默认值和 `default_single()` 迟早说两套话
        single: Some(default_single(id)),
    };
    vec![
        mk("copy-name", "复制文件名", "复制所选项目的名称", &["file"], true),
        mk("copy-path", "复制路径", "复制完整路径，可直接粘贴到命令行", &["file", "folder"], true),
        mk("duplicate", "建副本", "在同一个位置留一份「名字 - 副本」", &["file"], true),
        mk("open-terminal", "打开终端", "在当前位置打开 Windows Terminal", &["folder", "bg", "desktop"], true),
        mk("collect", "收进目录", "把所选项目移进你命名的文件夹", &["file", "folder"], true),
        mk("send-to-start", "发送到开始菜单", "在开始菜单放一个指向它的快捷方式", &["file", "folder"], true),
        mk("scatter", "解散目录", "把内容上移一层，删掉空目录", &["folder"], false),
        mk("unblock", "解除锁定", "去掉「来自网络」的标记，下载的文件不再被拦", &["file", "folder"], true),
    ]
}

/// 老配置里缺的内置动作补回来。
///
/// 用户只能关掉一项、不能删除，所以"配置里没有这一项"只可能是版本比他老，
/// 补进来不会覆盖谁的选择。位置插在它前面那个内置动作后面，跟默认顺序对得上。
fn fill_missing(items: &mut Vec<Item>) {
    let known = defaults();
    for (index, extra) in known.iter().enumerate() {
        if items.iter().any(|i| i.action == extra.action) {
            continue;
        }
        let at = if index == 0 {
            Some(0)
        } else {
            let prev = known[index - 1].action.as_deref();
            items.iter().position(|i| i.action.as_deref() == prev).map(|p| p + 1)
        };
        match at {
            Some(pos) => items.insert(pos, extra.clone()),
            None => items.push(extra.clone()),
        }
    }
}

pub fn load() -> MenuState {
    load_from(&config_path())
}

/// `load()` 的实体：读哪一份配置文件由参数决定。
///
/// 单独拎出来是为了让单测能各用各的临时文件 —— 几个测试同时读写同一个 menu.json
/// 会互相踩（cargo 默认并行跑测试），而且那个文件就在测试二进制旁边。
fn load_from(path: &Path) -> MenuState {
    if let Ok(text) = std::fs::read_to_string(path) {
        if let Ok(mut state) = serde_json::from_str::<MenuState>(&text) {
            // 自定义菜单项已经不支持了：老配置里没有内置动作的项直接丢掉
            state.items.retain(|i| i.action.is_some());
            if state.items.is_empty() {
                state.items = defaults();
            }
            // 新版本加的内置动作，老配置里没有 —— 补回去
            fill_missing(&mut state.items);
            if state.title.trim().is_empty() {
                state.title = default_title();
            }
            // 品牌名统一用中文了，把旧标题换掉
            if state.title.trim() == "ZoKey 佐键" {
                state.title = default_title();
            }
            // 收进目录改成了「自己取名」，把旧说明换掉
            for item in state.items.iter_mut() {
                if item.action.as_deref() == Some("collect") && item.desc == "把所选项目移进同名文件夹" {
                    item.desc = "把所选项目移进你命名的文件夹".into();
                }
            }
            // 「只支持单选」现在是**用户配置**：只给从没设置过的项（`None`，老配置里没有
            // 这个字段）按动作补默认值，用户明确选过的 `Some(true/false)` 一个字都不动。
            // 以前这里按动作对称重算，等于每次启动都把界面上的选择抹掉。
            // 必须赶在下面写回磁盘之前做完，否则文件里留下的还是缺字段的样子
            fill_single(&mut state.items);
            // 老版本的文件可能缺字段，顺手写回一份完整的
            if let Ok(canonical) = serde_json::to_string_pretty(&state) {
                if canonical != text {
                    let _ = std::fs::write(path, canonical);
                }
            }
            return state;
        }
    }
    let state = MenuState::default();
    let _ = save_to(path, &state);
    state
}

pub fn save(state: &MenuState) -> Result<(), String> {
    save_to(&config_path(), state)
}

/// `save()` 的实体，写哪一份由参数决定（理由同 `load_from`）
fn save_to(path: &Path, state: &MenuState) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

/// 某个作用域下的 ZoKey 父键还在不在
fn has_parent_key(root: &RegKey, parent: &str) -> bool {
    let path = format!("{}\\{}", parent, PARENT);
    root.open_subkey(&path).is_ok()
}

/// 这台电脑的注册表里到底还有没有佐键的右键菜单。
///
/// 总开关不能只看 menu.json 里的 `enabled`：那只是「上次的意图」，跟真实情况随时可能
/// 对不上 —— 用户可能在 regedit 里手删了键（界面还显示"已启用"，右键里其实没有）；
/// 旧版卸载时没关开关就直接删了文件夹（键留在 HKCU，界面显示"已关闭"，右键里却还有）；
/// 同机存在多份佐键时它们共用同一处注册表、配置文件却各存各的，谁后启动谁说了算。
/// 所以状态以注册表为准：四个作用域里任意一个还留着父键，就算「启用着」。
pub fn is_active() -> bool {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    if SCOPES.iter().any(|(_, _, parent)| has_parent_key(&root, parent)) {
        return true;
    }
    // 文件 / 文件夹的菜单现在也可能只靠进程内扩展提供，没有老的父键
    ["*", "Directory"]
        .iter()
        .any(|class| root.open_subkey(&shell_ext_handler_path(class)).is_ok())
}

/// 把配置里的总开关对齐到注册表的实际情况，返回是否发生了校正。
///
/// 只有不一致时才写盘：一致还每次写一遍，等于每次启动都改一次配置文件，
/// 既没必要，也会让「配置有没有被改过」这个判断失去意义。
pub fn reconcile(state: &mut MenuState) -> bool {
    let changed = reconcile_with(state, is_active());
    if changed {
        // 写盘失败不该拦着启动：内存里的状态已经校正过，后面的 sync 照样能修注册表
        let _ = save(state);
    }
    changed
}

/// `reconcile` 的纯逻辑部分：只做比较和赋值，不碰磁盘，方便单测。
///
/// 单测里刻意不读真实注册表 —— CI 是干净的 Windows runner，读到的结果不可控。
fn reconcile_with(state: &mut MenuState, actual: bool) -> bool {
    if state.enabled == actual {
        return false;
    }
    state.enabled = actual;
    true
}

/// 清掉上一轮写下的键：平铺时代留下的 ZoKey.NN-xxx，以及折叠用的 ZoKey 父键
fn strip_existing(root: &RegKey, parent: &str) {
    if let Ok(key) = root.open_subkey_with_flags(parent, KEY_ALL_ACCESS) {
        let names: Vec<String> = key
            .enum_keys()
            .filter_map(|k| k.ok())
            .filter(|n| n == PARENT || n.starts_with("ZoKey."))
            .collect();
        for name in names {
            let _ = key.delete_subkey_all(&name);
        }
    }
}

/// 注册表里现在指向的那份 DLL（`CLSID\{...}\InprocServer32` 的默认值）。
///
/// 同一处注册表全机器共用一份，所以多份佐键会互相覆盖 —— 谁最后 sync，
/// 这里就是谁的路径。拿到之后才能判断"是不是别人"。
pub fn registered_dll() -> Option<PathBuf> {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let path = format!("Software\\Classes\\CLSID\\{}\\InprocServer32", SHELL_EXT_CLSID);
    let key = root.open_subkey(&path).ok()?;
    let value: String = key.get_value("").ok()?;
    Some(PathBuf::from(value))
}

/// 两个路径是不是同一个文件：Windows 路径不分大小写，比较前统一小写。
fn same_file(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

/// 启动前注册的是不是别的副本的 DLL，是就把它的路径带出去做提示。
///
/// 这一步必须在 `sync` 之前取值：sync 会把 InprocServer32 改成自己的路径，
/// 改完就再也看不出刚才归谁了。
pub fn foreign_dll(previous: Option<PathBuf>) -> Option<String> {
    let previous = previous?;
    let own = std::env::current_exe().ok()?.parent()?.join(SHELL_EXT_DLL);
    if same_file(&previous, &own) {
        return None;
    }
    Some(previous.to_string_lossy().to_string())
}

/// 扩展接管哪些作用域：只有「选中项」菜单（文件 / 文件夹）。
///
/// 背景和桌面菜单不是"选中项"，本来就没有多选，也不必走进程内扩展 ——
/// 它们继续用静态动词，行为一个字都没变。
fn uses_shell_ext(scope: &str) -> bool {
    scope == "file" || scope == "folder"
}

/// exe 同目录下那个扩展 DLL；不存在就返回 None（老版本/精简安装）
fn shell_ext_dll() -> Option<PathBuf> {
    let dll = std::env::current_exe().ok()?.parent()?.join(SHELL_EXT_DLL);
    dll.is_file().then_some(dll)
}

/// `HKCU\Software\Classes\{class}\shellex\ContextMenuHandlers\ZoKey`
fn shell_ext_handler_path(class: &str) -> String {
    format!("Software\\Classes\\{}\\shellex\\ContextMenuHandlers\\{}", class, PARENT)
}

/// 把 `*` 和 `Directory` 的右键菜单交给进程内扩展。
///
/// 关键收益：扩展在资源管理器进程里拿到整批 `IDataObject`，不受
/// `MultiSelectModel` 的 15 / 100 项上限，也不再是"一项一次启动"。
fn register_shell_ext(root: &RegKey, dll: &Path) -> Result<(), String> {
    let clsid = format!("Software\\Classes\\CLSID\\{}", SHELL_EXT_CLSID);
    let key = root.create_subkey(&clsid).map_err(|e| e.to_string())?.0;
    let _ = key.set_value("", &"佐键右键菜单");
    let inproc = key.create_subkey("InprocServer32").map_err(|e| e.to_string())?.0;
    inproc.set_value("", &dll.to_string_lossy().to_string()).map_err(|e| e.to_string())?;
    // 菜单是单线程 COM 对象，必须声明 Apartment
    inproc.set_value("ThreadingModel", &"Apartment").map_err(|e| e.to_string())?;

    for class in ["*", "Directory"] {
        let path = shell_ext_handler_path(class);
        let handler = root.create_subkey(&path).map_err(|e| e.to_string())?.0;
        handler.set_value("", &SHELL_EXT_CLSID).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 撤掉扩展的注册。总开关关闭、DLL 被删、或本轮改用静态动词时都要走一遍。
///
/// 注意：已经加载进资源管理器的 DLL 不会因此卸载，界面上要等重启资源管理器才消失。
fn unregister_shell_ext(root: &RegKey) {
    for class in ["*", "Directory"] {
        let path = format!("Software\\Classes\\{}\\shellex\\ContextMenuHandlers", class);
        if let Ok(key) = root.open_subkey_with_flags(&path, KEY_ALL_ACCESS) {
            let _ = key.delete_subkey(PARENT);
        }
    }
    if let Ok(classes) = root.open_subkey_with_flags("Software\\Classes\\CLSID", KEY_ALL_ACCESS) {
        let _ = classes.delete_subkey_all(SHELL_EXT_CLSID);
    }
}

/// 扩展到底有没有东西可画：总开关开着，且至少有一项落在文件/文件夹作用域
fn ext_visible(state: &MenuState) -> bool {
    state.open
        || state.items.iter().any(|i| {
            i.enabled
                && i.scopes.iter().any(|s| uses_shell_ext(s))
                && i.action.is_some()
        })
}

/// 一项在某个作用域下要执行的命令行
fn command_line(item: &Item, exe: &str, scope: &str) -> Option<String> {
    let placeholder = if scope == "bg" || scope == "desktop" { "%V" } else { "%1" };
    item.action.as_ref().map(|verb| {
        // 引号只是「复制路径」的一个开关，别的动作不认这个参数，就别往命令行里塞
        let flag = if item.quoted && verb == "copy-path" { " --quoted" } else { "" };
        format!("\"{}\" --verb {}{} \"{}\"", exe, verb, flag, placeholder)
    })
}

/// 在 path 处写一个标准 verb 键：MUIVerb + 可选 Icon / command
fn write_verb(
    root: &RegKey,
    path: &str,
    item: &Item,
    exe: &str,
    icons: Option<&Path>,
    scope: &str,
) -> Result<(), String> {
    let Some(command) = command_line(item, exe, scope) else {
        return Ok(());
    };
    let key = root.create_subkey(path).map_err(|e| e.to_string())?.0;
    key.set_value("MUIVerb", &item.name.as_str()).map_err(|e| e.to_string())?;
    // 多选时只调用一次、把整批一起交过来（默认是逐项调用）
    let _ = key.set_value("MultiSelectModel", &"Player");
    // 图标一律显示：内置动作用自己的图标，自定义项回落到应用图标
    let icon = icons
        .and_then(|dir| super::icons::for_action(dir, item.action.as_deref()))
        .unwrap_or_else(|| exe.to_string());
    let _ = key.set_value("Icon", &icon.as_str());
    let cmd_key = key.create_subkey("command").map_err(|e| e.to_string())?.0;
    cmd_key.set_value("", &command.as_str()).map_err(|e| e.to_string())?;
    Ok(())
}

/// 把配置物化成注册表：先清掉自己写过的键，再按顺序重建
pub fn sync(state: &MenuState) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().to_string();
    let root = RegKey::predef(HKEY_CURRENT_USER);

    // 总开关关着：把自己写过的键全部清掉，资源管理器里就看不到佐键了
    if !state.enabled {
        for (_, _, parent) in SCOPES.iter() {
            strip_existing(&root, parent);
        }
        unregister_shell_ext(&root);
        super::shell::notify_assoc_changed();
        return Ok(());
    }

    let icons = super::icons::ensure();

    for (_, _, parent) in SCOPES.iter() {
        strip_existing(&root, parent);
    }
    // 上一轮可能注册过扩展：先撤掉，下面按需重写（DLL 被删掉时这一步就是清理）
    unregister_shell_ext(&root);

    let dll = shell_ext_dll();
    let ext_on = dll.is_some() && ext_visible(state);

    for (scope, class, parent) in SCOPES.iter() {
        // 有扩展时，文件和文件夹这两类选中项交给它 —— 静态动词写下去会重复出一个菜单
        if ext_on && uses_shell_ext(scope) {
            continue;
        }
        let items: Vec<(usize, &Item)> = state
            .items
            .iter()
            .enumerate()
            .filter(|(_, it)| {
                it.enabled
                    && !it.scopes.is_empty()
                    && it.scopes.iter().any(|s| s.as_str() == *scope)
            })
            .collect();
        // 一项都不显示、又关掉了「打开佐键」——这个作用域就没有子菜单了。
        // 只要「打开佐键」还开着，就得把父菜单写出来，否则界面显示"开"、注册表里却没有
        if items.is_empty() && !state.open {
            continue;
        }

        write_group(&root, class, parent, &state.title, &items, state.open, &exe, icons.as_deref(), scope)?;
    }

    if let (true, Some(dll)) = (ext_on, dll) {
        register_shell_ext(&root, &dll)?;
    }

    super::shell::notify_assoc_changed();
    Ok(())
}

/// 把某个作用域下的这批项目写成一个带箭头的子菜单。
///
/// 父键只放标题、图标和 `ExtendedSubCommandsKey`（指向自己，HKCR 相对路径），
/// 子项放在父键的 `shell` 下，键名的数字前缀就是菜单顺序。
#[allow(clippy::too_many_arguments)]
fn write_group(
    root: &RegKey,
    class: &str,
    parent: &str,
    title: &str,
    items: &[(usize, &Item)],
    open_item: bool,
    exe: &str,
    icons: Option<&Path>,
    scope: &str,
) -> Result<(), String> {
    let parent_path = format!("{}\\{}", parent, PARENT);
    let key = root.create_subkey(&parent_path).map_err(|e| e.to_string())?.0;
    key.set_value("MUIVerb", &title).map_err(|e| e.to_string())?;
    // SubCommands 是「分号分隔的子项列表」，留空等于空菜单；
    // 用 Windows 自己那套：指向一个含 shell 子键的键，子项从那里面读
    let rel = format!("{}\\shell\\{}", class, PARENT);
    key.set_value("ExtendedSubCommandsKey", &rel.as_str()).map_err(|e| e.to_string())?;
    let _ = key.set_value("Icon", &exe);

    let shell = key.create_subkey("shell").map_err(|e| e.to_string())?.0;
    let stale: Vec<String> = shell.enum_keys().filter_map(|k| k.ok()).collect();
    for name in stale {
        let _ = shell.delete_subkey_all(&name);
    }

    for (index, item) in items.iter() {
        let path = format!("{}\\shell\\{:02}-{}", parent_path, index + 1, item.id);
        write_verb(root, &path, item, exe, icons, scope)?;
    }

    // 子菜单最后固定一项，用来把窗口叫回来（界面上可以关掉）
    if open_item {
        let open_path = format!("{}\\shell\\99-open", parent_path);
        let open = root.create_subkey(&open_path).map_err(|e| e.to_string())?.0;
        let _ = open.set_value("MUIVerb", &OPEN_LABEL);
        let _ = open.set_value("Icon", &exe);
        // 它和上面几项不是一类事（那些动文件，这个开窗口），上面隔一条线。
        // 纯注册表的菜单里只有这一个办法出真分隔线：CommandFlags 是 EXPCMDFLAGS，
        // ECF_SEPARATORBEFORE(0x20) 在项前面画线、ECF_SEPARATORAFTER(0x40) 画在后面。
        // 注意别用「键名写 -」那套网上的偏方，实测只会多出一个叫「&-」的普通菜单项。
        let _ = open.set_value("CommandFlags", &0x20u32);
        let cmd = open.create_subkey("command").map_err(|e| e.to_string())?.0;
        let line = format!("\"{}\"", exe);
        cmd.set_value("", &line.as_str()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 这份配置在 `enabled` 时到底能不能往注册表里写出东西：
/// 要么留着「打开佐键」，要么至少有一项真正出现在某个已知作用域里。
pub fn has_visible(state: &MenuState) -> bool {
    state.open
        || state.items.iter().any(|i| {
            i.enabled
                && !i.scopes.is_empty()
                && SCOPES.iter().any(|(scope, _, _)| i.scopes.iter().any(|s| s.as_str() == *scope))
        })
}

/// 写不出任何东西的「启用」是自相矛盾的：留着它，界面会显示开着、
/// 右键里却空无一物，下次启动还会被注册表校正悄悄翻成关闭 —— 而那一刻用户再去
/// 打开某一单项时，`sync` 会因为 `enabled == false` 走清空分支，看起来像单项开关坏了。
/// 所以在产生的那一刻就归一掉，让界面和注册表同时变成"关闭"。
fn normalize(state: &mut MenuState) {
    if state.enabled && !has_visible(state) {
        state.enabled = false;
    }
}

pub fn set_enabled(state: &mut MenuState, id: &str, enabled: bool) -> Result<(), String> {
    let item = state.items.iter_mut().find(|i| i.id == id).ok_or("找不到这一项")?;
    item.enabled = enabled;
    // 关掉最后一项之后，「启用着」已经名不副实了：先归一，再一起落盘 + 写注册表
    normalize(state);
    sync(state)
}

pub fn set_active(state: &mut MenuState, enabled: bool) -> Result<(), String> {
    // 开一个什么都写不出来的总开关没意义。当场说清楚，比"按了开又自己弹回关"好懂
    if enabled && !has_visible(state) {
        return Err("先在列表里打开至少一项，否则右键菜单里什么都不会出现".into());
    }
    state.enabled = enabled;
    sync(state)
}

/// 子菜单末尾的「打开佐键」显示 / 隐藏
pub fn set_open(state: &mut MenuState, open: bool) -> Result<(), String> {
    state.open = open;
    // 关掉它之后可能就只剩空菜单了，同上：先归一
    normalize(state);
    sync(state)
}

pub fn reorder(state: &mut MenuState, ids: &[String]) -> Result<(), String> {
    let mut items = state.items.clone();
    let mut ordered = Vec::with_capacity(items.len());
    for id in ids {
        if let Some(pos) = items.iter().position(|i| &i.id == id) {
            ordered.push(items.remove(pos));
        }
    }
    ordered.extend(items.drain(..));
    state.items = ordered;
    // 排序本身不会让东西消失，但它是"改一项配置就整份落盘"的入口，归一放在这里不花钱
    normalize(state);
    sync(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(action: &str, enabled: bool) -> Item {
        Item {
            id: action.into(),
            name: action.into(),
            desc: String::new(),
            scopes: vec!["file".into()],
            enabled,
            action: Some(action.into()),
            quoted: false,
            // 老配置里没有这个字段：`None` 才是"从没设置过"的真实样子
            single: None,
        }
    }

    fn actions(items: &[Item]) -> Vec<String> {
        items.iter().filter_map(|i| i.action.clone()).collect()
    }

    /// 一项的「只支持单选」取值，找不到这一项就直接失败
    fn single_of(state: &MenuState, action: &str) -> Option<bool> {
        state.items.iter().find(|i| i.action.as_deref() == Some(action)).unwrap().single
    }

    /// 每个测试各用一份临时配置：cargo 默认并行跑测试，共用一个 menu.json 会互相踩
    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("zokey-menu-{}-{}.json", name, std::process::id()))
    }

    /// 写一份配置进去，再按真实入口读回来（返回读到的状态和文件路径，路径留给调用方清理）
    fn load_json(name: &str, json: &str) -> (MenuState, PathBuf) {
        let path = temp_path(name);
        let _ = std::fs::remove_file(&path);
        std::fs::write(&path, json).unwrap();
        (load_from(&path), path)
    }

    #[test]
    fn defaults_include_send_to_start_after_collect() {
        let items = defaults();
        let seen = actions(&items);
        let pos = |action: &str| seen.iter().position(|a| a == action).unwrap();
        assert_eq!(pos("send-to-start"), pos("collect") + 1);
        assert!(items[pos("send-to-start")].enabled, "默认开着");
        assert_eq!(items[pos("send-to-start")].id, "send-to-start");
    }

    #[test]
    fn old_config_gains_missing_action_in_place() {
        // 老版本的 menu.json：五个动作，顺序照旧，用户把解散目录关掉了
        let mut items = vec![
            item("copy-name", true),
            item("copy-path", true),
            item("open-terminal", true),
            item("collect", true),
            item("scatter", false),
        ];
        fill_missing(&mut items);
        assert_eq!(
            actions(&items),
            vec![
                "copy-name",
                "copy-path",
                "duplicate",
                "open-terminal",
                "collect",
                "send-to-start",
                "scatter",
                "unblock"
            ]
        );
        // 用户关掉的项既不会被删，也不会被重新打开
        assert!(!items[6].enabled);
        // 新补进来的项按默认值开着，且落在它的前一项后面
        assert!(items[2].enabled, "建副本跟在复制路径后面");
        assert!(items[5].enabled);
        assert!(items[7].enabled);
    }

    #[test]
    fn known_actions_are_left_alone() {
        // 配置已经是最新的：一个都不多补，顺序和开关都不动
        let mut items = defaults();
        items.iter_mut().for_each(|i| i.enabled = false);
        let before = actions(&items);
        fill_missing(&mut items);
        assert_eq!(actions(&items), before);
        assert!(items.iter().all(|i| !i.enabled));
    }

    #[test]
    fn missing_actions_are_filled_in_default_order() {
        // 更早的版本只有一两个动作：缺的全部按默认顺序补回来，一个都不能丢
        let mut items = vec![item("copy-name", true)];
        fill_missing(&mut items);
        let seen = actions(&items);
        assert_eq!(seen.len(), 8);
        assert_eq!(
            seen,
            vec![
                "copy-name",
                "copy-path",
                "duplicate",
                "open-terminal",
                "collect",
                "send-to-start",
                "scatter",
                "unblock"
            ]
        );
    }

    /// 「复制路径」的引号开关只影响它自己的命令行，别的动作不带这个参数
    #[test]
    fn quoted_flag_only_goes_to_copy_path() {
        let exe = r"C:\app\zokey.exe";
        let mut path_item = defaults().into_iter().find(|i| i.action.as_deref() == Some("copy-path")).unwrap();
        // 默认不带引号：命令行和老版本逐字一致
        assert_eq!(
            command_line(&path_item, exe, "file").unwrap(),
            r#""C:\app\zokey.exe" --verb copy-path "%1""#
        );
        // 背景 / 桌面拿到的是目录（%V），不是被选中的那一项
        assert_eq!(
            command_line(&path_item, exe, "bg").unwrap(),
            r#""C:\app\zokey.exe" --verb copy-path "%V""#
        );
        path_item.quoted = true;
        assert!(
            command_line(&path_item, exe, "file").unwrap().contains("--verb copy-path --quoted"),
            "{}",
            command_line(&path_item, exe, "file").unwrap()
        );
        // 别的动作即使字段为 true 也不带 --quoted（界面上根本给不了这个开关）
        let mut other = defaults().into_iter().find(|i| i.action.as_deref() == Some("duplicate")).unwrap();
        other.quoted = true;
        assert!(!command_line(&other, exe, "file").unwrap().contains("--quoted"));
    }

    /// 默认值由动作决定：只有「打开终端」默认**关掉多选**（`single = true`），
    /// 其余 7 项默认开着多选。漏标成 true 会让它们在多选时凭空不见，
    /// 反过来把别的动作标成 true 则会让用户以为多选菜单少了一项。
    #[test]
    fn defaults_follow_action_for_single() {
        let items = defaults();
        assert_eq!(items.len(), 8);
        let pick =
            |action: &str| items.iter().find(|i| i.action.as_deref() == Some(action)).unwrap().single;
        assert_eq!(pick("open-terminal"), Some(true), "「打开终端」默认只支持单选");
        for action in
            ["copy-name", "copy-path", "duplicate", "collect", "send-to-start", "scatter", "unblock"]
        {
            assert_eq!(pick(action), Some(false), "{action} 默认支持多选");
        }
        assert_eq!(items.iter().filter(|i| i.single == Some(true)).count(), 1);
        // 默认值函数本身也查一遍，免得上面断言的只是闭包的写法
        assert!(default_single("open-terminal"));
        assert!(!default_single("copy-path"));
    }

    /// 从"老版本写下的文件"到"读回来是完整状态、且写回的 JSON 稳定"这一整条链。
    ///
    /// 用临时文件而不是 `config_path()`：cargo 默认并行跑测试，几个用例同时读写同一个
    /// menu.json 会互相踩（这个文件就在测试二进制旁边，`target/debug/deps/`）。
    #[test]
    fn load_upgrades_old_config_file_and_is_idempotent() {
        let path = temp_path("upgrade");
        let _ = std::fs::remove_file(&path);

        // 老版本的样子：五个动作（collect 还是旧说明，scatter 被用户关掉）、旧品牌名、
        // 「打开佐键」被关掉、没有 send-to-start / quoted / single 这些字段
        let old = r#"{
  "items": [
    { "id": "copy-name", "name": "复制文件名", "desc": "复制所选项目的名称", "scopes": ["file"], "enabled": true, "action": "copy-name" },
    { "id": "copy-path", "name": "复制路径", "desc": "复制完整路径，可直接粘贴到命令行", "scopes": ["file", "folder"], "enabled": true, "action": "copy-path" },
    { "id": "open-terminal", "name": "打开终端", "desc": "在当前位置打开 Windows Terminal", "scopes": ["folder", "bg", "desktop"], "enabled": true, "action": "open-terminal" },
    { "id": "collect", "name": "收进目录", "desc": "把所选项目移进同名文件夹", "scopes": ["file", "folder"], "enabled": true, "action": "collect" },
    { "id": "scatter", "name": "解散目录", "desc": "把内容上移一层，删掉空目录", "scopes": ["folder"], "enabled": false, "action": "scatter" }
  ],
  "title": "ZoKey 佐键",
  "enabled": true,
  "open": false
}"#;
        std::fs::write(&path, old).unwrap();

        let state = load_from(&path);

        // 缺的动作补回来了，顺序照默认
        let seen = actions(&state.items);
        assert_eq!(
            seen,
            vec![
                "copy-name",
                "copy-path",
                "duplicate",
                "open-terminal",
                "collect",
                "send-to-start",
                "scatter",
                "unblock"
            ]
        );
        // 用户的选择保留：解散目录还是关着、整个菜单还是开着、「打开佐键」还是关着
        assert!(!state.items[6].enabled);
        assert!(state.enabled);
        assert!(!state.open);
        // 旧文案和旧品牌名换掉了
        assert_eq!(state.items[4].desc, "把所选项目移进你命名的文件夹");
        assert_eq!(state.title, "佐键");
        // 老配置没有 quoted 字段：读出来按不带引号处理，写回去也要带上这个字段
        assert!(!state.items[1].quoted);
        // 老配置也没有 single 字段（读成 None）：按动作补默认值
        let terminal = state.items[3].clone();
        assert_eq!(terminal.action.as_deref(), Some("open-terminal"));
        assert_eq!(terminal.single, Some(true), "老配置的「打开终端」要补成只支持单选");
        assert!(
            state.items.iter().filter(|i| i.id != "open-terminal").all(|i| i.single == Some(false)),
            "其余动作都补成支持多选"
        );
        // 磁盘上已经写回一份完整配置
        let first = std::fs::read_to_string(&path).unwrap();
        assert!(first.contains("send-to-start"), "{}", first);
        assert!(first.contains("quoted"), "{}", first);
        assert!(first.contains("single"), "{}", first);

        // 再读一次不许再改文件（否则每次启动都重写一遍配置）
        let again = load_from(&path);
        assert_eq!(again.items.len(), 8);
        assert_eq!(single_of(&again, "open-terminal"), Some(true));
        let second = std::fs::read_to_string(&path).unwrap();
        assert_eq!(first, second, "第二次 load 不该再写文件");

        let _ = std::fs::remove_file(&path);
    }

    /// 老配置缺 `single` 字段 → `load()` 后「打开终端」补成 `true`、其余 7 项补成 `false`，
    /// 并且这些默认值已经写回盘上（扩展那边即使没等到迁移也读得到）。
    #[test]
    fn load_fills_single_defaults_for_old_config() {
        let (state, path) = load_json(
            "fill-single",
            r#"{
  "items": [
    { "id": "copy-name", "name": "复制文件名", "scopes": ["file"], "enabled": true, "action": "copy-name" },
    { "id": "open-terminal", "name": "打开终端", "scopes": ["folder"], "enabled": true, "action": "open-terminal" }
  ],
  "title": "佐键",
  "enabled": true,
  "open": true
}"#,
        );

        assert_eq!(
            single_of(&state, "open-terminal"),
            Some(true),
            "缺字段的「打开终端」按动作补成只支持单选"
        );
        for action in
            ["copy-name", "copy-path", "duplicate", "collect", "send-to-start", "scatter", "unblock"]
        {
            assert_eq!(single_of(&state, action), Some(false), "{action} 缺字段时补成支持多选");
        }
        // 一项都不许留 `None`：留着就说明"没设置过"，下次还得重算一遍
        assert!(state.items.iter().all(|i| i.single.is_some()));
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches(r#""single": true"#).count(), 1, "{}", text);
        assert_eq!(text.matches(r#""single": false"#).count(), 7, "{}", text);
        let _ = std::fs::remove_file(&path);
    }

    /// **最要紧的一条**：用户给「打开终端」打开了多选（`single: false`），`load()` 必须原样
    /// 保留。改动之前 `load()` 每次都按动作重算，用户的选择在下次启动就被静默改回 `true`。
    #[test]
    fn load_keeps_multi_select_on_open_terminal() {
        let (state, path) = load_json(
            "keep-false",
            r#"{
  "items": [
    { "id": "open-terminal", "name": "打开终端", "scopes": ["folder"], "enabled": true, "action": "open-terminal", "single": false }
  ],
  "title": "佐键",
  "enabled": true,
  "open": true
}"#,
        );

        assert_eq!(
            single_of(&state, "open-terminal"),
            Some(false),
            "用户显式设的 false 不许被动作推导覆盖"
        );
        // 没被写回成 true：文件里一处 true 都不该有
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains(r#""single": true"#), "{}", text);
        // 再读一次仍然是 false —— 说明不是靠某次一次性迁移撑住的
        assert_eq!(single_of(&load_from(&path), "open-terminal"), Some(false));
        let _ = std::fs::remove_file(&path);
    }

    /// 用户给别的动作打开了「仅单选」（`single: true`，例如「复制文件名」），`load()` 也必须
    /// 原样保留 —— 以前这里会被按动作清零，界面上又没有开关能把它加回来。
    #[test]
    fn load_keeps_single_on_other_action() {
        let (state, path) = load_json(
            "keep-true",
            r#"{
  "items": [
    { "id": "copy-name", "name": "复制文件名", "scopes": ["file"], "enabled": true, "action": "copy-name", "single": true },
    { "id": "open-terminal", "name": "打开终端", "scopes": ["folder"], "enabled": true, "action": "open-terminal" }
  ],
  "title": "佐键",
  "enabled": true,
  "open": true
}"#,
        );

        assert_eq!(single_of(&state, "copy-name"), Some(true), "用户显式设的 true 不许被清零");
        assert_eq!(single_of(&state, "open-terminal"), Some(true), "没设置过的项仍按默认");
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches(r#""single": true"#).count(), 2, "{}", text);
        let _ = std::fs::remove_file(&path);
    }

    /// `load()` 幂等：
    /// 1. 已经完整的配置（含用户改过的 `single`）连读两次，文件一个字节都不变；
    /// 2. 缺字段的老配置只在第一次补字段时写一次，之后就安静了。
    #[test]
    fn load_is_idempotent_and_stops_rewriting() {
        let path = temp_path("idempotent");
        let _ = std::fs::remove_file(&path);
        let mut state = MenuState::default();
        state.items = defaults();
        state.enabled = true;
        // 两处刻意和默认值相反：一个关掉多选、一个打开多选
        for item in state.items.iter_mut() {
            match item.action.as_deref() {
                Some("open-terminal") => item.single = Some(false),
                Some("copy-name") => item.single = Some(true),
                _ => {}
            }
        }
        save_to(&path, &state).unwrap();
        let first = std::fs::read_to_string(&path).unwrap();

        let reloaded = load_from(&path);
        assert_eq!(single_of(&reloaded, "open-terminal"), Some(false), "用户的选择要活过 load()");
        assert_eq!(single_of(&reloaded, "copy-name"), Some(true), "用户的选择要活过 load()");
        assert_eq!(
            first,
            std::fs::read_to_string(&path).unwrap(),
            "内容已经完整，load() 不该重写文件"
        );

        // 缺字段的老配置：第一次 load 补字段并写回，第二次就该安静
        let old_path = temp_path("idempotent-old");
        std::fs::write(
            &old_path,
            r#"{
  "items": [
    { "id": "open-terminal", "name": "打开终端", "scopes": ["folder"], "enabled": true, "action": "open-terminal" }
  ],
  "title": "佐键",
  "enabled": false,
  "open": true
}"#,
        )
        .unwrap();
        let _ = load_from(&old_path);
        let upgraded = std::fs::read_to_string(&old_path).unwrap();
        let _ = load_from(&old_path);
        assert_eq!(
            upgraded,
            std::fs::read_to_string(&old_path).unwrap(),
            "补过一次字段之后不该再写文件"
        );

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&old_path);
    }

    /// 配置说关、注册表里还有键（旧版卸载没关开关就删了文件夹）：按注册表改成"开着"
    #[test]
    fn reconcile_with_turns_on_when_registry_still_has_menu() {
        let mut state = MenuState::default();
        assert!(!state.enabled, "默认是关的");
        assert!(reconcile_with(&mut state, true), "不一致就该报告校正过");
        assert!(state.enabled, "以注册表为准：键还在，就是启用着");
    }

    /// 配置说开、注册表里已经被删干净（用户手动删了键）：按注册表改成"关着"
    #[test]
    fn reconcile_with_turns_off_when_registry_is_clean() {
        let mut state = MenuState::default();
        state.enabled = true;
        assert!(reconcile_with(&mut state, false), "不一致就该报告校正过");
        assert!(!state.enabled, "以注册表为准：键没了，就是关着");
    }

    /// 两者一致：不改状态、返回 false（返回值决定要不要写盘，一致时一次都不该写）
    #[test]
    fn reconcile_with_keeps_state_when_it_matches_registry() {
        let mut on = MenuState::default();
        on.enabled = true;
        assert!(!reconcile_with(&mut on, true), "一致时不该报告校正过");
        assert!(on.enabled);

        let mut off = MenuState::default();
        assert!(!reconcile_with(&mut off, false), "一致时不该报告校正过");
        assert!(!off.enabled);

        // 校正过一次之后再跑一遍，就不该再认为有改动了
        let mut again = MenuState::default();
        assert!(reconcile_with(&mut again, true));
        assert!(!reconcile_with(&mut again, true), "第二次应当稳定在 false");
    }

    /// 造一份「总开关开着」的状态，用来测 has_visible / normalize
    fn enabled_state(items: Vec<Item>, open: bool) -> MenuState {
        let mut state = MenuState::default();
        state.items = items;
        state.enabled = true;
        state.open = open;
        state
    }

    /// 全项关掉的内置项，八项都在、一个都不显示
    fn all_off() -> Vec<Item> {
        let mut items = defaults();
        items.iter_mut().for_each(|i| i.enabled = false);
        items
    }

    #[test]
    fn has_visible_is_true_when_something_would_be_written() {
        // 全项都关，但「打开佐键」还留着：四个作用域照样各写一个父键出来
        assert!(has_visible(&enabled_state(all_off(), true)));

        // 反过来：「打开佐键」关着，只要有一项开着且落在已知作用域里，也有东西可写
        assert!(has_visible(&enabled_state(vec![item("copy-name", true)], false)));
    }

    #[test]
    fn has_visible_is_false_when_nothing_would_be_written() {
        // 全项关 + 「打开佐键」关：sync 里每个作用域都会 continue，注册表一个键都不写
        assert!(!has_visible(&enabled_state(all_off(), false)));

        // 开着但 scopes 是空的：没有任何作用域会收它，等于没开
        let mut orphan = item("copy-name", true);
        orphan.scopes.clear();
        assert!(!has_visible(&enabled_state(vec![orphan], false)));
    }

    #[test]
    fn normalize_turns_degenerate_enabled_off() {
        // 退化态：总开关开着，却什么都写不出来 —— 当场归一成关闭
        let mut state = enabled_state(all_off(), false);
        normalize(&mut state);
        assert!(!state.enabled, "写不出东西的启用要当场归一成关闭");
        // 归一之后仍然是"不可见"的：这时候点总开关该被拒绝，而不是自己再弹回来
        assert!(!has_visible(&state));
    }

    /// 判断"是不是同一份 DLL"只比字符串、不分大小写：Windows 路径本来就不区分
    #[test]
    fn same_file_ignores_case_but_not_directory() {
        let a = Path::new(r"D:\Tools\zokey\zokey_shell_ext.dll");
        assert!(same_file(a, Path::new(r"d:\tools\zokey\ZOKEY_SHELL_EXT.DLL")));
        assert!(!same_file(a, Path::new(r"E:\Tools\zokey\zokey_shell_ext.dll")));
        assert!(!same_file(a, Path::new(r"D:\Tools\zokey2\zokey_shell_ext.dll")));
    }

    /// 进程内扩展只接管「选中项」两类菜单，背景和桌面继续走静态动词
    #[test]
    fn shell_ext_covers_only_item_scopes() {
        assert!(uses_shell_ext("file"));
        assert!(uses_shell_ext("folder"));
        assert!(!uses_shell_ext("bg"));
        assert!(!uses_shell_ext("desktop"));
    }

    /// 扩展有没有东西可画：总开关 + 至少一项落在文件/文件夹作用域
    #[test]
    fn ext_visible_follows_open_flag_and_item_scopes() {
        // 「打开佐键」开着 → 有东西可画
        assert!(ext_visible(&enabled_state(all_off(), true)));

        // 只剩作用域为「背景」的项 → 扩展那侧一项都没有
        let mut bg_only = defaults();
        bg_only.iter_mut().for_each(|i| i.enabled = false);
        let mut bg = item("open-terminal", true);
        bg.scopes = vec!["bg".into()];
        bg_only.push(bg);
        assert!(!ext_visible(&enabled_state(bg_only, false)));

        // 有一项落在文件作用域 → 有东西可画
        let mut one = defaults();
        one.iter_mut().for_each(|i| i.enabled = i.action.as_deref() == Some("copy-name"));
        assert!(ext_visible(&enabled_state(one, false)));
    }

    #[test]
    fn normalize_leaves_usable_state_alone() {
        // 「打开佐键」还留着 → 不是退化态，总开关保持开着
        let mut keep_open = enabled_state(all_off(), true);
        normalize(&mut keep_open);
        assert!(keep_open.enabled);

        // 有一项可见 → 不是退化态
        let mut one_on = enabled_state(vec![item("copy-name", true)], false);
        normalize(&mut one_on);
        assert!(one_on.enabled);

        // 本来就关着 → 不动
        let mut off = enabled_state(all_off(), false);
        off.enabled = false;
        normalize(&mut off);
        assert!(!off.enabled);
    }
}
