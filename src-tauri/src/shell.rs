/// 让资源管理器重新读取右键菜单与开始菜单
#[cfg(windows)]
pub fn notify_assoc_changed() {
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST as u32, std::ptr::null(), std::ptr::null());
    }
}

#[cfg(not(windows))]
pub fn notify_assoc_changed() {}

/// 告诉资源管理器"多了这么一个文件"。
///
/// 用 SHCNE_ASSOCCHANGED 不对：那次是"关联变了，把缓存全刷一遍"，
/// 对开始菜单这种正在打开的文件夹视图不一定生效。新建快捷方式后
/// 要的是这一条具体的"新增了 x"，开始菜单里的列表才会立刻出现它。
#[cfg(windows)]
pub fn notify_created(path: &std::path::Path) {
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_CREATE, SHCNF_PATHW};
    let wide: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        SHChangeNotify(SHCNE_CREATE as i32, SHCNF_PATHW as u32, wide.as_ptr().cast(), std::ptr::null());
    }
}

#[cfg(not(windows))]
pub fn notify_created(_path: &std::path::Path) {}
