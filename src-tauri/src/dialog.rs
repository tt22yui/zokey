//! 右键动作用到的两个原生小窗：一个要名字的输入框，一个报错提示。
//! 这些动作跑在不启动主窗口的进程里，所以不复用 Tauri 的 WebView。

use std::sync::Mutex;
use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DialogBoxIndirectParamW, EndDialog, GetCursorPos, GetDlgItem, GetDlgItemTextW,
    GetWindowRect, MessageBoxW, SendMessageW, SetDlgItemTextW, SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER,
};

/* 控件 id 与消息常量，直接给数值，省得跟 windows-sys 的模块路径较劲 */
const ID_EDIT: i32 = 1002;
const WM_INITDIALOG: u32 = 0x0110;
const WM_COMMAND: u32 = 0x0111;
const WM_CLOSE: u32 = 0x0010;
const IDOK: i32 = 1;
const IDCANCEL: i32 = 2;
const EM_SETSEL: u32 = 0x00B1;

/* 窗口与控件样式 */
const WS_POPUP: u32 = 0x8000_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_BORDER: u32 = 0x0080_0000;
const DS_MODALFRAME: u32 = 0x0000_0080;
const DS_SETFONT: u32 = 0x0000_0040;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const ES_AUTOHSCROLL: u32 = 0x0000_0080;
const BS_DEFPUSHBUTTON: u32 = 0x0000_0001;
const MB_OK: u32 = 0x0000_0000;
const MB_ICONERROR: u32 = 0x0000_0010;
const MB_SETFOREGROUND: u32 = 0x0001_0000;

/* 预定义控件类（DLGTEMPLATE 里的原子） */
const CLASS_BUTTON: u16 = 0x0080;
const CLASS_EDIT: u16 = 0x0081;
const CLASS_STATIC: u16 = 0x0082;

static INITIAL: Mutex<Option<String>> = Mutex::new(None);
static RESULT: Mutex<Option<String>> = Mutex::new(None);

/// 在内存里拼一个 DLGTEMPLATE：标签 + 输入框 + 确定/取消
struct Tmpl(Vec<u8>);

impl Tmpl {
    fn w(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn dw(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn pad(&mut self) {
        while self.0.len() % 4 != 0 {
            self.0.push(0);
        }
    }
    fn sz(&mut self, s: &str) {
        for unit in s.encode_utf16() {
            self.w(unit);
        }
        self.w(0);
    }
    fn item(&mut self, style: u32, x: i16, y: i16, cx: i16, cy: i16, id: i32, class: u16, text: &str) {
        self.pad();
        self.dw(style);
        self.dw(0);
        self.w(x as u16);
        self.w(y as u16);
        self.w(cx as u16);
        self.w(cy as u16);
        self.w(id as u16);
        self.w(0xFFFF);
        self.w(class);
        self.sz(text);
        self.w(0);
    }
}

fn template(title: &str, label: &str) -> Tmpl {
    let mut t = Tmpl(Vec::new());
    // 不用 DS_CENTER：它只在主显示器居中，多屏时会跑到另一块屏去
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME | DS_SETFONT;
    t.dw(style);
    t.dw(0);
    t.w(4); // 4 个控件
    t.w(0);
    t.w(0);
    t.w(250); // 宽（对话框单位）
    t.w(74); // 高
    t.w(0); // 无菜单
    t.w(0); // 默认窗口类
    t.sz(title);
    t.w(9); // DS_SETFONT：9pt
    t.sz("Microsoft YaHei UI");

    t.item(WS_CHILD | WS_VISIBLE, 8, 10, 234, 16, 1001, CLASS_STATIC, label);
    t.item(
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL,
        8,
        30,
        234,
        14,
        ID_EDIT,
        CLASS_EDIT,
        "",
    );
    t.item(WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON, 140, 52, 50, 14, IDOK, CLASS_BUTTON, "确定");
    t.item(WS_CHILD | WS_VISIBLE | WS_TABSTOP, 194, 52, 48, 14, IDCANCEL, CLASS_BUTTON, "取消");
    t
}

/// 鼠标所在那块屏的工作区（已扣掉任务栏）；拿不到就返回 None
unsafe fn cursor_work_area() -> Option<RECT> {
    let mut pt = POINT { x: 0, y: 0 };
    if GetCursorPos(&mut pt) == 0 {
        return None;
    }
    let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(monitor, &mut info) == 0 {
        return None;
    }
    Some(info.rcWork)
}

/// 把窗口摆到鼠标所在那块屏的正中间。
/// MessageBox / 对话框都以 owner 或主显示器为参照，多屏时容易跑到另一块屏上。
fn center_on_cursor(hwnd: HWND) {
    unsafe {
        let Some(work) = cursor_work_area() else {
            return;
        };
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return;
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        let x = work.left + ((work.right - work.left) - w) / 2;
        let y = work.top + ((work.bottom - work.top) - h) / 2;
        SetWindowPos(hwnd, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wparam: WPARAM, _lparam: LPARAM) -> isize {
    match msg {
        WM_INITDIALOG => {
            center_on_cursor(hwnd);
            if let Some(text) = INITIAL.lock().unwrap().as_ref() {
                let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
                SetDlgItemTextW(hwnd, ID_EDIT, wide.as_ptr());
            }
            let edit = GetDlgItem(hwnd, ID_EDIT);
            SendMessageW(edit, EM_SETSEL, 0, -1);
            SetFocus(edit);
            1
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            if id == IDOK {
                let mut buf = [0u16; 260];
                let len = GetDlgItemTextW(hwnd, ID_EDIT, buf.as_mut_ptr(), buf.len() as i32);
                let text = String::from_utf16_lossy(&buf[..len.max(0) as usize]);
                *RESULT.lock().unwrap() = Some(text);
                EndDialog(hwnd, 1);
            } else if id == IDCANCEL {
                EndDialog(hwnd, 0);
            }
            1
        }
        WM_CLOSE => {
            EndDialog(hwnd, 0);
            1
        }
        _ => 0,
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 弹一个「请输入名字」的框；取消返回 Ok(None)，打不开返回 Err
pub fn ask(title: &str, label: &str, initial: &str) -> Result<Option<String>, String> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        *INITIAL.lock().unwrap() = Some(initial.to_string());
        *RESULT.lock().unwrap() = None;

        let t = template(title, label);
        let hinst = GetModuleHandleW(std::ptr::null());
        let ret = DialogBoxIndirectParamW(
            hinst,
            t.0.as_ptr().cast(),
            std::ptr::null_mut(),
            Some(proc_),
            0,
        );
        if ret < 0 {
            return Err(format!("对话框打不开（Win32 错误 {}）", GetLastError()));
        }
        if ret == 0 {
            return Ok(None);
        }
        Ok(RESULT.lock().unwrap().take())
    }
}

/// 在鼠标所在屏的正中放一个 0 大小的隐藏窗口，专门给 MessageBox 当 owner。
/// MessageBox 会以 owner 的中心定位；owner 为空时它只看主显示器。
unsafe fn anchor_at_cursor() -> HWND {
    let Some(work) = cursor_work_area() else {
        return std::ptr::null_mut();
    };
    let x = work.left + (work.right - work.left) / 2;
    let y = work.top + (work.bottom - work.top) / 2;
    let class = wide("STATIC");
    CreateWindowExW(
        WS_EX_TOOLWINDOW,
        class.as_ptr(),
        std::ptr::null(),
        WS_POPUP,
        x,
        y,
        0,
        0,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        GetModuleHandleW(std::ptr::null()),
        std::ptr::null(),
    )
}

/// 出错时的提示框
pub fn alert(title: &str, text: &str) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let t = wide(text);
        let c = wide(title);
        let owner = anchor_at_cursor();
        MessageBoxW(owner, t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
        if !owner.is_null() {
            DestroyWindow(owner);
        }
    }
}
