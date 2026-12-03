// 无条件用 windows 子系统：写成 `cfg_attr(not(debug_assertions), ...)` 的话 debug 构建
// 还是 console 子系统，资源管理器每调一次 `--verb` 就给它分配一个控制台 —— 用户看到的就是一闪的黑框。
// 排查用的信息本来就不走 stdout：失败的详情写 verb.log、并弹提示框（见 verbs::run_quiet），
// 所以去掉 debug 的控制台不影响定位问题。
#![windows_subsystem = "windows"]

mod dialog;
mod icons;
mod menu;
mod paths;
mod sendto;
mod shell;
mod shortcut;
mod startmenu;
mod update;
mod verbs;

use serde::Serialize;
use tauri::Manager;

use menu::default_single;

#[derive(Serialize)]
struct State {
    menu: menu::MenuState,
    sendto: Vec<sendto::Entry>,
    start: Vec<startmenu::Entry>,
    /// 启动前注册表里指向的是别的副本的 DLL（多份佐键共存时会互相抢占）
    conflict: Option<String>,
}

#[tauri::command]
fn load_state() -> Result<State, String> {
    let mut menu = menu::load();
    // 扩展的归属必须在 sync 之前看：sync 会把 InprocServer32 改成自己的路径
    let previous = menu::registered_dll();
    // 总开关以注册表的实际情况为准：配置里可能写着"开着"但键早被删了，也可能写着"关着"
    // 却还留着旧版卸载时没清掉的键。先校正再 sync，sync 就顺手把注册表一起修好了。
    // 只放在这里、不塞进 menu::load()：load() 是纯配置读取，用户点开关的那几条命令也走它，
    // 塞进去会让用户的操作意图立刻被注册表里的旧状态盖掉。
    menu::reconcile(&mut menu);
    menu::sync(&menu)?;
    Ok(State { menu, sendto: sendto::list(), start: startmenu::list(), conflict: menu::foreign_dll(previous) })
}

#[tauri::command]
fn set_menu_enabled(id: String, enabled: bool) -> Result<menu::MenuState, String> {
    let mut state = menu::load();
    menu::set_enabled(&mut state, &id, enabled)?;
    menu::save(&state)?;
    Ok(state)
}

#[tauri::command]
fn set_menu_active(enabled: bool) -> Result<menu::MenuState, String> {
    let mut state = menu::load();
    menu::set_active(&mut state, enabled)?;
    menu::save(&state)?;
    Ok(state)
}

#[tauri::command]
fn set_menu_open(open: bool) -> Result<menu::MenuState, String> {
    let mut state = menu::load();
    menu::set_open(&mut state, open)?;
    menu::save(&state)?;
    Ok(state)
}

#[tauri::command]
fn update_menu_item(item: menu::Item) -> Result<menu::MenuState, String> {
    let mut state = menu::load();
    match state.items.iter_mut().find(|i| i.id == item.id) {
        Some(slot) => {
            *slot = item;
            // `single`（是否只支持单选）现在是**用户配置**，界面上的开关按项设置：
            // 前端传来的值照存；只有它没带这个字段（None，比如更早的前端）时才按动作取默认。
            // 以前这里无论界面给了什么都按动作重算，等于把用户刚点的开关再按回去。
            let fallback = slot.action.as_deref().is_some_and(default_single);
            slot.single = Some(slot.single.unwrap_or(fallback));
        }
        None => return Err("找不到这一项".into()),
    }
    menu::sync(&state)?;
    menu::save(&state)?;
    Ok(state)
}

#[tauri::command]
fn reorder_menu(ids: Vec<String>) -> Result<menu::MenuState, String> {
    let mut state = menu::load();
    menu::reorder(&mut state, &ids)?;
    menu::save(&state)?;
    Ok(state)
}

#[tauri::command]
fn add_sendto(name: String, target: String) -> Result<Vec<sendto::Entry>, String> {
    sendto::add(&name, &target)?;
    shell::notify_assoc_changed();
    Ok(sendto::list())
}

#[tauri::command]
fn set_sendto_enabled(file: String, enabled: bool) -> Result<Vec<sendto::Entry>, String> {
    sendto::set_enabled(&file, enabled)?;
    shell::notify_assoc_changed();
    Ok(sendto::list())
}

#[tauri::command]
fn remove_sendto(file: String) -> Result<Vec<sendto::Entry>, String> {
    sendto::remove(&file)?;
    shell::notify_assoc_changed();
    Ok(sendto::list())
}

#[tauri::command]
fn set_start_enabled(path: String, enabled: bool) -> Result<Vec<startmenu::Entry>, String> {
    startmenu::set_enabled(&path, enabled)?;
    shell::notify_assoc_changed();
    Ok(startmenu::list())
}

#[tauri::command]
fn remove_start(path: String) -> Result<Vec<startmenu::Entry>, String> {
    startmenu::remove(&path)?;
    shell::notify_assoc_changed();
    Ok(startmenu::list())
}

/// 查一次更新。`null` 表示已经是最新版本；错误要传给界面（用户是主动点的，得知道为什么没结果）。
#[tauri::command]
async fn check_update() -> Result<Option<update::UpdateInfo>, String> {
    match update::check_with_timeout(env!("CARGO_PKG_VERSION").to_string()) {
        Some(result) => result,
        None => Err("检查更新超时，网络可能不通".to_string()),
    }
}

/// 下载 + 校验 + 起替换器。返回新版本号，调用方随后要调 `quit_app`。
///
/// 下载过程中每 256KB 发一次 `update:progress`（`{ phase, copied, total }`）。
#[tauri::command]
async fn install_update(app: tauri::AppHandle) -> Result<String, String> {
    use tauri::Emitter;

    let current = env!("CARGO_PKG_VERSION").to_string();
    let info = update::check(&current)?
        .ok_or_else(|| "已经是最新版本".to_string())?;

    let emitter = app.clone();
    let mut report = move |progress: update::UpdateProgress| {
        let _ = emitter.emit("update:progress", &progress);
    };
    let staged = update::stage_with_progress(&info, &mut report)?;

    // 换位得等本进程退出，所以先把替换器拉起来；它跑的是**新** exe
    let exe = staged
        .iter()
        .find(|p| p.extension().map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false))
        .ok_or_else(|| "下载结果里没有 exe".to_string())?;
    update::launch_replacer(exe)?;

    report(update::UpdateProgress { phase: "launch", copied: info.size, total: info.size });
    Ok(info.version)
}

/// 退出程序。更新要换 exe，必须由界面主动叫停这个进程，替换器才会开始换位。
#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

/// 关掉 WebView2 自带的右键菜单（刷新 / 另存为 / 检查元素）。
/// 前端只是它的补充：真正的菜单由 WebView2 宿主决定，JS 拦不全。
fn disable_context_menu(window: &tauri::WebviewWindow) {
    let _ = window.with_webview(|webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else {
            return;
        };
        let Ok(settings) = core.Settings() else {
            return;
        };
        let _ = settings.SetAreDefaultContextMenusEnabled(false.into());
    });
}

fn main() {
    // 老版本的配置从 %APPDATA% 搬到 exe 旁边（只搬一次）
    paths::migrate();

    // 更新用的两个替身进程分支必须排在**所有初始化之前**：
    // 它们要么在等旧进程退出（此时程序目录还被占着），要么刚从换位后的 exe 起来，
    // 都不该建窗口、更不该去抢单实例锁。
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--apply-update") {
        let pid = args.get(pos + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
        update::run_replacer(pid);
        return;
    }
    if let Some(pos) = args.iter().position(|a| a == "--relaunch") {
        let pid = args.get(pos + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
        update::run_relauncher(pid);
        return;
    }

    // 作为右键命令被调用时不启动窗口
    if let Some(pos) = args.iter().position(|a| a == "--verb") {
        let verb = args.get(pos + 1).cloned().unwrap_or_default();
        // 两个来源，最后合成一份文件列表：
        //   1. 注册表动词时代：路径直接跟在命令行后面（一项一次启动，所以只有一个）；
        //   2. 进程内扩展时代：`--batch <清单>` 把整批路径写进临时文件，一次交过来。
        // `--quoted` 是「复制路径」的开关，不是文件，得先摘出来 —— 路径都是绝对的，
        // 不会以 `--` 开头，所以这个判断不会误伤真实参数
        let mut quoted = false;
        let mut batch: Option<String> = None;
        let mut files: Vec<String> = Vec::new();
        let mut i = pos + 2;
        while i < args.len() {
            match args[i].as_str() {
                "--quoted" => quoted = true,
                "--batch" => {
                    i += 1;
                    batch = args.get(i).cloned();
                }
                other => files.push(other.to_string()),
            }
            i += 1;
        }
        if let Some(list) = batch {
            match verbs::read_batch(&list) {
                Ok(raw) => files.extend(raw),
                Err(err) => {
                    verbs::report(&format!("读不了选择清单：{}", err));
                    return;
                }
            }
        }
        verbs::run_quiet(&verb, &files, quoted);
        return;
    }

    tauri::Builder::default()
        // 从右键菜单点「打开佐键」时如果窗口已经开着，就把它叫到前面，不再开第二个
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .setup(|app| {
            // 上一轮更新可能留下没换位的 .new.* 文件（下载完就崩了之类），启动时清掉。
            // 不删 .old.*：那是用户回滚用的保险。
            update::cleanup_leftovers();

            // 窗口是 visible:false 起的（透明窗口在首帧之前会闪一下白底），
            // 由前端首帧后调 window_show 亮出来；这里兜底，免得脚本挂了窗口永不出现
            let handle = app.handle().clone();
            if let Some(window) = app.get_webview_window("main") {
                disable_context_menu(&window);
            }
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1200));
                if let Some(window) = handle.get_webview_window("main") {
                    if !window.is_visible().unwrap_or(false) {
                        let _ = window.show();
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_state,
            set_menu_enabled,
            set_menu_active,
            set_menu_open,
            update_menu_item,
            reorder_menu,
            add_sendto,
            set_sendto_enabled,
            remove_sendto,
            set_start_enabled,
            remove_start,
            check_update,
            install_update,
            quit_app
        ])
        .run(tauri::generate_context!())
        .expect("佐键启动失败");
}
