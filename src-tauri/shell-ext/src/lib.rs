//! 佐键的进程内右键菜单扩展。
//!
//! 为什么要有它：纯注册表动词靠命令行把选中项交给程序 —— 一项一次启动，
//! 而且超过 15 / 100 项时资源管理器干脆不显示那个菜单项（`MultiSelectModel`
//! 的上限表）。改成进程内 shell 扩展后，`IShellExtInit::Initialize` 一次拿到
//! 整批 `IDataObject`，项数没有上限，也只有一个进程。
//!
//! 这个 DLL 刻意只做三件事：读菜单配置、画出子菜单、把选中的路径写成清单再
//! 拉起 `zokey.exe --verb <动作> --batch <清单>`。所有真正干活（移动、复制、
//! 清标记）仍留在 exe 里 —— 进程内崩溃会拖垮资源管理器，所以这一层不放业务
//! 逻辑（PowerToys 的 PowerRename 也是同样的分工：DLL 极薄，重活丢给独立 exe）。

#![cfg(windows)]

use std::ffi::{c_void, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use windows::core::{
    implement, Interface, IUnknown, Ref, GUID, HRESULT, PCWSTR, PSTR, Result as WinResult,
};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, E_INVALIDARG, E_NOTIMPL, HMODULE, S_FALSE, S_OK,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
};
use windows::Win32::System::Com::{
    IClassFactory, IClassFactory_Impl, IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL,
};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Ole::ReleaseStgMedium;
use windows::Win32::System::Registry::HKEY;
use windows::Win32::UI::Shell::{
    DragQueryFileW, IContextMenu, IContextMenu_Impl, IShellExtInit, IShellExtInit_Impl,
    CMINVOKECOMMANDINFO, HDROP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, DrawIconEx, GetMenuItemCount,
    GetMenuStringW, HICON, InsertMenuW, LoadImageW, SetMenuItemInfoW, DI_NORMAL, HMENU, IMAGE_ICON,
    LR_LOADFROMFILE, MENUITEMINFOW, MF_BYPOSITION, MF_POPUP, MF_STRING, MIIM_BITMAP,
};
use windows_core::BOOL;

/// 扩展的 CLSID。**必须与 `src/menu.rs` 里的 `SHELL_EXT_CLSID` 保持一致**
const CLSID: GUID = GUID::from_u128(0x6e1f4b62_9d3a_4f71_8c0b_2a5d7e3b9c41);

/// 菜单配置文件，和 exe / DLL 放在同一目录
const MENU_FILE: &str = "menu.json";
/// 真正干活的程序，也在同一目录
const EXE_NAME: &str = "zokey.exe";
/// 「打开佐键」那一项的内部动词，不会和内置动作重名
const OPEN_VERB: &str = "\u{1}open";
const OPEN_LABEL: &str = "打开佐键";
const DEFAULT_TITLE: &str = "佐键";
/// `CREATE_NO_WINDOW`：拉起的程序即使带控制台也不闪黑框
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// CF_HDROP：拖放/选中项数据里的「文件列表」剪贴板格式
const CF_HDROP_FORMAT: u16 = 15;
/// CMF_DEFAULTONLY：资源管理器只问「默认项是什么」，这时不该插东西
const CMF_DEFAULTONLY: u32 = 0x0000_0001;

// ── 配置（只读 menu.json 里用得上的字段，其余字段 serde 会忽略） ──────────

#[derive(serde::Deserialize)]
struct Config {
    #[serde(default)]
    items: Vec<ConfigItem>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    enabled: bool,
    #[serde(default = "yes")]
    open: bool,
}

fn yes() -> bool {
    true
}

#[derive(serde::Deserialize)]
struct ConfigItem {
    #[serde(default)]
    name: String,
    #[serde(default)]
    scopes: Vec<String>,
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    action: Option<String>,
    #[serde(default)]
    quoted: bool,
    /// 是否「只支持单选」：选中多项时这一项不出现（对应 `menu.rs` 的 `Item::single`）。
    ///
    /// `None` = 配置里没有这个字段。这种情况在老配置上很常见 —— app 还没跑过一次迁移，
    /// 或者用户从旧版本直接升上来 —— 所以**这里也得自己算默认值**，不能等 exe 写回来：
    /// 扩展是 explorer 在右键时现读的，读到的可能就是那份还没补字段的文件。
    #[serde(default)]
    single: Option<bool>,
}

/// 一项「是否只支持单选」的默认值：和 `menu.rs` 的 `default_single()` 必须一致，
/// 目前只有「打开终端」默认关掉多选（理由见 `entries()` 里那段注释）
fn default_single(action: &str) -> bool {
    action == "open-terminal"
}

/// 菜单里真正要画出来的一项。下标就是 `InvokeCommand` 收到的偏移量，
/// 所以顺序必须在 `QueryContextMenu` 建菜单时定下来，之后只读不改。
struct Entry {
    label: String,
    /// 传给 `zokey.exe --verb` 的值
    verb: String,
    quoted: bool,
}

impl Entry {
    /// 图标文件名（不含扩展名），和 `icons\<动作>.ico` 对应；
    /// 「打开佐键」用的是品牌图标 zokey.ico
    fn icon_name(&self) -> &str {
        if self.verb == OPEN_VERB {
            "zokey"
        } else {
            &self.verb
        }
    }
}

/// 从配置里挑出这次该显示的项。
///
/// `has_file` / `has_dir` 来自本次选中的内容：混选时文件和目录的作用域都能命中，
/// 单项选中时只出现对应作用域的那几项 —— 和注册表时代的行为保持一致。
/// `count` 是本次选中的项数，只用来藏掉"只支持单选"的项。
fn entries(cfg: &Config, has_file: bool, has_dir: bool, count: usize) -> (String, Vec<Entry>) {
    let mut out = Vec::new();
    if cfg.enabled {
        for item in &cfg.items {
            let Some(action) = item.action.as_deref() else {
                continue;
            };
            if !item.enabled || item.name.trim().is_empty() {
                continue;
            }
            let hit = item.scopes.iter().any(|s| match s.as_str() {
                "file" => has_file,
                "folder" => has_dir,
                _ => false,
            });
            if !hit {
                continue;
            }
            // 「只支持单选」的项（默认是「打开终端」）在产品上就只给单选入口：它其实能多选
            // （命令行 `--verb open-terminal A B` 会开成一窗多标签），但从右键一次选中
            // 一堆文件夹，开出来就是满屏标签页，纯噪音 —— 所以选中多项时干脆不画它。
            //
            // 这个开关按项配置（`menu.json` 的 `single`），缺省时才按动作取默认值：
            // 只有「打开终端」默认关掉多选，其余动作默认支持多选、按整批处理
            let single = item.single.unwrap_or_else(|| default_single(action));
            if single && count > 1 {
                continue;
            }
            out.push(Entry { label: item.name.clone(), verb: action.to_string(), quoted: item.quoted });
        }
    }
    if cfg.open {
        out.push(Entry { label: OPEN_LABEL.to_string(), verb: OPEN_VERB.to_string(), quoted: false });
    }
    let title = if cfg.title.trim().is_empty() { DEFAULT_TITLE.to_string() } else { cfg.title.clone() };
    (title, out)
}

fn load_config(dir: &Path) -> Option<Config> {
    let file = dir.join(MENU_FILE);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(err) => {
            log(&format!("读不到 {}：{}", MENU_FILE, err));
            return None;
        }
    };
    match serde_json::from_str::<Config>(&text) {
        Ok(cfg) => Some(cfg),
        Err(err) => {
            log(&format!("解析 {} 失败：{}", MENU_FILE, err));
            None
        }
    }
}

/// 排查用日志：DLL 跑在 explorer 里，没有控制台也不该弹窗，
/// 出问题时唯一能留下的线索就是 %TEMP%\zokey-shell.log 里这一行。
/// 超过 64 KB 就整份重来 —— 右键点得再多也不该让它无限长。
///
/// **只记数量和文件名，绝不记绝对路径**：这个日志会跟着 exe / 被贴进 issue 一起走，
/// 而安装目录（`C:\Users\<用户名>\…`）本身就是能定位到人的信息。
/// 主程序的 `verb.log` 同样有脱敏处理，两边口径要一致。
fn log(text: &str) {
    use std::io::Write;
    let path = std::env::temp_dir().join("zokey-shell.log");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 64 * 1024 {
            let _ = std::fs::remove_file(&path);
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{}", text);
    }
}

// ── 选中项 ────────────────────────────────────────────────────────────

/// 从 Explorer 给的数据对象里取全部选中路径（CF_HDROP）。
///
/// 这就是"不设上限"的来源：一次 `Initialize` 拿到的是整批，不存在逐项启动。
unsafe fn paths_from(pdo: &IDataObject) -> Vec<PathBuf> {
    let fe = FORMATETC {
        cfFormat: CF_HDROP_FORMAT,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let Ok(mut medium) = pdo.GetData(&fe) else {
        return Vec::new();
    };
    let hdrop = HDROP(medium.u.hGlobal.0);
    let count = DragQueryFileW(hdrop, u32::MAX, None);
    let mut out = Vec::with_capacity(count as usize);
    for index in 0..count {
        let len = DragQueryFileW(hdrop, index, None);
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let written = DragQueryFileW(hdrop, index, Some(&mut buf));
        if written == 0 {
            continue;
        }
        out.push(PathBuf::from(OsString::from_wide(&buf[..written as usize])));
    }
    ReleaseStgMedium(&mut medium);
    out
}

// ── COM 对象 ──────────────────────────────────────────────────────────

#[derive(Default)]
struct State {
    title: String,
    entries: Vec<Entry>,
    paths: Vec<PathBuf>,
    /// DLL 所在目录：图标和 menu.json 都从这里找
    dir: PathBuf,
}

#[implement(IShellExtInit, IContextMenu)]
struct ZoKeyMenu {
    state: Mutex<State>,
}

impl ZoKeyMenu {
    fn new() -> Self {
        Self { state: Mutex::new(State::default()) }
    }

    /// 锁中毒也要能用：这是跑在 explorer 里的 DLL，`unwrap()` 一旦 panic 就是
    /// 整个资源管理器跟着 abort（release 用的是 panic = "abort"）
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl IShellExtInit_Impl for ZoKeyMenu_Impl {
    fn Initialize(
        &self,
        _pidlfolder: *const windows::Win32::UI::Shell::Common::ITEMIDLIST,
        pdtobj: Ref<'_, IDataObject>,
        _hkeyprogid: HKEY,
    ) -> WinResult<()> {
        let Some(pdo) = pdtobj.as_ref() else {
            return Ok(());
        };
        let paths = unsafe { paths_from(pdo) };
        if paths.is_empty() {
            log("取不到选中项：CF_HDROP 为空或 GetData 失败");
            return Ok(());
        }
        let has_file = paths.iter().any(|p| !p.is_dir());
        let has_dir = paths.iter().any(|p| p.is_dir());
        let dir = dll_dir().unwrap_or_else(|| PathBuf::from("."));
        let Some(cfg) = load_config(&dir) else {
            // load_config 里已经记过原因；配置读不到就不画菜单，别弹一堆点不动的条目
            return Ok(());
        };
        let (title, entries) = entries(&cfg, has_file, has_dir, paths.len());
        if entries.is_empty() {
            log(&format!(
                "空菜单：选中 {} 项（文件={} 目录={}）配置 enabled={} open={}",
                paths.len(),
                has_file,
                has_dir,
                cfg.enabled,
                cfg.open
            ));
        } else {
            log(&format!("菜单 {} 项，选中 {} 项", entries.len(), paths.len()));
        }

        let mut state = self.state();
        state.title = title;
        state.entries = entries;
        state.paths = paths;
        state.dir = dir;
        Ok(())
    }
}

impl IContextMenu_Impl for ZoKeyMenu_Impl {
    fn QueryContextMenu(
        &self,
        hmenu: HMENU,
        indexmenu: u32,
        idcmdfirst: u32,
        idcmdlast: u32,
        uflags: u32,
    ) -> HRESULT {
        if uflags & CMF_DEFAULTONLY != 0 {
            return S_OK;
        }
        let state = self.state();
        if state.entries.is_empty() {
            return S_OK;
        }
        // 混选（文件 + 文件夹）时资源管理器会按两个类各要一次菜单，
        // 两个实例都会想插一个「佐键」：已经有人插过了就别插第二个
        if unsafe { already_has(hmenu, &state.title) } {
            return S_OK;
        }

        let Ok(sub) = (unsafe { CreatePopupMenu() }) else {
            return HRESULT::from_win32(0);
        };

        let mut added = 0u32;
        for (i, entry) in state.entries.iter().enumerate() {
            let id = idcmdfirst + i as u32;
            // id 必须落在 [idCmdFirst, idCmdLast] 区间里，越界就别插了
            if id > idcmdlast {
                break;
            }
            let label = w(&entry.label);
            let ok = unsafe { AppendMenuW(sub, MF_STRING, id as usize, PCWSTR(label.as_ptr())) };
            if ok.is_err() {
                let _ = unsafe { DestroyMenu(sub) };
                return HRESULT::from_win32(0);
            }
            // 图标：静态动词时代是注册表 Icon 值画出来的，走扩展以后得自己挂到位图上
            if let Some(bmp) = menu_bitmap(&state.dir, entry.icon_name()) {
                unsafe { set_item_bitmap(sub, id, false, bmp) };
            }
            added += 1;
        }

        let title = w(&state.title);
        let ok = unsafe {
            InsertMenuW(hmenu, indexmenu, MF_BYPOSITION | MF_POPUP, sub.0 as usize, PCWSTR(title.as_ptr()))
        };
        if ok.is_err() {
            return HRESULT::from_win32(0);
        }
        // 父菜单标题也带图标，和里面的项保持一致
        if let Some(bmp) = menu_bitmap(&state.dir, "zokey") {
            unsafe { set_item_bitmap(hmenu, indexmenu, true, bmp) };
        }

        // 返回值就是「插了几项」（MAKE_HRESULT(SEVERITY_SUCCESS, 0, n) == n），
        // 资源管理器要靠它分配 id 区间，漏报会导致相邻菜单项的 id 撞车
        HRESULT(added as i32)
    }

    fn InvokeCommand(&self, pici: *const CMINVOKECOMMANDINFO) -> WinResult<()> {
        let Some(info) = (unsafe { pici.as_ref() }) else {
            return Ok(());
        };
        // 低 16 位是偏移量；高位非零说明传的是字符串动词（"open" 之类），不认
        let raw = info.lpVerb.0 as usize;
        if raw > 0xFFFF {
            return Ok(());
        }
        let state = self.state();
        if let Some(entry) = state.entries.get(raw & 0xFFFF) {
            launch(entry, &state.paths);
        }
        Ok(())
    }

    fn GetCommandString(
        &self,
        _idcmd: usize,
        _uflags: u32,
        _preserved: *const u32,
        _pszname: PSTR,
        _cchmax: u32,
    ) -> WinResult<()> {
        // 状态栏提示之类都用不到，保持沉默比瞎填一行强
        Err(E_NOTIMPL.into())
    }
}

// ── 拉起 exe ──────────────────────────────────────────────────────────

fn launch(entry: &Entry, paths: &[PathBuf]) {
    let Some(dir) = dll_dir() else {
        return;
    };
    let exe = dir.join(EXE_NAME);

    if entry.verb == OPEN_VERB {
        spawn(&exe, &dir, &[]);
        return;
    }
    let Some(list) = write_list(paths) else {
        return;
    };
    let mut args = vec!["--verb".to_string(), entry.verb.clone(), "--batch".to_string(), list];
    if entry.quoted && entry.verb == "copy-path" {
        args.push("--quoted".to_string());
    }
    spawn(&exe, &dir, &args);
}

/// 把选中路径写成清单文件，交给 exe 读。
///
/// 用临时文件而不是管道：写文件不会因为子进程读得慢而阻塞资源管理器的菜单线程
/// （PowerRename 那条管道是同步写，项数多时会卡在 shell 线程上）。
/// 清单读完后由 exe 自己删掉。
fn write_list(paths: &[PathBuf]) -> Option<String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let file = std::env::temp_dir().join(format!("zokey-batch-{}-{}.txt", std::process::id(), stamp));
    let mut text = String::new();
    for path in paths {
        text.push_str(&path.to_string_lossy());
        text.push_str("\r\n");
    }
    std::fs::write(&file, text).ok()?;
    Some(file.to_string_lossy().to_string())
}

fn spawn(exe: &Path, dir: &Path, args: &[String]) {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(args).current_dir(dir).creation_flags(CREATE_NO_WINDOW);
    let _ = cmd.spawn();
}

/// DLL 自己所在的目录（exe、menu.json、图标都在这里）
///
/// 用「本 DLL 里 `DllGetClassObject` 的地址」反查模块句柄。
/// 之前是靠 `DllMain` 存下 `hInstance`，但那隐含了"入口函数一定会被调用"的假设：
/// 万一它没跑，句柄是 0，`GetModuleFileNameW(NULL)` 返回的就是**宿主进程**
/// （explorer.exe）的路径 —— 于是去 `C:\Windows` 找 menu.json，读不到就把菜单
/// 画成空的，外表看就是"右键菜单没了"，而且一声不响。
fn dll_dir() -> Option<PathBuf> {
    use windows::Win32::System::LibraryLoader::{
        GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
        GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    };

    // 先转成函数指针再取整数：直接 `DllGetClassObject as usize` 会触发
    // function_casts_as_integer 警告（函数项直接转整数有歧义）
    let anchor: unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT =
        DllGetClassObject;

    let mut hmodule = HMODULE::default();
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(anchor as usize as *const u16),
            &mut hmodule,
        )
        .ok()?;
    }

    let mut buf = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(Some(hmodule), &mut buf) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    Path::new(&OsString::from_wide(&buf[..len])).parent().map(|p| p.to_path_buf())
}

fn w(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

// ── 图标 ──────────────────────────────────────────────────────────────

/// 菜单项图标统一 16×16
const ICON_PX: i32 = 16;

/// 位图缓存。菜单何时销毁由资源管理器决定，我们拿不到那个时机，
/// 所以每个动作只在首次用到时转一次位图、进程内常驻 —— 9 个 16×16 位图可以忽略，
/// 也不会随右键次数累积。存 isize 是因为 HBITMAP 不是 Send/Sync。
static ICON_CACHE: Mutex<Vec<(String, isize)>> = Mutex::new(Vec::new());

fn menu_bitmap(dir: &Path, action: &str) -> Option<HBITMAP> {
    let mut cache = ICON_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((_, raw)) = cache.iter().find(|(name, _)| name == action) {
        return Some(HBITMAP(*raw as *mut c_void));
    }
    let path = dir.join("icons").join(format!("{}.ico", action));
    if !path.is_file() {
        return None;
    }
    let bmp = unsafe { icon_bitmap(&path) }?;
    cache.push((action.to_string(), bmp.0 as isize));
    Some(bmp)
}

/// .ico → 32 位带 alpha 的位图。
///
/// 菜单项只能挂 HBITMAP（`MIIM_BITMAP`），不能直接给 HICON，所以要走一遍
/// DIB + `DrawIconEx`，透明区域才不会变成黑块。
unsafe fn icon_bitmap(path: &Path) -> Option<HBITMAP> {
    let wide = w(&path.to_string_lossy());
    let hicon = LoadImageW(None, PCWSTR(wide.as_ptr()), IMAGE_ICON, ICON_PX, ICON_PX, LR_LOADFROMFILE)
        .ok()
        .map(|handle| HICON(handle.0))?;

    let screen = GetDC(None);
    let dc = CreateCompatibleDC(Some(screen));
    if dc.is_invalid() {
        let _ = DestroyIcon(hicon);
        ReleaseDC(None, screen);
        return None;
    }

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ICON_PX,
            // 负高度 = 自上而下，不加这个图标会上下颠倒
            biHeight: -ICON_PX,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits: *mut c_void = std::ptr::null_mut();
    let bmp = match CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
        Ok(bmp) => bmp,
        Err(_) => {
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            let _ = DestroyIcon(hicon);
            return None;
        }
    };

    let old = SelectObject(dc, HGDIOBJ(bmp.0));
    let drew = DrawIconEx(dc, 0, 0, hicon, ICON_PX, ICON_PX, 0, None, DI_NORMAL);
    SelectObject(dc, old);
    let _ = DeleteDC(dc);
    ReleaseDC(None, screen);
    let _ = DestroyIcon(hicon);

    if drew.is_err() {
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        return None;
    }
    Some(bmp)
}

/// 把位图挂到指定的菜单项上（`by_position` 为真时 item 是位置而不是命令 id）
unsafe fn set_item_bitmap(hmenu: HMENU, item: u32, by_position: bool, bmp: HBITMAP) {
    let mii = MENUITEMINFOW {
        cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_BITMAP,
        hbmpItem: bmp,
        ..Default::default()
    };
    let _ = SetMenuItemInfoW(hmenu, item, by_position, &mii);
}

/// 当前菜单上是不是已经有一个同名项（用文字比，因为拿不到别人的 id）
unsafe fn already_has(hmenu: HMENU, title: &str) -> bool {
    let count = GetMenuItemCount(Some(hmenu));
    let mut buf = [0u16; 128];
    for index in 0..count.max(0) as u32 {
        let len = GetMenuStringW(hmenu, index, Some(&mut buf), MF_BYPOSITION);
        if len <= 0 {
            continue;
        }
        let text = OsString::from_wide(&buf[..len as usize]);
        if text.to_string_lossy() == title {
            return true;
        }
    }
    false
}

// ── 导出 ──────────────────────────────────────────────────────────────

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<'_, IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> WinResult<()> {
        if !punkouter.is_null() {
            // 不支持聚合：我们只给资源管理器用
            return Err(windows::Win32::Foundation::CLASS_E_NOAGGREGATION.into());
        }
        let unknown: IUnknown = ZoKeyMenu::new().into();
        unsafe { unknown.query(riid, ppvobject) }.ok()
    }

    fn LockServer(&self, _flock: BOOL) -> WinResult<()> {
        Ok(())
    }
}

#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if rclsid.is_null() || riid.is_null() || ppv.is_null() {
        return E_INVALIDARG;
    }
    if *rclsid != CLSID {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = Factory.into();
    factory.query(riid, ppv)
}

/// 永远不卸载：扩展对象和菜单都还挂在 explorer 里，卸早了就是访问已释放内存。
/// 代价是更新 DLL 之后要重启资源管理器才生效 —— 对绿色版来说这是可接受的交换。
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(json: &str) -> Config {
        serde_json::from_str(json).unwrap()
    }

    const SAMPLE: &str = r#"{
      "items": [
        { "id": "copy-name", "name": "复制文件名", "scopes": ["file"], "enabled": true, "action": "copy-name" },
        { "id": "copy-path", "name": "复制路径", "scopes": ["file", "folder"], "enabled": true, "action": "copy-path", "quoted": true },
        { "id": "scatter", "name": "解散目录", "scopes": ["folder"], "enabled": false, "action": "scatter" },
        { "id": "open-terminal", "name": "打开终端", "scopes": ["bg", "desktop"], "enabled": true, "action": "open-terminal" }
      ],
      "title": "佐键",
      "enabled": true,
      "open": true
    }"#;

    #[test]
    fn file_selection_only_lists_file_scoped_items() {
        let (title, list) = entries(&cfg(SAMPLE), true, false, 1);
        assert_eq!(title, "佐键");
        let verbs: Vec<&str> = list.iter().map(|e| e.verb.as_str()).collect();
        // 背景/桌面的「打开终端」不该出现在文件选中项里；关掉的「解散目录」也不该有
        assert_eq!(verbs, vec!["copy-name", "copy-path", OPEN_VERB]);
        assert!(list[1].quoted, "quoted 要跟着项一起带过来");
    }

    #[test]
    fn mixed_selection_merges_scopes() {
        let (_, list) = entries(&cfg(SAMPLE), true, true, 1);
        let verbs: Vec<&str> = list.iter().map(|e| e.verb.as_str()).collect();
        assert_eq!(verbs, vec!["copy-name", "copy-path", OPEN_VERB]);
    }

    #[test]
    fn folder_selection_keeps_folder_scoped_items() {
        let (_, list) = entries(&cfg(SAMPLE), false, true, 1);
        let verbs: Vec<&str> = list.iter().map(|e| e.verb.as_str()).collect();
        assert_eq!(verbs, vec!["copy-path", OPEN_VERB], "解散目录是关着的，不该出现");
    }

    #[test]
    fn disabled_menu_renders_nothing() {
        let mut config = cfg(SAMPLE);
        config.enabled = false;
        config.open = false;
        let (_, list) = entries(&config, true, true, 1);
        assert!(list.is_empty(), "总开关关着时一个项都不能画");
    }

    #[test]
    fn open_item_can_be_turned_off() {
        let mut config = cfg(SAMPLE);
        config.open = false;
        let (_, list) = entries(&config, true, true, 1);
        assert!(list.iter().all(|e| e.verb != OPEN_VERB));
    }

    #[test]
    fn empty_title_falls_back_to_brand() {
        let mut config = cfg(SAMPLE);
        config.title = "   ".into();
        let (title, _) = entries(&config, true, true, 1);
        assert_eq!(title, DEFAULT_TITLE);
    }

    /// 单选才有「打开终端」：这是产品取舍，不是执行能力限制 —— `--verb open-terminal A B`
    /// 其实会开成一窗多标签，只是从右键一次选中一堆文件夹时满屏标签页纯属噪音，
    /// 所以多选时干脆不画这个入口
    #[test]
    fn single_only_item_hides_on_multi_select() {
        let config = cfg(r#"{
          "items": [
            { "id": "copy-path", "name": "复制路径", "scopes": ["file", "folder"], "enabled": true, "action": "copy-path" },
            { "id": "open-terminal", "name": "打开终端", "scopes": ["folder"], "enabled": true, "action": "open-terminal", "single": true }
          ],
          "title": "佐键",
          "enabled": true,
          "open": false
        }"#);

        // 单选：照常出现，排在配置里它该在的位置
        let (_, one) = entries(&config, false, true, 1);
        let verbs: Vec<&str> = one.iter().map(|e| e.verb.as_str()).collect();
        assert_eq!(verbs, vec!["copy-path", "open-terminal"], "单选时「打开终端」要在");

        // 多选：只剩不限制单选的项
        for count in [2usize, 3, 100] {
            let (_, list) = entries(&config, false, true, count);
            let verbs: Vec<&str> = list.iter().map(|e| e.verb.as_str()).collect();
            assert_eq!(verbs, vec!["copy-path"], "选中 {count} 项时「打开终端」不该出现");
        }
    }

    /// 用户给某一项关掉「支持多选」（`single: false`，连「打开终端」也可以）：
    /// 选中多项时它照常出现，执行端按整批处理
    #[test]
    fn multi_select_item_shows_on_multi_select() {
        let config = cfg(r#"{
          "items": [
            { "id": "copy-path", "name": "复制路径", "scopes": ["file"], "enabled": true, "action": "copy-path", "single": false },
            { "id": "open-terminal", "name": "打开终端", "scopes": ["folder"], "enabled": true, "action": "open-terminal", "single": false }
          ],
          "title": "佐键",
          "enabled": true,
          "open": false
        }"#);

        for count in [1usize, 2, 100] {
            let (_, list) = entries(&config, true, true, count);
            let verbs: Vec<&str> = list.iter().map(|e| e.verb.as_str()).collect();
            assert_eq!(
                verbs,
                vec!["copy-path", "open-terminal"],
                "显式设为支持多选的项，选中 {count} 项时也要出现"
            );
        }
    }

    /// 配置里没有 `single` 字段（app 还没跑过一次迁移）：也要按动作算出默认值 ——
    /// 「打开终端」多选时不出现，其余动作多选时照常出现。不能因为缺字段就当成 `false`
    #[test]
    fn missing_single_falls_back_to_action_default() {
        let config = cfg(r#"{
          "items": [
            { "id": "copy-name", "name": "复制文件名", "scopes": ["file"], "enabled": true, "action": "copy-name" },
            { "id": "open-terminal", "name": "打开终端", "scopes": ["folder"], "enabled": true, "action": "open-terminal" }
          ],
          "title": "佐键",
          "enabled": true,
          "open": false
        }"#);
        // 前提断言：这两个项确实都没有这个字段
        assert!(config.items.iter().all(|i| i.single.is_none()));

        let (_, one) = entries(&config, true, true, 1);
        let verbs: Vec<&str> = one.iter().map(|e| e.verb.as_str()).collect();
        assert_eq!(verbs, vec!["copy-name", "open-terminal"], "单选时两项都在");

        let (_, list) = entries(&config, true, true, 2);
        let verbs: Vec<&str> = list.iter().map(|e| e.verb.as_str()).collect();
        assert_eq!(verbs, vec!["copy-name"], "缺字段 + open-terminal 的多选要按默认藏起来");

        // 默认值函数本身也查一遍
        assert!(default_single("open-terminal"));
        assert!(!default_single("copy-name"));
    }

    /// 冒烟：按 CLSID 要类工厂，必须成功并给出一个非空指针
    #[test]
    fn dll_get_class_object_returns_factory() {
        unsafe {
            let mut out: *mut c_void = std::ptr::null_mut();
            let hr = DllGetClassObject(&CLSID, &IUnknown::IID, &mut out);
            assert!(hr.is_ok(), "DllGetClassObject 失败：{hr:?}");
            assert!(!out.is_null());
            // 拿到的确实是 IClassFactory：再要一次 IID_IClassFactory 不该失败
            let unknown = IUnknown::from_raw(out);
            assert!(unknown.cast::<IClassFactory>().is_ok());
        }
    }

    #[test]
    fn unknown_clsid_is_rejected() {
        let other = GUID::from_u128(1);
        let mut out: *mut c_void = std::ptr::null_mut();
        let hr = unsafe { DllGetClassObject(&other, &IUnknown::IID, &mut out) };
        assert_eq!(hr, CLASS_E_CLASSNOTAVAILABLE);
    }
}
