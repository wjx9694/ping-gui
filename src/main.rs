// ping-gui —— 输入 IP 或域名（可选自定义 ping 参数），点击「Ping」查看结果。
// 纯 Win32 API，无第三方依赖；后台线程执行 ping，结果逐行实时显示，界面不卡顿。
// 特性：自定义 ping 参数、独立停止按钮、历史记录下拉选择（持久化保存最近 20 条）。

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![allow(clippy::upper_case_acronyms)]
#![allow(static_mut_refs)]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

// ───────────────────────── 类型与结构体 ─────────────────────────

type HWND = *mut core::ffi::c_void;
type HANDLE = *mut core::ffi::c_void;
type HINSTANCE = *mut core::ffi::c_void;
type HMENU = *mut core::ffi::c_void;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type LPVOID = *mut core::ffi::c_void;

#[repr(C)]
struct WNDCLASSEXW {
    cb_size: u32,
    style: u32,
    lpfn_wndproc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: HINSTANCE,
    h_icon: HANDLE,
    h_cursor: HANDLE,
    hbr_background: HANDLE,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: HANDLE,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    w_param: WPARAM,
    l_param: LPARAM,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct STARTUPINFOW {
    cb: u32,
    lp_reserved: *mut u16,
    lp_desktop: *mut u16,
    lp_title: *mut u16,
    dw_x: u32,
    dw_y: u32,
    dw_x_size: u32,
    dw_y_size: u32,
    dw_x_count_chars: u32,
    dw_y_count_chars: u32,
    dw_fill_attribute: u32,
    dw_flags: u32,
    w_show_window: u16,
    cb_reserved2: u16,
    lp_reserved2: *mut u8,
    h_std_input: HANDLE,
    h_std_output: HANDLE,
    h_std_error: HANDLE,
}

#[repr(C)]
struct PROCESS_INFORMATION {
    h_process: HANDLE,
    h_thread: HANDLE,
    dw_process_id: u32,
    dw_thread_id: u32,
}

#[repr(C)]
struct SECURITY_ATTRIBUTES {
    n_length: u32,
    lp_security_descriptor: LPVOID,
    b_inherit_handle: i32,
}

#[repr(C)]
struct SIZE {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct TRACKMOUSEEVENT {
    cb_size: u32,
    dw_flags: u32,
    hwnd_track: HWND,
    dw_hover_time: u32,
}

#[repr(C)]
struct DRAWITEMSTRUCT {
    item_type: u32,
    ctl_id: u32,
    item_id: u32,
    item_action: u32,
    item_state: u32,
    hwnd_item: HWND,
    hdc: HANDLE,
    rc_item: RECT,
    item_data: usize,
}

// ───────────────────────── Win32 导入 ─────────────────────────

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(wc: *const WNDCLASSEXW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: HMENU,
        instance: HINSTANCE,
        param: LPVOID,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
    fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const MSG) -> i32;
    fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    fn PostQuitMessage(code: i32);
    fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: HWND) -> i32;
    fn SendMessageW(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
    fn PostMessageW(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> i32;
    fn GetWindowTextW(hwnd: HWND, buf: *mut u16, max: i32) -> i32;
    fn GetWindowTextLengthW(hwnd: HWND) -> i32;
    fn SetWindowTextW(hwnd: HWND, text: *const u16) -> i32;
    fn SetFocus(hwnd: HWND) -> HWND;
    fn EnableWindow(hwnd: HWND, enable: i32) -> i32;
    fn IsWindowEnabled(hwnd: HWND) -> i32;
    fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> i32;
    fn GetParent(hwnd: HWND) -> HWND;
    fn MoveWindow(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
    fn LoadCursorW(instance: HINSTANCE, name: *const u16) -> HANDLE;
    fn LoadIconW(instance: HINSTANCE, name: *const u16) -> HANDLE;
    fn MessageBoxW(hwnd: HWND, text: *const u16, caption: *const u16, typ: u32) -> i32;
    fn IsDialogMessageW(hwnd: HWND, msg: *mut MSG) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn AdjustWindowRectEx(rect: *mut RECT, style: u32, menu: i32, ex_style: u32) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn GetDC(hwnd: HWND) -> HANDLE;
    fn ReleaseDC(hwnd: HWND, dc: HANDLE) -> i32;
    fn DrawTextW(hdc: HANDLE, text: *const u16, count: i32, rect: *mut RECT, flags: u32) -> i32;
    fn GetStockObject(index: i32) -> HANDLE;
    fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: i32) -> i32;
    fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> i32;
    fn GetCursorPos(pt: *mut POINT) -> i32;
    fn TrackMouseEvent(ev: *mut TRACKMOUSEEVENT) -> i32;
    fn SetWindowLongPtrW(hwnd: HWND, index: i32, new_long: isize) -> isize;
    fn CallWindowProcW(proc: isize, hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
    fn DestroyWindow(hwnd: HWND) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn GetDeviceCaps(dc: HANDLE, index: i32) -> i32;
    fn SelectObject(dc: HANDLE, obj: HANDLE) -> HANDLE;
    fn SetBkMode(dc: HANDLE, mode: i32) -> i32;
    fn SetBkColor(dc: HANDLE, color: u32) -> u32;
    fn GetTextExtentPoint32W(dc: HANDLE, s: *const u16, len: i32, sz: *mut SIZE) -> i32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike_out: u32,
        char_set: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> HANDLE;
    fn DeleteObject(obj: HANDLE) -> i32;
    fn CreateSolidBrush(color: u32) -> HANDLE;
    fn CreatePen(style: i32, width: i32, color: u32) -> HANDLE;
    fn RoundRect(
        hdc: HANDLE,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        width: i32,
        height: i32,
    ) -> i32;
    fn SetTextColor(hdc: HANDLE, color: u32) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    fn CreateProcessW(
        app_name: *const u16,
        cmd_line: *mut u16,
        proc_attr: LPVOID,
        thread_attr: LPVOID,
        inherit_handles: i32,
        creation_flags: u32,
        env: LPVOID,
        current_dir: *const u16,
        startup_info: *mut STARTUPINFOW,
        proc_info: *mut PROCESS_INFORMATION,
    ) -> i32;
    fn CreatePipe(read: *mut HANDLE, write: *mut HANDLE, attr: LPVOID, size: u32) -> i32;
    fn SetHandleInformation(h: HANDLE, mask: u32, flags: u32) -> i32;
    fn ReadFile(h: HANDLE, buf: *mut u8, n: u32, read: *mut u32, overlapped: LPVOID) -> i32;
    fn CloseHandle(h: HANDLE) -> i32;
    fn WaitForSingleObject(h: HANDLE, ms: u32) -> u32;
    fn GetExitCodeProcess(h: HANDLE, code: *mut u32) -> i32;
    fn TerminateProcess(h: HANDLE, code: u32) -> i32;
    fn GetLastError() -> u32;
    fn GetSystemDirectoryW(buf: *mut u16, n: u32) -> u32;
    fn MultiByteToWideChar(
        cp: u32,
        flags: u32,
        src: *const u8,
        src_len: i32,
        dst: *mut u16,
        dst_len: i32,
    ) -> i32;
}

// ───────────────────────── 常量 ─────────────────────────

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_POPUP: u32 = 0x8000_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const WS_EX_STATICEDGE: u32 = 0x0002_0000;
const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
const ES_AUTOHSCROLL: u32 = 0x0080;
const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const ES_READONLY: u32 = 0x0800;
const BS_DEFPUSHBUTTON: u32 = 0x0001;
const BS_OWNERDRAW: u32 = 0x000B;
const SS_CENTERIMAGE: u32 = 0x0200;
const CBS_DROPDOWNLIST: u32 = 0x0003;
const CBS_HASSTRINGS: u32 = 0x0200;
const SW_SHOW: i32 = 5;
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_KEYDOWN: u32 = 0x0100;
const WM_SIZE: u32 = 0x0005;
const WM_SETFONT: u32 = 0x0030;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const WM_DRAWITEM: u32 = 0x002B;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_CAPTURECHANGED: u32 = 0x021D;
const WM_MOUSELEAVE: u32 = 0x02A3;
const GWLP_WNDPROC: i32 = -4;
const TME_LEAVE: u32 = 0x0000_0002;
const ODT_BUTTON: u32 = 4;
const ODS_SELECTED: u32 = 0x0001;
const ODS_DISABLED: u32 = 0x0004;
const NULL_BRUSH: i32 = 5;
const DT_CENTER: u32 = 0x0000_0001;
const DT_VCENTER: u32 = 0x0000_0004;
const DT_SINGLELINE: u32 = 0x0000_0020;
const TRANSPARENT: i32 = 1;
const OPAQUE: i32 = 2;
const WM_COMMAND: u32 = 0x0111;
const WM_APP: u32 = 0x8000;
const BN_CLICKED: u32 = 0;
const CBN_SELCHANGE: u32 = 1;
const IDC_ARROW: *const u16 = 32512 as *const u16;
// 应用图标资源 ID（由 icon_res.o 提供，MAKEINTRESOURCEW(1)）
const APP_ICON_RES: usize = 1;
const STARTF_USESTDHANDLES: u32 = 0x0000_0100;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const INFINITE: u32 = 0xFFFF_FFFF;
const MB_OK: u32 = 0;
const MB_ICONWARNING: u32 = 0x30;
const CP_OEMCP: u32 = 1;
const HANDLE_FLAG_INHERIT: u32 = 1;

// 控件消息
const EM_SETSEL: u32 = 0x00B1;
const EM_SCROLLCARET: u32 = 0x00B7;
const CB_ADDSTRING: u32 = 0x0143;
const CB_RESETCONTENT: u32 = 0x014B;
const CB_GETCURSEL: u32 = 0x0147;
const CB_GETLBTEXT: u32 = 0x0148;
const CB_SETCURSEL: u32 = 0x014E;

// 控件 ID
const WND_RESULT: usize = 101;
const WND_TARGET: usize = 103;
const WND_PARAMS: usize = 104;
const WND_HISTORY: usize = 105;
// 按钮：1=IDOK（回车触发 Ping），2=IDCANCEL（Esc 触发停止）
const IDC_START: i32 = 1;
const IDC_STOP: i32 = 2;
const IDC_CLEAR: i32 = 106;
const IDC_SCREEN_CLEAR: i32 = 107;
const IDC_CONTINUE: i32 = 108;
const IDC_CHECK: i32 = 109;
const IDC_SETTING: i32 = 110;
const VK_ESCAPE: usize = 0x1B;
const VK_RETURN: usize = 0x0D;

// 历史记录最多保存条数（要求至少 10 条，这里取 20）
const MAX_HISTORY: usize = 20;
const DEFAULT_PARAMS: &str = "-n 4";
const DEFAULT_TARGET: &str = "223.5.5.5";

// ───────────────────────── 全局状态 ─────────────────────────

struct Handles {
    main: HWND,
    result: HWND,
    target: HWND,
    params: HWND,
    history: HWND,
    start_btn: HWND,
    continue_btn: HWND,
    setting_btn: HWND,
    stop_btn: HWND,
    check_btn: HWND,
    clear_btn: HWND,
    screen_clear_btn: HWND,
    lbl_target: HWND,
    lbl_params: HWND,
    lbl_history: HWND,
    font_ui: HANDLE,
    font_label: HANDLE,
    font_mono: HANDLE,
}

static mut HANDLES: Option<Handles> = None;

fn handles() -> &'static Handles {
    unsafe { HANDLES.as_ref().expect("界面尚未初始化") }
}

/// 一次 ping 任务的共享状态
struct Job {
    id: u64,
    running: Arc<AtomicBool>,
    /// 子进程句柄以整数保存，便于跨线程共享（HANDLE 指针本身不是 Send）
    child: Arc<Mutex<Option<(usize, usize)>>>,
}

impl Job {
    fn new(id: u64) -> Self {
        Job {
            id,
            running: Arc::new(AtomicBool::new(true)),
            child: Arc::new(Mutex::new(None)),
        }
    }
    fn set_child(&self, h_process: HANDLE, h_thread: HANDLE) {
        if let Ok(mut g) = self.child.lock() {
            *g = Some((h_process as usize, h_thread as usize));
        }
    }
    fn take_child(&self) -> Option<(HANDLE, HANDLE)> {
        self.child
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .map(|(p, t)| (p as HANDLE, t as HANDLE))
    }
    fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some((h_process, h_thread)) = self.take_child() {
            unsafe {
                TerminateProcess(h_process, 1);
                CloseHandle(h_process);
                CloseHandle(h_thread);
            }
        }
    }
}

static JOB: Mutex<Option<Arc<Job>>> = Mutex::new(None);
static NEXT_JOB_ID: AtomicU64 = AtomicU64::new(1);
/// 当前界面上的任务 id；0 表示空闲
static CURRENT_JOB_ID: AtomicU64 = AtomicU64::new(0);
/// 当前任务已收到的回复条数（进度条用，跨批保留）
static RECEIVED: AtomicU64 = AtomicU64::new(0);

enum Posted {
    Line(u64, String),
    Freeze(u64),
    Done(u64),
}

static QUEUE: Mutex<Vec<Posted>> = Mutex::new(Vec::new());
static QUEUE_PENDING: AtomicBool = AtomicBool::new(false);
static HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// 一键网络自检的三个目标（空串表示第一项自动探测网关，其余为空则跳过该步）
static CHECK_TARGETS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// 本轮结果框内已完成的 ping 次数（用于「超过 5 次自动清屏」）
static RUN_COUNT: AtomicU64 = AtomicU64::new(0);

// ───────────────────────── 字符串工具 ─────────────────────────

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

unsafe fn window_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
    if n <= 0 {
        return String::new();
    }
    buf.truncate(n as usize);
    from_wide(&buf)
}

// ───────────────────────── 统一配置（ping-gui.ini） ─────────────────────────
// [check] 三段自检目标，[history] ping 历史（1 为最近使用）

/// 配置文件：与 ping-gui.exe 同目录下的 ping-gui.ini
fn config_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("ping-gui.ini");
        }
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("ping-gui.ini")
}

fn legacy_file_path(name: &str) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join(name);
        }
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(name)
}

fn default_check_targets() -> Vec<String> {
    vec![String::new(), "223.5.5.5".to_string(), "baidu.com".to_string()]
}

fn format_ini(check: &[String], history: &[String]) -> String {
    let mut text = String::from("[check]\n");
    for i in 0..3 {
        text.push_str(&format!(
            "{}={}\n",
            i + 1,
            check.get(i).map(|s| s.as_str()).unwrap_or("")
        ));
    }
    text.push_str("\n[history]\n");
    for (i, item) in history.iter().enumerate() {
        text.push_str(&format!("{}={}\n", i + 1, item));
    }
    text
}

fn parse_ini(content: &str) -> (Vec<String>, Vec<String>) {
    let mut section = "";
    let mut check: Vec<(usize, String)> = Vec::new();
    let mut hist: Vec<(usize, String)> = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() || t.starts_with(';') || t.starts_with('#') {
            continue;
        }
        if t.starts_with('[') && t.ends_with(']') {
            section = &t[1..t.len() - 1];
            continue;
        }
        let (key, val) = match t.split_once('=') {
            Some((k, v)) => (k.trim(), v.trim()),
            None => ("", t),
        };
        let ord = key.parse::<usize>().unwrap_or(idx + 1);
        match section.to_ascii_lowercase().as_str() {
            "check" => check.push((ord, val.to_string())),
            "history" => hist.push((ord, val.to_string())),
            _ => {}
        }
    }
    check.sort_by_key(|(n, _)| *n);
    hist.sort_by_key(|(n, _)| *n);
    let mut c: Vec<String> = check.into_iter().map(|(_, v)| v).collect();
    while c.len() < 3 {
        c.push(String::new());
    }
    c.truncate(3);
    let mut h: Vec<String> = Vec::new();
    for (_, v) in hist {
        if v.is_empty() || h.iter().any(|x| *x == v) {
            continue;
        }
        h.push(v);
        if h.len() >= MAX_HISTORY {
            break;
        }
    }
    (c, h)
}

/// 启动时读取配置；若 ini 不存在则一次性迁移旧版 check.txt / history.txt
fn load_config() -> (Vec<String>, Vec<String>) {
    let path = config_path();
    if let Ok(content) = std::fs::read_to_string(&path) {
        return parse_ini(&content);
    }
    let legacy_lines = |name: &str| -> Vec<String> {
        std::fs::read_to_string(legacy_file_path(name))
            .map(|c| {
                c.lines()
                    .map(|l| l.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };
    let old_check = legacy_lines("check.txt");
    let old_hist = legacy_lines("history.txt");
    let mut check = default_check_targets();
    for (i, item) in old_check.iter().take(3).enumerate() {
        check[i] = item.clone();
    }
    let mut hist: Vec<String> = Vec::new();
    for item in old_hist {
        if !hist.iter().any(|x| x == &item) {
            hist.push(item);
        }
        if hist.len() >= MAX_HISTORY {
            break;
        }
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("ini.tmp");
    if std::fs::write(&tmp, format_ini(&check, &hist).as_bytes()).is_ok()
        && std::fs::rename(&tmp, &path).is_ok()
    {
        let _ = std::fs::remove_file(legacy_file_path("check.txt"));
        let _ = std::fs::remove_file(legacy_file_path("history.txt"));
    }
    (check, hist)
}

/// 把当前自检目标与历史原子写入 ini
fn save_config() {
    let check = CHECK_TARGETS
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| default_check_targets());
    let history = HISTORY.lock().map(|g| g.clone()).unwrap_or_default();
    let path = config_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("ini.tmp");
    if std::fs::write(&tmp, format_ini(&check, &history).as_bytes()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

/// 记录一次目标：去重、置顶、截断到 MAX_HISTORY，并刷新下拉
fn record_history(target: &str) {
    let snapshot;
    {
        let mut list = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|x| x != target);
        list.insert(0, target.to_string());
        list.truncate(MAX_HISTORY);
        snapshot = list.clone();
    }
    save_config();
    unsafe { refresh_history_combo(&snapshot) };
}

fn clear_history() {
    {
        let mut list = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
        list.clear();
    }
    save_config();
    unsafe {
        refresh_history_combo(&[]);
        SetWindowTextW(handles().target, wide("").as_ptr());
    }
}

fn system_tool_path(exe: &str) -> Vec<u16> {
    let mut buf = vec![0u16; 520];
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), 520) };
    let dir = if n > 0 {
        buf.truncate(n as usize);
        String::from_utf16_lossy(&buf)
    } else {
        r"C:\Windows\System32".to_string()
    };
    wide(&format!(r"{}\{}", dir, exe))
}

/// 同步运行系统小工具并捕获全部输出（OEM/GBK 解码）
fn run_capture(app: &[u16], cmd: &str) -> Option<String> {
    let mut cmd_w = wide(cmd);
    let mut read_pipe: HANDLE = null_mut();
    let mut write_pipe: HANDLE = null_mut();
    let mut sa = SECURITY_ATTRIBUTES {
        n_length: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lp_security_descriptor: null_mut(),
        b_inherit_handle: 1,
    };
    unsafe {
        if CreatePipe(&mut read_pipe, &mut write_pipe, &mut sa as *mut _ as LPVOID, 0) == 0 {
            return None;
        }
        SetHandleInformation(read_pipe, HANDLE_FLAG_INHERIT, 0);
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        si.h_std_input = null_mut();
        si.h_std_output = write_pipe;
        si.h_std_error = write_pipe;
        si.dw_flags = STARTF_USESTDHANDLES;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        if CreateProcessW(
            app.as_ptr(),
            cmd_w.as_mut_ptr(),
            null_mut(),
            null_mut(),
            1,
            CREATE_NO_WINDOW,
            null_mut(),
            null(),
            &mut si,
            &mut pi,
        ) == 0
        {
            CloseHandle(read_pipe);
            CloseHandle(write_pipe);
            return None;
        }
        CloseHandle(write_pipe);
        let mut out = Vec::new();
        let mut buf = [0u8; 1024];
        loop {
            let mut n: u32 = 0;
            if ReadFile(read_pipe, buf.as_mut_ptr(), buf.len() as u32, &mut n, null_mut()) == 0
                || n == 0
            {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > 262_144 {
                break;
            }
        }
        WaitForSingleObject(pi.h_process, INFINITE);
        CloseHandle(pi.h_process);
        CloseHandle(pi.h_thread);
        CloseHandle(read_pipe);
        Some(oem_to_string(&out))
    }
}

fn is_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 4 {
        return false;
    }
    let nums: Option<Vec<u8>> = parts
        .iter()
        .map(|p| {
            if !p.is_empty() && p.len() <= 3 && p.chars().all(|c| c.is_ascii_digit()) {
                p.parse::<u8>().ok()
            } else {
                None
            }
        })
        .collect();
    match nums {
        Some(v) => !(v[0] == 0 && v[1] == 0 && v[2] == 0 && v[3] == 0),
        None => false,
    }
}

/// 通过 route print -4 0.0.0.0 获取本机默认网关（与系统语言无关）
fn detect_gateway() -> Option<String> {
    let app = system_tool_path("route.exe");
    let out = run_capture(&app, "route.exe print -4 0.0.0.0")?;
    for line in out.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if t.len() >= 3 && t[0] == "0.0.0.0" && t[1] == "0.0.0.0" && is_ipv4(t[2]) {
            return Some(t[2].to_string());
        }
    }
    None
}

unsafe fn refresh_history_combo(list: &[String]) {
    let combo = handles().history;
    SendMessageW(combo, CB_RESETCONTENT, 0, 0);
    for item in list {
        let w = wide(item);
        SendMessageW(combo, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
    }
    SendMessageW(combo, CB_SETCURSEL, usize::MAX, 0);
}

// ───────────────────────── 结果框操作 ─────────────────────────

/// 结果区文本模型：CUR 是当前这次 ping 的实时输出（显示在最上方），
/// OLD 是之前若干次 ping 的结果（按时间从新到旧排在下方）。
/// 每次新 ping 开始时把 CUR 冻结进 OLD 头部，于是「最后一次 ping 永远显示在最上部」。
static RESULT_OLD: Mutex<String> = Mutex::new(String::new());
static RESULT_CUR: Mutex<String> = Mutex::new(String::new());

unsafe fn render_result() {
    let old = RESULT_OLD.lock().map(|s| s.clone()).unwrap_or_default();
    let cur = RESULT_CUR.lock().map(|s| s.clone()).unwrap_or_default();
    let full = match (old.is_empty(), cur.is_empty()) {
        (true, _) => cur,
        (false, true) => old,
        (false, false) => format!("{}\r\n{}", cur, old),
    };
    let h = handles().result;
    SetWindowTextW(h, wide(&full).as_ptr());
    // 始终停在顶部：最新一次 ping 的内容位于窗口最上部
    SendMessageW(h, EM_SETSEL, 0, 0);
    SendMessageW(h, EM_SCROLLCARET, 0, 0);
}

unsafe fn append_result(text: &str) {
    if let Ok(mut c) = RESULT_CUR.lock() {
        c.push_str(text);
    }
    render_result();
}

/// 把当前这次 ping 的输出冻结进历史块顶部，开始新的一次
unsafe fn freeze_result_block() {
    let cur = RESULT_CUR
        .lock()
        .map(|mut c| std::mem::take(&mut *c))
        .unwrap_or_default();
    if cur.trim().is_empty() {
        return;
    }
    if let Ok(mut o) = RESULT_OLD.lock() {
        if o.trim().is_empty() {
            *o = cur;
        } else {
            *o = format!("{}\r\n{}", cur, o);
        }
    }
}

unsafe fn clear_result() {
    if let Ok(mut c) = RESULT_CUR.lock() {
        c.clear();
    }
    if let Ok(mut o) = RESULT_OLD.lock() {
        o.clear();
    }
    SetWindowTextW(handles().result, wide("").as_ptr());
}

// ───────────────────────── 输入校验 ─────────────────────────

fn validate_target(raw: &str) -> Result<String, &'static str> {
    let t = raw.trim();
    if t.is_empty() {
        return Err("请输入 IP 地址或域名。");
    }
    if t.len() > 253 {
        return Err("目标过长。");
    }
    if t.chars().any(|c| {
        c.is_whitespace()
            || (c as u32) < 0x20
            || matches!(
                c,
                '&' | '|' | '<' | '>' | '^' | '%' | '!' | '"' | '\'' | '(' | ')' | ';' | ',' | '=' | '$' | '`'
            )
    }) {
        return Err("目标包含非法字符（空格或命令行符号），请只填写 IP 或域名。");
    }
    Ok(t.to_string())
}

/// ping 参数只允许字母、数字和 - . : = , 空格 _；禁止 shell 元字符与控制字符
fn validate_params(raw: &str) -> Result<String, &'static str> {
    let p = raw.trim();
    if p.len() > 256 {
        return Err("参数过长（最多 256 个字符）。");
    }
    if p.chars()
        .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':' | '=' | ',' | ' ' | '_')))
    {
        return Err("参数只允许字母、数字和 - . : = , 空格 _ ，例如 -n 4 -w 1000 -t。");
    }
    Ok(p.to_string())
}

// ───────────────────────── ping 执行（工作线程） ─────────────────────────

/// OEM(GBK) 字节转 Unicode
fn oem_to_string(raw: &[u8]) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let n = unsafe { MultiByteToWideChar(CP_OEMCP, 0, raw.as_ptr(), raw.len() as i32, null_mut(), 0) };
    if n <= 0 {
        return String::from_utf8_lossy(raw).into_owned();
    }
    let mut w = vec![0u16; n as usize];
    let got = unsafe { MultiByteToWideChar(CP_OEMCP, 0, raw.as_ptr(), raw.len() as i32, w.as_mut_ptr(), n) };
    if got <= 0 {
        return String::from_utf8_lossy(raw).into_owned();
    }
    w.truncate(got as usize);
    String::from_utf16_lossy(&w)
}

fn system_ping_path() -> Vec<u16> {
    // 用 %SystemRoot%\System32\ping.exe 绝对路径启动，避免 PATH 异常导致 CreateProcess 找不到
    system_tool_path("ping.exe")
}

/// 执行一次 ping，返回收到的成功回复条数（含 "TTL=" 的行）
fn ping_once(target: &str, params: &str, job: &Arc<Job>) -> usize {
    // 中文 Windows 下 ping 输出为 OEM(GBK) 编码
    let cmd_line = if params.is_empty() {
        format!("ping.exe -4 {}", target)
    } else {
        format!("ping.exe -4 {} {}", params, target)
    };
    let mut cmd_wide = wide(&cmd_line);
    let app_wide = system_ping_path();
    let mut ok_count = 0usize;

    let mut read_pipe: HANDLE = null_mut();
    let mut write_pipe: HANDLE = null_mut();
    // 关键：管道写端必须可继承，否则子进程拿不到 stdout 句柄，读端会立刻收到 ERROR_BROKEN_PIPE(109)
    let mut sa = SECURITY_ATTRIBUTES {
        n_length: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lp_security_descriptor: null_mut(),
        b_inherit_handle: 1,
    };
    let pipe_ok = unsafe { CreatePipe(&mut read_pipe, &mut write_pipe, &mut sa as *mut _ as LPVOID, 0) } != 0;
    if pipe_ok {
        unsafe {
            SetHandleInformation(read_pipe, HANDLE_FLAG_INHERIT, 0);
        }
    }

    let mut si: STARTUPINFOW = unsafe { std::mem::zeroed() };
    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    si.h_std_input = null_mut();
    si.h_std_output = write_pipe;
    si.h_std_error = write_pipe;
    si.dw_flags = if pipe_ok { STARTF_USESTDHANDLES } else { 0 };

    let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let created = unsafe {
        CreateProcessW(
            app_wide.as_ptr(),
            cmd_wide.as_mut_ptr(),
            null_mut(),
            null_mut(),
            if pipe_ok { 1 } else { 0 },
            CREATE_NO_WINDOW,
            null_mut(),
            null(),
            &mut si,
            &mut pi,
        )
    };
    if created == 0 {
        let err = unsafe { GetLastError() };
        if pipe_ok {
            unsafe {
                CloseHandle(read_pipe);
                CloseHandle(write_pipe);
            }
        }
        post_line(
            job,
            format!("无法启动 ping.exe（系统错误 {}），请确认系统路径中存在 ping。", err),
        );
        return 0;
    }
    // 父进程关闭写端，读端才能读到 EOF
    if pipe_ok {
        unsafe { CloseHandle(write_pipe) };
    }
    job.set_child(pi.h_process, pi.h_thread);

    // 边读边发：按 \n 切行。GBK 尾字节范围 0x40-0xFE，不会出现 0x0A，按字节切行是安全的。
    let mut raw: Vec<u8> = Vec::new();
    let mut buf = [0u8; 1024];
    fn feed(job: &Arc<Job>, raw: &mut Vec<u8>, bytes: &[u8], ok_count: &mut usize) {
        raw.extend_from_slice(bytes);
        while let Some(pos) = raw.iter().position(|&b| b == b'\n') {
            let line_bytes: Vec<u8> = raw.drain(..=pos).collect();
            let mut s = oem_to_string(&line_bytes);
            while s.ends_with('\n') || s.ends_with('\r') {
                s.pop();
            }
            if !s.is_empty() {
                if s.contains("TTL=") {
                    *ok_count += 1;
                }
                post_line(job, s);
            }
        }
    }
    if pipe_ok {
        loop {
            if !job.running.load(Ordering::SeqCst) {
                break;
            }
            let mut n: u32 = 0;
            let r = unsafe { ReadFile(read_pipe, buf.as_mut_ptr(), buf.len() as u32, &mut n, null_mut()) };
            if r == 0 || n == 0 {
                break;
            }
            feed(job, &mut raw, &buf[..n as usize], &mut ok_count);
        }
    }
    if !raw.is_empty() {
        let s = oem_to_string(&raw);
        let s = s.trim_end_matches(['\r', '\n']);
        if !s.is_empty() {
            if s.contains("TTL=") {
                ok_count += 1;
            }
            post_line(job, s.to_string());
        }
    }

    unsafe { WaitForSingleObject(pi.h_process, INFINITE) };
    let mut exit_code: u32 = 0;
    unsafe {
        GetExitCodeProcess(pi.h_process, &mut exit_code);
    }

    // 收尾：若 stop 已关闭句柄，这里 take 为 None
    if let Some((h_process, h_thread)) = job.take_child() {
        unsafe {
            CloseHandle(h_process);
            CloseHandle(h_thread);
        }
    }
    if pipe_ok {
        unsafe { CloseHandle(read_pipe) };
    }

    if job.running.load(Ordering::SeqCst) && ok_count == 0 && exit_code != 0 {
        post_line(job, format!("[ping 退出码 {}]", exit_code));
    }
    ok_count
}

fn run_ping(target: String, params: String, job: Arc<Job>) {
    ping_once(&target, &params, &job);
    post_done(&job);
}

/// 一键网络自检：按顺序 ping 三个目标，逐段给出通/不通结论
fn run_check(steps: Vec<(String, String)>, count: usize, job: Arc<Job>) {
    let params = format!("-n {}", count);
    let mut summary: Vec<String> = Vec::new();
    for (i, (label, target)) in steps.iter().enumerate() {
        if !job.running.load(Ordering::SeqCst) {
            break;
        }
        // 每一步各成一块：新块显示在最上方，三步从下到上依次为 1→2→3
        post_freeze(&job);
        post_line(
            &job,
            format!("【第 {}/{} 步 · {}：{}】", i + 1, steps.len(), label, target),
        );
        let ok = ping_once(target, &params, &job);
        if !job.running.load(Ordering::SeqCst) {
            break;
        }
        let pass = ok > 0;
        post_line(
            &job,
            format!(
                "→ {}：{}（收到 {} / {} 条回复）",
                label,
                if pass { "通" } else { "不通" },
                ok,
                count
            ),
        );
        summary.push(format!("{} {}", label, if pass { "通" } else { "不通" }));
    }
    if job.running.load(Ordering::SeqCst) && !summary.is_empty() {
        post_freeze(&job);
        post_line(&job, format!("自检结果：{}", summary.join(" ｜ ")));
    }
    post_done(&job);
}

fn post_line(job: &Arc<Job>, line: String) {
    if !job.running.load(Ordering::SeqCst) {
        return;
    }
    if let Ok(mut q) = QUEUE.lock() {
        q.push(Posted::Line(job.id, line));
    }
    wake_ui();
}

/// 通知 UI 线程把当前结果块冻结进历史块顶部，供自检分步「最新在上」使用
fn post_freeze(job: &Arc<Job>) {
    if !job.running.load(Ordering::SeqCst) {
        return;
    }
    if let Ok(mut q) = QUEUE.lock() {
        q.push(Posted::Freeze(job.id));
    }
    wake_ui();
}

fn post_done(job: &Arc<Job>) {
    if let Ok(mut q) = QUEUE.lock() {
        q.push(Posted::Done(job.id));
    }
    wake_ui();
}

fn wake_ui() {
    if !QUEUE_PENDING.swap(true, Ordering::SeqCst) {
        unsafe {
            PostMessageW(handles().main, WM_APP, 0, 0);
        }
    }
}

// ───────────────────────── 视觉样式：浅色扁平 + 自绘按钮 ─────────────────────────

const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    (b << 16) | (g << 8) | r
}

const CLR_BG: u32 = rgb(246, 247, 249);
const CLR_WHITE: u32 = rgb(255, 255, 255);
const CLR_TEXT: u32 = rgb(38, 45, 58);
const CLR_LABEL: u32 = rgb(82, 94, 112);
const CLR_MUTED: u32 = rgb(154, 163, 178);
const CLR_BORDER: u32 = rgb(214, 220, 230);
const CLR_BLUE: u32 = rgb(37, 100, 227);
const CLR_BLUE_HOVER: u32 = rgb(26, 78, 205);
const CLR_BLUE_PRESS: u32 = rgb(16, 44, 122);
const CLR_RED: u32 = rgb(225, 29, 72);
const CLR_RED_HOVER: u32 = rgb(202, 22, 60);
const CLR_RED_PRESS: u32 = rgb(138, 12, 42);
const CLR_BTN_HOVER: u32 = rgb(232, 238, 248);
const CLR_BTN_PRESS: u32 = rgb(198, 210, 230);
const CLR_BORDER_PRESS: u32 = rgb(140, 162, 196);
const CLR_DISABLED_BG: u32 = rgb(237, 240, 245);

struct Brushes {
    bg: usize,
    white: usize,
    blue: usize,
    blue_hover: usize,
    blue_press: usize,
    red: usize,
    red_hover: usize,
    red_press: usize,
    btn: usize,
    btn_hover: usize,
    btn_press: usize,
    disabled: usize,
}

static BRUSHES: OnceLock<Brushes> = OnceLock::new();
static HOVER_BTN: AtomicUsize = AtomicUsize::new(0);
static PRESSED_BTN: AtomicUsize = AtomicUsize::new(0);
static TRACKING_MOUSE: AtomicBool = AtomicBool::new(false);
static BTN_PROCS: Mutex<Vec<(usize, isize)>> = Mutex::new(Vec::new());

unsafe fn brushes() -> &'static Brushes {
    BRUSHES.get_or_init(|| Brushes {
        bg: CreateSolidBrush(CLR_BG) as usize,
        white: CreateSolidBrush(CLR_WHITE) as usize,
        blue: CreateSolidBrush(CLR_BLUE) as usize,
        blue_hover: CreateSolidBrush(CLR_BLUE_HOVER) as usize,
        blue_press: CreateSolidBrush(CLR_BLUE_PRESS) as usize,
        red: CreateSolidBrush(CLR_RED) as usize,
        red_hover: CreateSolidBrush(CLR_RED_HOVER) as usize,
        red_press: CreateSolidBrush(CLR_RED_PRESS) as usize,
        btn: CreateSolidBrush(CLR_WHITE) as usize,
        btn_hover: CreateSolidBrush(CLR_BTN_HOVER) as usize,
        btn_press: CreateSolidBrush(CLR_BTN_PRESS) as usize,
        disabled: CreateSolidBrush(CLR_DISABLED_BG) as usize,
    })
}

unsafe fn set_btn_enabled(btn: HWND, on: bool) {
    if !on {
        if HOVER_BTN.load(Ordering::SeqCst) == btn as usize {
            HOVER_BTN.store(0, Ordering::SeqCst);
        }
        if PRESSED_BTN.load(Ordering::SeqCst) == btn as usize {
            PRESSED_BTN.store(0, Ordering::SeqCst);
        }
    }
    EnableWindow(btn, if on { 1 } else { 0 });
    InvalidateRect(btn, null(), 1);
}

unsafe fn draw_button(item: &DRAWITEMSTRUCT) {
    let hdc = item.hdc;
    let r = item.rc_item;
    let w = (r.right - r.left).max(1);
    let h = (r.bottom - r.top).max(1);
    let b = brushes();
    let hs = handles();
    let disabled = item.item_state & ODS_DISABLED != 0;
    let pressed = item.item_state & ODS_SELECTED != 0
        || PRESSED_BTN.load(Ordering::SeqCst) == item.hwnd_item as usize;
    let hover = HOVER_BTN.load(Ordering::SeqCst) == item.hwnd_item as usize;
    let is_primary = item.hwnd_item == hs.start_btn;
    let is_stop = item.hwnd_item == hs.stop_btn;

    let (fill, fill_clr, text_clr, border_clr) = if disabled {
        (b.disabled, CLR_DISABLED_BG, CLR_MUTED, CLR_BORDER)
    } else if is_primary {
        (
            if pressed { b.blue_press } else if hover { b.blue_hover } else { b.blue },
            if pressed { CLR_BLUE_PRESS } else if hover { CLR_BLUE_HOVER } else { CLR_BLUE },
            CLR_WHITE,
            CLR_BLUE,
        )
    } else if is_stop {
        (
            if pressed { b.red_press } else if hover { b.red_hover } else { b.red },
            if pressed { CLR_RED_PRESS } else if hover { CLR_RED_HOVER } else { CLR_RED },
            CLR_WHITE,
            CLR_RED,
        )
    } else {
        (
            if pressed { b.btn_press } else if hover { b.btn_hover } else { b.btn },
            if pressed { CLR_BTN_PRESS } else if hover { CLR_BTN_HOVER } else { CLR_WHITE },
            CLR_TEXT,
            if pressed { CLR_BORDER_PRESS } else { CLR_BORDER },
        )
    };

    let rad = ((h.min(w) / 5).max(4)).min(10);
    let fill_pen = CreatePen(0, 1, fill_clr);
    let old_brush = SelectObject(hdc, fill as HANDLE);
    let old_pen = SelectObject(hdc, fill_pen);
    RoundRect(hdc, r.left, r.top, r.right, r.bottom, rad, rad);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
    DeleteObject(fill_pen);

    if disabled || (!is_primary && !is_stop) {
        let border_pen = CreatePen(0, 1, border_clr);
        let old_pen = SelectObject(hdc, border_pen);
        let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
        RoundRect(hdc, r.left, r.top, r.right - 1, r.bottom - 1, rad, rad);
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(border_pen);
    }

    let label = window_text(item.hwnd_item);
    let txt = wide(&label);
    let mut tr = r;
    if pressed {
        // 按下时文字轻微下沉，形成明确的按压反馈
        tr.left += 1;
        tr.right += 1;
        tr.top += 1;
        tr.bottom += 1;
    }
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, text_clr);
    DrawTextW(hdc, txt.as_ptr(), -1, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
}

unsafe fn update_hover(hwnd: HWND) {
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    let hs = handles();
    let btns = [
        hs.start_btn,
        hs.continue_btn,
        hs.setting_btn,
        hs.stop_btn,
        hs.check_btn,
        hs.screen_clear_btn,
        hs.clear_btn,
    ];
    let mut hit: HWND = null_mut();
    for &btn in &btns {
        if IsWindowEnabled(btn) == 0 {
            continue;
        }
        let mut rc: RECT = std::mem::zeroed();
        GetWindowRect(btn, &mut rc);
        if pt.x >= rc.left && pt.x < rc.right && pt.y >= rc.top && pt.y < rc.bottom {
            hit = btn;
            break;
        }
    }
    let old = HOVER_BTN.load(Ordering::SeqCst) as HWND;
    if old != hit {
        if !old.is_null() {
            InvalidateRect(old, null(), 1);
        }
        if !hit.is_null() {
            InvalidateRect(hit, null(), 1);
        }
        HOVER_BTN.store(hit as usize, Ordering::SeqCst);
    }
    if !TRACKING_MOUSE.swap(true, Ordering::SeqCst) {
        let mut tme = TRACKMOUSEEVENT {
            cb_size: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dw_flags: TME_LEAVE,
            hwnd_track: hwnd,
            dw_hover_time: 0,
        };
        TrackMouseEvent(&mut tme);
    }
}

/// 给自绘按钮挂子类，直接接收鼠标移动与按下/松开，保证悬停和按压反馈可靠触发
unsafe fn subclass_button(hwnd: HWND) {
    let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, button_proc as *const () as usize as isize);
    if prev != 0 {
        if let Ok(mut v) = BTN_PROCS.lock() {
            v.push((hwnd as usize, prev));
        }
    }
}

unsafe fn orig_button_proc(hwnd: HWND) -> isize {
    BTN_PROCS
        .lock()
        .ok()
        .and_then(|v| {
            v.iter()
                .rev()
                .find(|(h, _)| *h == hwnd as usize)
                .map(|(_, p)| *p)
        })
        .unwrap_or(0)
}

unsafe extern "system" fn button_proc(
    hwnd: HWND,
    msg: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            update_hover(hwnd);
            if PRESSED_BTN.load(Ordering::SeqCst) == hwnd as usize && HOVER_BTN.load(Ordering::SeqCst) != hwnd as usize {
                PRESSED_BTN.store(0, Ordering::SeqCst);
                InvalidateRect(hwnd, null(), 1);
            }
        }
        WM_LBUTTONDOWN => {
            PRESSED_BTN.store(hwnd as usize, Ordering::SeqCst);
            InvalidateRect(hwnd, null(), 1);
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if PRESSED_BTN.load(Ordering::SeqCst) == hwnd as usize {
                PRESSED_BTN.store(0, Ordering::SeqCst);
                InvalidateRect(hwnd, null(), 1);
            }
        }
        _ => {}
    }
    let prev = orig_button_proc(hwnd);
    if prev != 0 {
        CallWindowProcW(prev, hwnd, msg, w_param, l_param)
    } else {
        DefWindowProcW(hwnd, msg, w_param, l_param)
    }
}

// ───────────────────────── 窗口过程 ─────────────────────────

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            create_child_controls(hwnd);
            0
        }
        WM_SIZE => {
            layout_children();
            0
        }
        WM_CTLCOLORSTATIC => {
            // 窗口浅灰底；结果框与历史下拉显示区不透明白底（防叠影），标签透明无灰影
            let hdc = w_param as HANDLE;
            let ctrl = l_param as HWND;
            let b = brushes();
            if ctrl == handles().result || GetParent(ctrl) == handles().history {
                SetBkMode(hdc, OPAQUE);
                SetBkColor(hdc, CLR_WHITE);
                SetTextColor(hdc, CLR_TEXT);
                b.white as LRESULT
            } else {
                SetBkMode(hdc, TRANSPARENT);
                SetBkColor(hdc, CLR_BG);
                SetTextColor(hdc, CLR_LABEL);
                b.bg as LRESULT
            }
        }
        WM_CTLCOLOREDIT => {
            // 输入框不透明白底，深色文字
            let hdc = w_param as HANDLE;
            SetBkMode(hdc, OPAQUE);
            SetBkColor(hdc, CLR_WHITE);
            SetTextColor(hdc, CLR_TEXT);
            brushes().white as LRESULT
        }
        WM_DRAWITEM => {
            let item = &*(l_param as *const DRAWITEMSTRUCT);
            if item.item_type == ODT_BUTTON {
                draw_button(item);
            }
            1
        }
        WM_MOUSEMOVE => {
            update_hover(hwnd);
            0
        }
        WM_MOUSELEAVE => {
            TRACKING_MOUSE.store(false, Ordering::SeqCst);
            let old = HOVER_BTN.swap(0, Ordering::SeqCst) as HWND;
            if !old.is_null() {
                InvalidateRect(old, null(), 1);
            }
            0
        }
        WM_COMMAND => {
            let id = (w_param & 0xFFFF) as i32;
            let code = ((w_param >> 16) & 0xFFFF) as u32;
            if id == IDC_START && code == BN_CLICKED {
                start_ping(false);
                0
            } else if id == IDC_CONTINUE && code == BN_CLICKED {
                start_ping(true);
                0
            } else if id == IDC_CHECK && code == BN_CLICKED {
                start_check();
                0
            } else if id == IDC_SETTING && code == BN_CLICKED {
                open_settings_dialog(hwnd);
                0
            } else if id == IDC_STOP && code == BN_CLICKED {
                stop_ping();
                0
            } else if id == IDC_CLEAR && code == BN_CLICKED {
                clear_history();
                0
            } else if id == IDC_SCREEN_CLEAR && code == BN_CLICKED {
                clear_result();
                RUN_COUNT.store(0, Ordering::SeqCst);
                0
            } else if id == WND_HISTORY as i32 && code == CBN_SELCHANGE {
                // 从下拉列表选中历史项：回填到目标输入框
                let combo = handles().history;
                let idx = SendMessageW(combo, CB_GETCURSEL, 0, 0);
                if idx >= 0 {
                    let mut buf = [0u16; 512];
                    let len = SendMessageW(combo, CB_GETLBTEXT, idx as WPARAM, buf.as_mut_ptr() as LPARAM);
                    if len > 0 {
                        let s = from_wide(&buf);
                        SetWindowTextW(handles().target, wide(&s).as_ptr());
                        SetFocus(handles().target);
                        SendMessageW(handles().target, EM_SETSEL, 0, -1);
                    }
                }
                0
            } else {
                DefWindowProcW(hwnd, msg, w_param, l_param)
            }
        }
        WM_APP => {
            QUEUE_PENDING.store(false, Ordering::SeqCst);
            let items = QUEUE
                .lock()
                .map(|mut q| std::mem::take(&mut *q))
                .unwrap_or_default();
            let current = CURRENT_JOB_ID.load(Ordering::SeqCst);
            let mut batch = String::new();
            let mut received = RECEIVED.load(Ordering::SeqCst);
            for item in items {
                match item {
                    Posted::Line(job_id, s) => {
                        if job_id != current {
                            continue;
                        }
                        // 每收到一条含 TTL 的回复，进度 +1
                        if s.contains("TTL=") {
                            received = received.saturating_add(1);
                        }
                        batch.push_str(&s);
                        batch.push_str("\r\n");
                    }
                    Posted::Freeze(job_id) => {
                        if !batch.is_empty() {
                            append_result(&batch);
                            batch.clear();
                        }
                        if job_id == current {
                            freeze_result_block();
                        }
                    }
                    Posted::Done(job_id) => {
                        if job_id == current && !batch.is_empty() {
                            append_result(&batch);
                            batch.clear();
                        }
                        if job_id == current {
                            finish_job_ui();
                        }
                    }
                }
            }
            if !batch.is_empty() {
                append_result(&batch);
            }
            RECEIVED.store(received, Ordering::SeqCst);
            0
        }
        WM_DESTROY => {
            // 关闭窗口时结束仍在运行的 ping 子进程
            if let Some(job) = JOB.lock().ok().and_then(|mut g| g.take()) {
                CURRENT_JOB_ID.store(0, Ordering::SeqCst);
                job.stop();
            }
            if let Some(h) = HANDLES.as_ref() {
                DeleteObject(h.font_ui);
                DeleteObject(h.font_mono);
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w_param, l_param),
    }
}

// ───────────────────────── 界面构建与布局 ─────────────────────────

const MARGIN: i32 = 16;
const ROW_H: i32 = 30;
const ROW_GAP: i32 = 10;
const COMBO_DROP_H: i32 = 190;
const LOGPIXELSY: i32 = 90;

/// 当前屏幕 DPI 缩放系数（96 DPI 为 1.0）
fn dpi_scale(hwnd: HWND) -> f32 {
    unsafe {
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return 1.0;
        }
        let dpi = GetDeviceCaps(dc, LOGPIXELSY);
        ReleaseDC(hwnd, dc);
        if dpi <= 0 {
            1.0
        } else {
            dpi as f32 / 96.0
        }
    }
}

/// 用指定字体测量一段文字的像素宽度
fn text_width(font: HANDLE, text: &str) -> i32 {
    unsafe {
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return text.chars().count() as i32 * 16;
        }
        let old = SelectObject(dc, font);
        let w = wide(text);
        let mut sz = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, w.as_ptr(), text.encode_utf16().count() as i32, &mut sz);
        SelectObject(dc, old);
        ReleaseDC(null_mut(), dc);
        sz.cx.max(0)
    }
}

fn create_child_controls(hwnd: HWND) {
    unsafe {
        let h_instance = GetModuleHandleW(null());
        let s = dpi_scale(hwnd);

        let font_ui = CreateFontW(
            -(15.0 * s).round() as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0,
            wide("Microsoft YaHei UI").as_ptr(),
        );
        let font_label = CreateFontW(
            -(15.0 * s).round() as i32, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 4, 0,
            wide("Microsoft YaHei UI").as_ptr(),
        );
        let font_mono = CreateFontW(
            -(16.0 * s).round() as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0,
            wide("Consolas").as_ptr(),
        );

        let mk_label = |text: &str| -> HWND {
            // SS_CENTERIMAGE：单行文本在控件矩形内垂直居中，不会因高度不足被裁
            let h = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | SS_CENTERIMAGE,
                0, 0, 0, 0,
                hwnd,
                0 as HMENU,
                h_instance,
                null_mut(),
            );
            SendMessageW(h, WM_SETFONT, font_label as WPARAM, 1);
            h
        };

        let lbl_target = mk_label("目标：");
        let lbl_params = mk_label("参数：");
        let lbl_history = mk_label("历史：");

        // 默认目标：历史首条，历史为空时用 223.5.5.5
        let default_target = HISTORY
            .lock()
            .ok()
            .and_then(|list| list.first().cloned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_TARGET.to_string());

        let target = CreateWindowExW(
            WS_EX_STATICEDGE,
            wide("EDIT").as_ptr(),
            wide(&default_target).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
            0, 0, 0, 0,
            hwnd,
            WND_TARGET as HMENU,
            h_instance,
            null_mut(),
        );
        SendMessageW(target, WM_SETFONT, font_ui as WPARAM, 1);

        let params = CreateWindowExW(
            WS_EX_STATICEDGE,
            wide("EDIT").as_ptr(),
            wide(DEFAULT_PARAMS).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
            0, 0, 0, 0,
            hwnd,
            WND_PARAMS as HMENU,
            h_instance,
            null_mut(),
        );
        SendMessageW(params, WM_SETFONT, font_ui as WPARAM, 1);

        let history = CreateWindowExW(
            0,
            wide("COMBOBOX").as_ptr(),
            wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST | CBS_HASSTRINGS,
            0, 0, 0, 0,
            hwnd,
            WND_HISTORY as HMENU,
            h_instance,
            null_mut(),
        );
        SendMessageW(history, WM_SETFONT, font_ui as WPARAM, 1);
        {
            let list = HISTORY.lock().map(|l| l.clone()).unwrap_or_default();
            for item in &list {
                let w = wide(item);
                SendMessageW(history, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
            }
            SendMessageW(history, CB_SETCURSEL, usize::MAX, 0);
        }

        let mk_button = |text: &str, id: i32, def: bool| -> HWND {
            let h = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW
                    | if def { BS_DEFPUSHBUTTON } else { 0 },
                0, 0, 0, 0,
                hwnd,
                id as HMENU,
                h_instance,
                null_mut(),
            );
            SendMessageW(h, WM_SETFONT, font_ui as WPARAM, 1);
            subclass_button(h);
            h
        };
        let start_btn = mk_button("开始", IDC_START, true);
        let continue_btn = mk_button("持续", IDC_CONTINUE, false);
        let setting_btn = mk_button("设置", IDC_SETTING, false);
        let stop_btn = mk_button("停止", IDC_STOP, false);
        let check_btn = mk_button("自检", IDC_CHECK, false);
        set_btn_enabled(stop_btn, false);
        let clear_btn = mk_button("清空", IDC_CLEAR, false);
        let screen_clear_btn = mk_button("清屏", IDC_SCREEN_CLEAR, false);

        let result = CreateWindowExW(
            WS_EX_STATICEDGE,
            wide("EDIT").as_ptr(),
            wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY,
            0, 0, 0, 0,
            hwnd,
            WND_RESULT as HMENU,
            h_instance,
            null_mut(),
        );
        SendMessageW(result, WM_SETFONT, font_mono as WPARAM, 1);

        HANDLES = Some(Handles {
            main: hwnd,
            result,
            target,
            params,
            history,
            start_btn,
            continue_btn,
            setting_btn,
            stop_btn,
            check_btn,
            clear_btn,
            screen_clear_btn,
            lbl_target,
            lbl_params,
            lbl_history,
            font_ui,
            font_label,
            font_mono,
        });

        layout_children();
    }
}

unsafe fn layout_children() {
    let h = handles();
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(h.main, &mut rc);
    let cw = rc.right - rc.left;
    let ch = rc.bottom - rc.top;
    let s = dpi_scale(h.main);
    let px = |v: f32| -> i32 { (v * s).round() as i32 };

    let margin = px(MARGIN as f32);
    let row_h = px(ROW_H as f32);
    let gap = px(ROW_GAP as f32);

    // 标签宽度按实际字体量出，避免高 DPI 下文字被截断
    let lbl_w = |text: &str| -> i32 { text_width(h.font_label, text) + px(14.0) };
    let lw_target = lbl_w("目标：");
    let lw_params = lbl_w("参数：");
    let lw_history = lbl_w("历史：");
    // 所有按钮统一宽度和高度，与「开始」一致
    let bw = (text_width(h.font_ui, "开始") + px(26.0)).max(px(76.0));
    // 标签比输入行略高并上下居中，避免中文字体下沿被裁
    let label_h = row_h + px(6.0);
    let label_y_off = -px(3.0);

    // ── 第一行：目标 [输入框] 参数 [输入框] [开始] [持续] [设置] ──
    let y1 = margin;
    // 固定占用 = 2*边距 + 两个标签 + 三个按钮 + 4 个间距
    let fixed = margin * 2 + lw_target + lw_params + bw * 3 + gap * 4;
    let flexible = (cw - fixed).max(px(160.0));
    let target_w = flexible * 60 / 100;
    let params_w = flexible - target_w;

    let lbl_t_x = margin;
    let target_x = lbl_t_x + lw_target;
    let lbl_p_x = target_x + target_w + gap;
    let params_x = lbl_p_x + lw_params;
    let start_x = params_x + params_w + gap;
    let cont_x = start_x + bw + gap;
    let setting_x = cont_x + bw + gap;

    let lbl_y = y1 + label_y_off;
    MoveWindow(h.lbl_target, lbl_t_x, lbl_y, lw_target, label_h, 1);
    MoveWindow(h.target, target_x, y1, target_w, row_h, 1);
    MoveWindow(h.lbl_params, lbl_p_x, lbl_y, lw_params, label_h, 1);
    MoveWindow(h.params, params_x, y1, params_w, row_h, 1);
    MoveWindow(h.start_btn, start_x, y1, bw, row_h, 1);
    MoveWindow(h.continue_btn, cont_x, y1, bw, row_h, 1);
    MoveWindow(h.setting_btn, setting_x, y1, bw, row_h, 1);

    // ── 第二行：历史 [下拉框] [清屏] [清空] [停止] [自检] ──
    let y2 = y1 + row_h + gap;
    let check_x = cw - margin - bw;
    let stop_x = check_x - gap - bw;
    let clear_x = stop_x - gap - bw;
    let screen_x = clear_x - gap - bw;
    let combo_x = margin + lw_history;
    let combo_w = (screen_x - gap - combo_x).max(px(120.0));
    let lbl2_y = y2 + label_y_off;
    MoveWindow(h.lbl_history, margin, lbl2_y, lw_history, label_h, 1);
    MoveWindow(h.history, combo_x, y2, combo_w, px(COMBO_DROP_H as f32), 1);
    MoveWindow(h.screen_clear_btn, screen_x, y2, bw, row_h, 1);
    MoveWindow(h.clear_btn, clear_x, y2, bw, row_h, 1);
    MoveWindow(h.stop_btn, stop_x, y2, bw, row_h, 1);
    MoveWindow(h.check_btn, check_x, y2, bw, row_h, 1);

    // ── 结果框 ──
    let result_top = y2 + row_h + px(12.0);
    let result_h = (ch - result_top - margin).max(px(80.0));
    MoveWindow(h.result, margin, result_top, cw - margin * 2, result_h, 1);
}

// ───────────────────────── 开始 / 停止 / 结束 ─────────────────────────

fn stop_ping() {
    let existing = JOB.lock().ok().and_then(|mut g| g.take());
    if let Some(job) = existing {
        CURRENT_JOB_ID.store(0, Ordering::SeqCst);
        job.stop();
        // 子进程被 TerminateProcess 后读取线程会立刻读到 EOF 并结束
        unsafe {
            set_btn_enabled(handles().start_btn, true);
            set_btn_enabled(handles().continue_btn, true);
            set_btn_enabled(handles().check_btn, true);
            set_btn_enabled(handles().setting_btn, true);
            set_btn_enabled(handles().stop_btn, false);
            append_result("\r\n[已停止]\r\n");
        }
    }
}

/// 持续模式：去掉参数里的 -n <次数>（Windows ping 不允许与 -t 同用），并追加 -t
fn continuous_params(params: &str) -> String {
    let toks: Vec<&str> = params.split_whitespace().collect();
    let mut out: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let t = toks[i];
        if t.eq_ignore_ascii_case("-n") {
            i += 1;
            if i < toks.len() && !toks[i].is_empty() && toks[i].chars().all(|c| c.is_ascii_digit()) {
                i += 1;
            }
            continue;
        }
        if t.len() > 2
            && t[..2].eq_ignore_ascii_case("-n")
            && t[2..].chars().all(|c| c.is_ascii_digit())
        {
            i += 1;
            continue;
        }
        out.push(t);
        i += 1;
    }
    if !out.iter().any(|t| t.eq_ignore_ascii_case("-t")) {
        out.push("-t");
    }
    out.join(" ")
}

fn start_ping(continuous: bool) {
    if CURRENT_JOB_ID.load(Ordering::SeqCst) != 0 {
        return;
    }

    let (raw_target, raw_params) = unsafe { (window_text(handles().target), window_text(handles().params)) };
    let target = match validate_target(&raw_target) {
        Ok(t) => t,
        Err(msg) => {
            unsafe {
                let text = wide(msg);
                let cap = wide("提示");
                MessageBoxW(handles().main, text.as_ptr(), cap.as_ptr(), MB_OK | MB_ICONWARNING);
                SetFocus(handles().target);
            }
            return;
        }
    };
    let params = match validate_params(&raw_params) {
        Ok(p) => p,
        Err(msg) => {
            unsafe {
                let text = wide(msg);
                let cap = wide("提示");
                MessageBoxW(handles().main, text.as_ptr(), cap.as_ptr(), MB_OK | MB_ICONWARNING);
                SetFocus(handles().params);
            }
            return;
        }
    };
    let params = if continuous { continuous_params(&params) } else { params };

    // 记录历史（持久化 + 刷新下拉）
    record_history(&target);

    RECEIVED.store(0, Ordering::SeqCst);

    unsafe {
        // 只在三种情况清屏：手动点「清屏」按钮、关闭程序重开、超过 5 次 ping 自动清一次
        let shown = RUN_COUNT.load(Ordering::SeqCst);
        if shown >= 5 {
            clear_result();
            RUN_COUNT.store(1, Ordering::SeqCst);
        } else {
            RUN_COUNT.store(shown + 1, Ordering::SeqCst);
            freeze_result_block();
        }
        let header = if continuous {
            format!("正在持续 Ping {}（参数：{}，点击「停止」结束）...\r\n\r\n", target, params)
        } else if params.is_empty() {
            format!("正在 Ping {}（参数：默认）...\r\n\r\n", target)
        } else {
            format!("正在 Ping {}（参数：{}）...\r\n\r\n", target, params)
        };
        append_result(&header);
        set_btn_enabled(handles().start_btn, false);
        set_btn_enabled(handles().continue_btn, false);
        set_btn_enabled(handles().check_btn, false);
        set_btn_enabled(handles().setting_btn, false);
        set_btn_enabled(handles().stop_btn, true);
    }

    let id = NEXT_JOB_ID.fetch_add(1, Ordering::SeqCst);
    let job = Arc::new(Job::new(id));
    CURRENT_JOB_ID.store(id, Ordering::SeqCst);
    if let Ok(mut guard) = JOB.lock() {
        *guard = Some(Arc::clone(&job));
    }
    let target_thread = target;
    let params_thread = params;
    if thread::Builder::new()
        .name("ping-worker".into())
        .spawn(move || run_ping(target_thread, params_thread, job))
        .is_err()
    {
        CURRENT_JOB_ID.store(0, Ordering::SeqCst);
        if let Ok(mut guard) = JOB.lock() {
            guard.take();
        }
        unsafe {
            set_btn_enabled(handles().start_btn, true);
            set_btn_enabled(handles().continue_btn, true);
            set_btn_enabled(handles().check_btn, true);
            set_btn_enabled(handles().setting_btn, true);
            set_btn_enabled(handles().stop_btn, false);
            append_result("\r\n[无法创建后台线程]\r\n");
        }
    }
}

/// 从参数框提取 -n 次数，供自检每段使用（默认 4，限制 1..=20）
fn check_count(raw: &str) -> usize {
    let toks: Vec<&str> = raw.split_whitespace().collect();
    for i in 0..toks.len() {
        if toks[i].eq_ignore_ascii_case("-n") {
            if let Some(n) = toks.get(i + 1).and_then(|x| x.parse::<usize>().ok()) {
                return n.clamp(1, 20);
            }
        } else if toks[i].len() > 2 && toks[i][..2].eq_ignore_ascii_case("-n") {
            if let Ok(n) = toks[i][2..].parse::<usize>() {
                return n.clamp(1, 20);
            }
        }
    }
    4
}

fn start_check() {
    if CURRENT_JOB_ID.load(Ordering::SeqCst) != 0 {
        return;
    }
    let cfg = CHECK_TARGETS
        .lock()
        .map(|l| l.clone())
        .unwrap_or_else(|_| default_check_targets());
    let mut steps: Vec<(String, String)> = Vec::new();

    let first = cfg.first().map(|s| s.as_str()).unwrap_or("");
    if first.is_empty() || first.eq_ignore_ascii_case("自动网关") {
        match detect_gateway() {
            Some(g) => steps.push(("网关".to_string(), g)),
            None => unsafe { append_result("[未检测到默认网关，跳过第1步]\r\n") },
        }
    } else {
        match validate_target(first) {
            Ok(t) => steps.push(("第1步".to_string(), t)),
            Err(msg) => {
                unsafe {
                    let text = wide(msg);
                    let cap = wide("提示");
                    MessageBoxW(handles().main, text.as_ptr(), cap.as_ptr(), MB_OK | MB_ICONWARNING);
                }
                unsafe { open_settings_dialog(handles().main) };
                return;
            }
        }
    }
    for (idx, label) in [(1usize, "第2步"), (2usize, "第3步")] {
        let raw = cfg.get(idx).map(|s| s.as_str()).unwrap_or("");
        if raw.is_empty() {
            continue;
        }
        match validate_target(raw) {
            Ok(t) => steps.push((label.to_string(), t)),
            Err(msg) => {
                unsafe {
                    let text = wide(msg);
                    let cap = wide("提示");
                    MessageBoxW(handles().main, text.as_ptr(), cap.as_ptr(), MB_OK | MB_ICONWARNING);
                }
                unsafe { open_settings_dialog(handles().main) };
                return;
            }
        }
    }
    if steps.is_empty() {
        unsafe {
            let text = wide("没有可自检的目标，请先点「设置」填写。");
            let cap = wide("提示");
            MessageBoxW(handles().main, text.as_ptr(), cap.as_ptr(), MB_OK | MB_ICONWARNING);
        }
        return;
    }

    let raw_params = unsafe { window_text(handles().params) };
    let count = check_count(&raw_params);
    RECEIVED.store(0, Ordering::SeqCst);

    unsafe {
        let shown = RUN_COUNT.load(Ordering::SeqCst);
        if shown >= 5 {
            clear_result();
            RUN_COUNT.store(1, Ordering::SeqCst);
        } else {
            RUN_COUNT.store(shown + 1, Ordering::SeqCst);
            freeze_result_block();
        }
        let chain = steps
            .iter()
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>()
            .join(" → ");
        append_result(&format!(
            "正在网络自检（{}，每段 {} 次）...\r\n\r\n",
            chain, count
        ));
        set_btn_enabled(handles().start_btn, false);
        set_btn_enabled(handles().continue_btn, false);
        set_btn_enabled(handles().check_btn, false);
        set_btn_enabled(handles().setting_btn, false);
        set_btn_enabled(handles().stop_btn, true);
    }

    let id = NEXT_JOB_ID.fetch_add(1, Ordering::SeqCst);
    let job = Arc::new(Job::new(id));
    CURRENT_JOB_ID.store(id, Ordering::SeqCst);
    if let Ok(mut guard) = JOB.lock() {
        *guard = Some(Arc::clone(&job));
    }
    if thread::Builder::new()
        .name("ping-check".into())
        .spawn(move || run_check(steps, count, job))
        .is_err()
    {
        CURRENT_JOB_ID.store(0, Ordering::SeqCst);
        if let Ok(mut guard) = JOB.lock() {
            guard.take();
        }
        unsafe {
            set_btn_enabled(handles().start_btn, true);
            set_btn_enabled(handles().continue_btn, true);
            set_btn_enabled(handles().check_btn, true);
            set_btn_enabled(handles().setting_btn, true);
            set_btn_enabled(handles().stop_btn, false);
            append_result("\r\n[无法创建后台线程]\r\n");
        }
    }
}

fn finish_job_ui() {
    CURRENT_JOB_ID.store(0, Ordering::SeqCst);
    if let Ok(mut guard) = JOB.lock() {
        guard.take();
    }
    unsafe {
        set_btn_enabled(handles().start_btn, true);
        set_btn_enabled(handles().continue_btn, true);
        set_btn_enabled(handles().check_btn, true);
        set_btn_enabled(handles().setting_btn, true);
        set_btn_enabled(handles().stop_btn, false);
    }
}

// ───────────────────────── 自检目标设置对话框 ─────────────────────────

const SET_EDIT_1: i32 = 21;
const SET_EDIT_2: i32 = 22;
const SET_EDIT_3: i32 = 23;
static SETTING_OPEN: AtomicBool = AtomicBool::new(false);
static SETTING_FONT: AtomicUsize = AtomicUsize::new(0);
static SETTING_EDITS: [AtomicUsize; 3] = [
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
];
static SETTING_RESULT: Mutex<Option<Vec<String>>> = Mutex::new(None);

unsafe extern "system" fn setting_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let s = dpi_scale(handles().main);
            let font = CreateFontW(
                -(15.0 * s).round() as i32,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                4,
                0,
                wide("Microsoft YaHei UI").as_ptr(),
            );
            SETTING_FONT.store(font as usize, Ordering::SeqCst);
            let h_instance = GetModuleHandleW(null());
            let px = |v: f32| -> i32 { (v * s).round() as i32 };
            let margin = px(16.0);
            let row_h = px(30.0);
            let gap = px(10.0);
            let label_w = px(170.0);
            let btn_w = px(80.0);

            let initial = CHECK_TARGETS
                .lock()
                .map(|l| l.clone())
                .unwrap_or_else(|_| default_check_targets());
            let labels = [
                "第1步（留空=自动网关）：",
                "第2步（DNS / 外网）：",
                "第3步（外网域名）：",
            ];
            let ids = [SET_EDIT_1, SET_EDIT_2, SET_EDIT_3];
            for i in 0..3usize {
                let y = margin + (i as i32) * (row_h + gap);
                let lbl = CreateWindowExW(
                    0,
                    wide("STATIC").as_ptr(),
                    wide(labels[i]).as_ptr(),
                    WS_CHILD | WS_VISIBLE | SS_CENTERIMAGE,
                    margin,
                    y - px(3.0),
                    label_w,
                    row_h + px(6.0),
                    hwnd,
                    0 as HMENU,
                    h_instance,
                    null_mut(),
                );
                SendMessageW(lbl, WM_SETFONT, font as WPARAM, 1);
                let edit = CreateWindowExW(
                    WS_EX_STATICEDGE,
                    wide("EDIT").as_ptr(),
                    wide(initial.get(i).map(|s| s.as_str()).unwrap_or("")).as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
                    margin + label_w + gap,
                    y,
                    px(220.0),
                    row_h,
                    hwnd,
                    ids[i] as HMENU,
                    h_instance,
                    null_mut(),
                );
                SendMessageW(edit, WM_SETFONT, font as WPARAM, 1);
                SETTING_EDITS[i].store(edit as usize, Ordering::SeqCst);
            }
            let btn_y = margin + 3 * (row_h + gap) + px(4.0);
            let ok = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                wide("确定").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON,
                margin + label_w + gap + px(220.0) - btn_w * 2 - gap,
                btn_y,
                btn_w,
                row_h,
                hwnd,
                1 as HMENU,
                h_instance,
                null_mut(),
            );
            SendMessageW(ok, WM_SETFONT, font as WPARAM, 1);
            let cancel = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                wide("取消").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                margin + label_w + gap + px(220.0) - btn_w,
                btn_y,
                btn_w,
                row_h,
                hwnd,
                2 as HMENU,
                h_instance,
                null_mut(),
            );
            SendMessageW(cancel, WM_SETFONT, font as WPARAM, 1);
            0
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
            let hdc = w_param as HANDLE;
            let b = brushes();
            if msg == WM_CTLCOLORSTATIC {
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, CLR_LABEL);
                b.bg as LRESULT
            } else {
                SetBkMode(hdc, OPAQUE);
                SetBkColor(hdc, CLR_WHITE);
                SetTextColor(hdc, CLR_TEXT);
                b.white as LRESULT
            }
        }
        WM_KEYDOWN => {
            if w_param == VK_ESCAPE {
                DestroyWindow(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, w_param, l_param)
        }
        WM_COMMAND => {
            let id = (w_param & 0xFFFF) as i32;
            if id == 2 {
                DestroyWindow(hwnd);
                return 0;
            }
            if id == 1 {
                let mut values = Vec::with_capacity(3);
                for i in 0..3usize {
                    let v = window_text(SETTING_EDITS[i].load(Ordering::SeqCst) as HWND);
                    let t = v.trim().to_string();
                    if !t.is_empty() {
                        if let Err(e) = validate_target(&t) {
                            let text = wide(e);
                            let cap = wide("提示");
                            MessageBoxW(hwnd, text.as_ptr(), cap.as_ptr(), MB_OK | MB_ICONWARNING);
                            SetFocus(SETTING_EDITS[i].load(Ordering::SeqCst) as HWND);
                            return 0;
                        }
                    }
                    values.push(t);
                }
                if values.iter().all(|v| v.is_empty()) {
                    let text = wide("至少填写一个自检目标。");
                    let cap = wide("提示");
                    MessageBoxW(hwnd, text.as_ptr(), cap.as_ptr(), MB_OK | MB_ICONWARNING);
                    return 0;
                }
                if let Ok(mut g) = SETTING_RESULT.lock() {
                    *g = Some(values);
                }
                DestroyWindow(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, w_param, l_param)
        }
        WM_DESTROY => {
            SETTING_OPEN.store(false, Ordering::SeqCst);
            let font = SETTING_FONT.swap(0, Ordering::SeqCst) as HANDLE;
            if !font.is_null() {
                DeleteObject(font);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, w_param, l_param),
    }
}

unsafe fn open_settings_dialog(main_hwnd: HWND) {
    let h_instance = GetModuleHandleW(null());
    let cls = wide("PingCheckSettingClass");
    let wc = WNDCLASSEXW {
        cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfn_wndproc: Some(setting_wnd_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance,
        h_icon: LoadIconW(h_instance, APP_ICON_RES as *const u16),
        h_cursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbr_background: brushes().bg as HANDLE,
        lpsz_menu_name: null(),
        lpsz_class_name: cls.as_ptr(),
        h_icon_sm: LoadIconW(h_instance, APP_ICON_RES as *const u16),
    };
    RegisterClassExW(&wc);

    let s = dpi_scale(main_hwnd);
    let px = |v: f32| -> i32 { (v * s).round() as i32 };
    let w = px(440.0);
    let h = px(200.0);
    let mut rc: RECT = std::mem::zeroed();
    GetWindowRect(main_hwnd, &mut rc);
    let x = rc.left + (rc.right - rc.left - w) / 2;
    let y = rc.top + (rc.bottom - rc.top - h) / 2;
    let title = wide("自检目标设置");
    if let Ok(mut g) = SETTING_RESULT.lock() {
        *g = None;
    }
    let hwnd = CreateWindowExW(
        WS_EX_DLGMODALFRAME,
        cls.as_ptr(),
        title.as_ptr(),
        WS_POPUP | WS_VISIBLE | WS_CAPTION | WS_SYSMENU,
        x,
        y,
        w,
        h,
        main_hwnd,
        null_mut(),
        h_instance,
        null_mut(),
    );
    if hwnd.is_null() {
        return;
    }
    SETTING_OPEN.store(true, Ordering::SeqCst);
    EnableWindow(main_hwnd, 0);
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);

    let mut msg: MSG = std::mem::zeroed();
    while SETTING_OPEN.load(Ordering::SeqCst) {
        if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
            break;
        }
        if msg.message == WM_KEYDOWN && (msg.hwnd == hwnd || GetParent(msg.hwnd) == hwnd) {
            if msg.w_param == VK_ESCAPE {
                DestroyWindow(hwnd);
                continue;
            }
            if msg.w_param == VK_RETURN {
                SendMessageW(hwnd, WM_COMMAND, 1, 0);
                continue;
            }
        }
        if IsDialogMessageW(hwnd, &mut msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    EnableWindow(main_hwnd, 1);
    SetFocus(main_hwnd);

    let result = SETTING_RESULT
        .lock()
        .ok()
        .and_then(|mut g| g.take());
    if let Some(values) = result {
        {
            if let Ok(mut g) = CHECK_TARGETS.lock() {
                *g = values;
            }
        }
        save_config();
    }
}

// ───────────────────────── 入口 ─────────────────────────

fn main() {
    unsafe {
        let _ = SetProcessDPIAware();
        // 启动时加载统一配置（[check] 与 [history]），必要时迁移旧 txt
        {
            let (check, history) = load_config();
            if let Ok(mut g) = HISTORY.lock() {
                *g = history;
            }
            if let Ok(mut g) = CHECK_TARGETS.lock() {
                *g = check;
            }
        }

        let h_instance = GetModuleHandleW(null());
        let class_name = wide("PingGuiWindowClass");

        let wc = WNDCLASSEXW {
            cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wndproc: Some(wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance,
            h_icon: LoadIconW(h_instance, APP_ICON_RES as *const u16),
            h_cursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbr_background: brushes().bg as HANDLE,
            lpsz_menu_name: null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: LoadIconW(h_instance, APP_ICON_RES as *const u16),
        };
        if RegisterClassExW(&wc) == 0 {
            return;
        }

        // 默认窗口大小：按 120 DPI 下 797×576 外框折算（96 DPI 基准 622×421 客户区）
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 620,
            bottom: 415,
        };
        AdjustWindowRectEx(&mut rect, WS_OVERLAPPEDWINDOW, 0, 0);
        // 高 DPI 下按比例放大初始窗口，但不超过屏幕工作区
        let mut width = rect.right - rect.left;
        let mut height = rect.bottom - rect.top;
        {
            let s = dpi_scale(null_mut());
            let screen_w = GetSystemMetrics(0);
            let screen_h = GetSystemMetrics(1) - 60;
            let sw = (width as f32 * s).round() as i32;
            let sh = (height as f32 * s).round() as i32;
            width = sw.min(screen_w - 80).max(560);
            height = sh.min(screen_h - 60).max(380);
        }

        let title = wide("Ping 工具");
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            (GetSystemMetrics(0) - width) / 2,
            (GetSystemMetrics(1) - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            h_instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        SetFocus(handles().target);
        SendMessageW(handles().target, EM_SETSEL, 0, -1);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
