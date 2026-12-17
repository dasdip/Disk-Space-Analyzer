use crate::drives::discover_drives;
use crate::model::{format_bytes, format_count, DriveInfo, NodeId, ScanTree};
use crate::scanner::{scan_path, ScanProgress};
use crate::updater::{
    check_for_updates, download_file_with_progress, launch_installer, update_download_path,
    UpdateCheckResult, UpdateInfo, CURRENT_VERSION,
};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, IntersectClipRect,
    InvalidateRect, LineTo, MoveToEx, RestoreDC, RoundRect, SaveDC, ScreenToClient, SelectObject,
    SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FF_SWISS, FW_BOLD,
    FW_NORMAL, HBRUSH, HDC, HFONT, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{GetSaveFileNameW, OFN_OVERWRITEPROMPT, OPENFILENAMEW};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, InitCommonControlsEx, SetWindowTheme, CDRF_DODEFAULT, CDRF_NEWFONT,
    CDRF_NOTIFYITEMDRAW, CDRF_SKIPDEFAULT, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDDS_SUBITEM,
    ICC_LISTVIEW_CLASSES, ICC_TREEVIEW_CLASSES, INITCOMMONCONTROLSEX, LVCFMT_LEFT, LVCFMT_RIGHT,
    LVCF_FMT, LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVCOLUMNW_FORMAT, LVHITTESTINFO, LVIF_IMAGE,
    LVIF_PARAM, LVIF_TEXT, LVITEMW, LVM_DELETEALLITEMS, LVM_DELETECOLUMN, LVM_GETHEADER,
    LVM_GETNEXTITEM, LVM_HITTEST, LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETBKCOLOR,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETIMAGELIST, LVM_SETITEMCOUNT, LVM_SETITEMTEXTW,
    LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LVNI_SELECTED, LVSIL_SMALL, LVN_GETDISPINFOW,
    LVS_OWNERDATA, MEASUREITEMSTRUCT, NMCUSTOMDRAW, NMCUSTOMDRAW_DRAW_STAGE, NMHDR, NMLISTVIEW,
    NMLVCUSTOMDRAW, NMLVDISPINFOW, NMTREEVIEWW, NM_CLICK,
    NM_CUSTOMDRAW, NM_DBLCLK, NM_RCLICK, ODS_SELECTED, ODT_MENU, TVE_EXPAND, TVGN_CARET,
    TVHITTESTINFO, TVIF_CHILDREN, TVIF_IMAGE, TVIF_PARAM, TVIF_SELECTEDIMAGE, TVIF_STATE,
    TVIF_TEXT, TVINSERTSTRUCTW, TVIS_EXPANDED, TVITEMEXW_CHILDREN, TVITEMW, TVM_DELETEITEM,
    TVM_EXPAND, TVM_HITTEST, TVM_INSERTITEMW, TVM_SELECTITEM, TVM_SETBKCOLOR, TVM_SETIMAGELIST,
    TVM_SETTEXTCOLOR, TVN_ITEMEXPANDINGW, TVN_SELCHANGEDW, TVS_HASBUTTONS, TVS_HASLINES,
    TVS_LINESATROOT, TVS_SHOWSELALWAYS, TVSIL_NORMAL, WC_LISTVIEWW,
    WC_TREEVIEWW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{
    SHBrowseForFolderW, SHGetFileInfoW, SHGetPathFromIDListW, SHGetStockIconInfo,
    ShellExecuteExW, ShellExecuteW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
    SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
    SHGFI_SMALLICON, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGSI_SMALLICON,
    SHGSI_SYSICONINDEX, SHSTOCKICONINFO, SIID_DESKTOPPC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallWindowProcW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, DrawIconEx, GetClientRect, GetCursorPos,
    GetMessageW, GetSystemMetrics, GetWindowLongPtrW, IsWindow, KillTimer, LoadCursorW,
    LoadIconW, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, SendMessageW,
    SetCursor, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TrackPopupMenu, TranslateMessage, CREATESTRUCTW,
    CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, DI_NORMAL, GWLP_USERDATA, GWLP_WNDPROC, HICON, HTCLIENT,
    IDC_ARROW, IDC_HAND, IDC_SIZEWE, MB_ICONERROR, MB_ICONQUESTION, MB_ICONWARNING, MB_OK,
    MB_YESNO, MF_OWNERDRAW, MSG, SM_CXSCREEN, SM_CYSCREEN, SWP_NOZORDER, SW_HIDE, SW_SHOW,
    TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_CAPTURECHANGED, WM_COMMAND, WM_CREATE, WM_DESTROY,
    WM_DRAWITEM, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MEASUREITEM, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NOTIFY, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR,
    WM_SIZE, WM_TIMER, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

const WM_APP_SCAN_DONE: u32 = WM_APP + 1;
const WM_APP_SCAN_TICK: u32 = WM_APP + 2;
const WM_APP_UPDATE_FOUND: u32 = WM_APP + 3;
const WM_APP_ABOUT_UPDATE_STATUS: u32 = WM_APP + 4;
const WM_APP_DL_PROGRESS: u32 = WM_APP + 5;
const WM_APP_DL_DONE: u32 = WM_APP + 6;
const TIMER_SCAN_POLL: usize = 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
const LVS_REPORT: u32 = 0x0001;
const LVS_SINGLESEL: u32 = 0x0004;
const LVS_SHOWSELALWAYS: u32 = 0x0008;
const LVS_EX_FULLROWSELECT: u32 = 0x0020;
const LVS_EX_DOUBLEBUFFER: u32 = 0x0001_0000;
const CDRF_NOTIFYSUBITEMDRAW: u32 = 0x0000_0020;

const MENUBAR_H: i32 = 28;
const TOOLBAR_H: i32 = 44;
const TOP_CHROME_H: i32 = MENUBAR_H + TOOLBAR_H;
const STATUS_H: i32 = 58;
const CHART_W: i32 = 285;
const SPLITTER_W: i32 = 6;

const IDC_TREE: i32 = 101;
const IDC_LIST: i32 = 102;

// Menu / Action IDs
const IDM_ANALYZE: u16 = 1001;
const IDM_BACK: u16 = 1002;
const IDM_EXPLORER: u16 = 1003;
const IDM_CMD: u16 = 1004;
const IDM_PROPERTIES: u16 = 1005;
const IDM_DELETE: u16 = 1006;
const IDM_DELETE_PERM: u16 = 1012;
const IDM_OPEN_ITEM: u16 = 1013;
const IDM_HOME: u16 = 1014;
const IDM_BROWSE: u16 = 1007;
const IDM_EXPORT_CSV: u16 = 1008;
const IDM_REFRESH: u16 = 1009;
const IDM_COPY_PATH: u16 = 1010;
const IDM_EXIT: u16 = 1011;
const IDM_SORT_LETTER: u16 = 1020;
const IDM_SORT_AVAIL_DESC: u16 = 1021;
const IDM_SORT_AVAIL_ASC: u16 = 1022;
const IDM_SORT_USED_DESC: u16 = 1023;
const IDM_SORT_TOTAL_DESC: u16 = 1024;
const IDM_TOGGLE_THEME: u16 = 1030;
const IDM_TOGGLE_CHART: u16 = 1031;
const IDM_THEME_SLATE: u16 = 1032;
const IDM_THEME_CYBER: u16 = 1033;
const IDM_THEME_NORDIC: u16 = 1034;
const IDM_THEME_EMERALD: u16 = 1035;
const IDM_THEME_DAYLIGHT: u16 = 1036;
const IDM_ABOUT: u16 = 1040;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppTheme {
    MidnightSlate,
    CyberNeon,
    NordicFrost,
    EmeraldForest,
    CleanDaylight,
}

#[derive(Clone, Copy)]
struct ThemePalette {
    is_dark: bool,
    caption_bgr: u32,
    menu_bg: COLORREF,
    chrome_bg: COLORREF,
    surface_bg: COLORREF,
    btn_bg: COLORREF,
    btn_hover: COLORREF,
    border: COLORREF,
    text_main: COLORREF,
    text_muted: COLORREF,
    accent: COLORREF,
    accent_hover: COLORREF,
    accent_dark: COLORREF,
    track_bg: COLORREF,
    good: COLORREF,
}

impl AppTheme {
    const ALL: [AppTheme; 5] = [
        AppTheme::MidnightSlate,
        AppTheme::CyberNeon,
        AppTheme::NordicFrost,
        AppTheme::EmeraldForest,
        AppTheme::CleanDaylight,
    ];

    fn key(self) -> &'static str {
        match self {
            AppTheme::MidnightSlate => "midnight_slate",
            AppTheme::CyberNeon => "cyber_neon",
            AppTheme::NordicFrost => "nordic_frost",
            AppTheme::EmeraldForest => "emerald_forest",
            AppTheme::CleanDaylight => "clean_daylight",
        }
    }

    fn label(self) -> &'static str {
        match self {
            AppTheme::MidnightSlate => "Midnight Slate (Dark)",
            AppTheme::CyberNeon => "Cyber Neon (Dark)",
            AppTheme::NordicFrost => "Nordic Frost (Dark)",
            AppTheme::EmeraldForest => "Emerald Forest (Dark)",
            AppTheme::CleanDaylight => "Clean Daylight (Light)",
        }
    }

    fn palette(self) -> ThemePalette {
        match self {
            AppTheme::MidnightSlate => ThemePalette {
                is_dark: true,
                caption_bgr: 0x001B1411,
                menu_bg: rgb(17, 20, 27),
                chrome_bg: rgb(22, 27, 36),
                surface_bg: rgb(20, 25, 34),
                btn_bg: rgb(30, 37, 49),
                btn_hover: rgb(40, 49, 66),
                border: rgb(38, 47, 63),
                text_main: rgb(241, 245, 249),
                text_muted: rgb(148, 163, 184),
                accent: rgb(59, 130, 246),
                accent_hover: rgb(37, 99, 235),
                accent_dark: rgb(29, 78, 216),
                track_bg: rgb(32, 40, 54),
                good: rgb(16, 185, 129),
            },
            AppTheme::CyberNeon => ThemePalette {
                is_dark: true,
                caption_bgr: 0x001A0B0D,
                menu_bg: rgb(13, 11, 26),
                chrome_bg: rgb(19, 16, 36),
                surface_bg: rgb(16, 14, 30),
                btn_bg: rgb(29, 25, 54),
                btn_hover: rgb(43, 37, 78),
                border: rgb(49, 41, 88),
                text_main: rgb(243, 240, 255),
                text_muted: rgb(165, 154, 210),
                accent: rgb(139, 92, 246),
                accent_hover: rgb(124, 58, 237),
                accent_dark: rgb(91, 33, 182),
                track_bg: rgb(34, 29, 62),
                good: rgb(6, 182, 212),
            },
            AppTheme::NordicFrost => ThemePalette {
                is_dark: true,
                caption_bgr: 0x002C201A,
                menu_bg: rgb(26, 32, 44),
                chrome_bg: rgb(32, 39, 54),
                surface_bg: rgb(29, 36, 49),
                btn_bg: rgb(42, 51, 69),
                btn_hover: rgb(56, 68, 92),
                border: rgb(58, 70, 92),
                text_main: rgb(236, 242, 248),
                text_muted: rgb(156, 174, 198),
                accent: rgb(56, 189, 248),
                accent_hover: rgb(14, 165, 233),
                accent_dark: rgb(3, 105, 161),
                track_bg: rgb(44, 54, 74),
                good: rgb(52, 211, 153),
            },
            AppTheme::EmeraldForest => ThemePalette {
                is_dark: true,
                caption_bgr: 0x0012160B,
                menu_bg: rgb(11, 22, 18),
                chrome_bg: rgb(16, 31, 25),
                surface_bg: rgb(14, 27, 22),
                btn_bg: rgb(24, 46, 37),
                btn_hover: rgb(33, 62, 50),
                border: rgb(36, 66, 54),
                text_main: rgb(236, 253, 245),
                text_muted: rgb(134, 180, 160),
                accent: rgb(16, 185, 129),
                accent_hover: rgb(5, 150, 105),
                accent_dark: rgb(4, 120, 87),
                track_bg: rgb(26, 49, 40),
                good: rgb(45, 212, 191),
            },
            AppTheme::CleanDaylight => ThemePalette {
                is_dark: false,
                caption_bgr: 0x00FCFAF8,
                menu_bg: rgb(241, 245, 249),
                chrome_bg: rgb(248, 250, 252),
                surface_bg: rgb(255, 255, 255),
                btn_bg: rgb(255, 255, 255),
                btn_hover: rgb(226, 232, 240),
                border: rgb(226, 232, 240),
                text_main: rgb(15, 23, 42),
                text_muted: rgb(100, 116, 139),
                accent: rgb(37, 99, 235),
                accent_hover: rgb(29, 78, 216),
                accent_dark: rgb(30, 64, 175),
                track_bg: rgb(226, 232, 240),
                good: rgb(16, 185, 129),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DriveSortOrder {
    NameAsc,
    AvailableDesc,
    AvailableAsc,
    UsedDesc,
    TotalDesc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListSortCol {
    Name,
    Size,
    FreeOrShare,
}

#[derive(Clone, Copy)]
struct DriveCardHit {
    drive_idx: usize,
    card_rc: RECT,
    open_rc: RECT,
    analyze_rc: RECT,
}

struct MenuBarItem {
    idx: usize,
    label: &'static str,
    rect: RECT,
}

struct PopupEntry {
    label: String,
    shortcut: &'static str,
    enabled: bool,
    is_sep: bool,
}

struct ToolbarBtn {
    id: u16,
    shortcut: &'static str,
    label: &'static str,
    rect: RECT,
    primary: bool,
    enabled: bool,
}

#[derive(Clone)]
enum TreeItemTag {
    Computer,
    Drive(usize),
    Node(NodeId),
}

#[derive(Clone)]
enum ListItemTag {
    Drive(usize),
    Node(NodeId),
}

struct AppState {
    hwnd: HWND,
    tree_hwnd: HWND,
    list_hwnd: HWND,
    header_hwnd: HWND,
    menu_brush: Option<HBRUSH>,
    font_regular: HFONT,
    font_bold: HFONT,
    font_small: HFONT,
    scan_tick: u32,

    drives: Vec<DriveInfo>,
    drive_icons: Vec<HICON>,
    drive_sort: DriveSortOrder,
    selected_drive_idx: usize,
    viewing_computer: bool,
    custom_path: Option<PathBuf>,

    tree: Option<Arc<ScanTree>>,
    analyzed_roots: HashSet<PathBuf>,
    current_dir: NodeId,
    selected_node: Option<NodeId>,

    list_sort_col: ListSortCol,
    list_sort_desc: bool,

    scanning: bool,
    scan_progress: Arc<ScanProgress>,
    scan_cancel: Arc<AtomicBool>,
    scan_target_label: String,
    scan_rx: Option<Receiver<Option<ScanTree>>>,
    scan_popup_hwnd: Option<HWND>,

    theme: AppTheme,
    dark_mode: bool,
    show_chart: bool,
    split_x: i32,
    dragging_split: bool,

    toolbar_btns: Vec<ToolbarBtn>,
    menubar_items: Vec<MenuBarItem>,
    popup_entries: Vec<PopupEntry>,
    drive_cards: Vec<DriveCardHit>,
    cards_scroll_y: i32,
    cards_max_scroll: i32,
    cards_sb_track: RECT,
    cards_sb_thumb: RECT,
    dragging_cards_scroll: bool,
    cards_drag_offset: i32,
    hovered_btn: Option<u16>,
    hovered_menu: Option<usize>,
    hovered_card: Option<usize>,
    hovered_card_btn: Option<(usize, u8)>,
    tracking_mouse: bool,

    tree_tags: Vec<TreeItemTag>,
    list_tags: Vec<ListItemTag>,
    list_pcts: Vec<f32>,
    list_statuses: Vec<u8>, // 0 = not analyzed, 1 = analyzed, 2 = analyzing
    is_computer_list: bool,
    folder_icon: i32,
    ext_icon_cache: HashMap<String, i32>,
    suppress_tree_sel: bool,
}

static mut ORIG_TREE_PROC: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT> =
    None;
static mut ORIG_LIST_PROC: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT> =
    None;

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn settings_file_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        PathBuf::from(appdata)
            .join("DiskSpaceAnalyzer")
            .join("settings.ini")
    })
}

fn load_theme_pref() -> AppTheme {
    let Some(path) = settings_file_path() else {
        return AppTheme::MidnightSlate;
    };
    match std::fs::read_to_string(path) {
        Ok(content) => {
            for t in AppTheme::ALL {
                if content.contains(t.key()) {
                    return t;
                }
            }
            if content.contains("dark=0") {
                AppTheme::CleanDaylight
            } else {
                AppTheme::MidnightSlate
            }
        }
        Err(_) => AppTheme::MidnightSlate,
    }
}

fn save_theme_pref(theme: AppTheme) {
    if let Some(path) = settings_file_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, format!("theme={}\n", theme.key()));
    }
}

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

pub fn run() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_TREEVIEW_CLASSES | ICC_LISTVIEW_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);

        let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class_name = to_wide("DiskSpaceAnalyzerWin32");

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            hIcon: LoadIconW(Some(hinstance), PCWSTR(1 as *const u16)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let win_w = 1100;
        let win_h = 680;
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let pos_x = ((screen_w - win_w) / 2).max(20);
        let pos_y = ((screen_h - win_h) / 2).max(20);

        let title = to_wide("Disk Space Analyzer");
        let hwnd = CreateWindowExW(
            Default::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            pos_x,
            pos_y,
            win_w,
            win_h,
            None,
            None,
            Some(hinstance),
            None,
        )
        .expect("CreateWindowExW failed");

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        CoUninitialize();
    }
}

unsafe fn create_ui_font(height: i32, bold: bool) -> HFONT {
    let face = to_wide("Segoe UI");
    let mut name = [0u16; 32];
    let copy_len = face.len().min(32);
    name[..copy_len].copy_from_slice(&face[..copy_len]);
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            if bold { FW_BOLD.0 as i32 } else { FW_NORMAL.0 as i32 },
            0,
            0,
            0,
            DEFAULT_CHARSET,
            Default::default(),
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            PCWSTR(face.as_ptr()),
        )
    }
}

unsafe fn computer_icon_index() -> i32 {
    let mut sii = SHSTOCKICONINFO {
        cbSize: std::mem::size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        if SHGetStockIconInfo(SIID_DESKTOPPC, SHGSI_SYSICONINDEX | SHGSI_SMALLICON, &mut sii).is_ok()
        {
            return sii.iSysImageIndex;
        }
    }
    0
}

unsafe fn get_sys_imagelist() -> isize {
    let mut sfi = SHFILEINFOW::default();
    let path = to_wide("C:\\");
    unsafe {
        SHGetFileInfoW(
            PCWSTR(path.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut sfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_SMALLICON,
        ) as isize
    }
}

unsafe fn shell_icon_index(name: &str, is_dir: bool, is_drive: bool) -> i32 {
    let mut sfi = SHFILEINFOW::default();
    let (wpath, attrs, flags) = if is_drive {
        (to_wide(name), 0u32, SHGFI_SYSICONINDEX | SHGFI_SMALLICON)
    } else if is_dir {
        (
            to_wide("folder"),
            0x10u32,
            SHGFI_SYSICONINDEX | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES,
        )
    } else {
        (
            to_wide(name),
            0x80u32,
            SHGFI_SYSICONINDEX | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES,
        )
    };
    unsafe {
        SHGetFileInfoW(
            PCWSTR(wpath.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(attrs),
            Some(&mut sfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            flags,
        );
    }
    sfi.iIcon
}

impl AppState {
    fn sort_drives(&mut self) {
        let sel_mount = self
            .drives
            .get(self.selected_drive_idx)
            .map(|d| d.mount_point.clone());
        match self.drive_sort {
            DriveSortOrder::NameAsc => self.drives.sort_by(|a, b| a.mount_point.cmp(&b.mount_point)),
            DriveSortOrder::AvailableDesc => self.drives.sort_by(|a, b| {
                b.available_bytes
                    .cmp(&a.available_bytes)
                    .then_with(|| a.mount_point.cmp(&b.mount_point))
            }),
            DriveSortOrder::AvailableAsc => self.drives.sort_by(|a, b| {
                a.available_bytes
                    .cmp(&b.available_bytes)
                    .then_with(|| a.mount_point.cmp(&b.mount_point))
            }),
            DriveSortOrder::UsedDesc => self.drives.sort_by(|a, b| {
                b.used_bytes
                    .cmp(&a.used_bytes)
                    .then_with(|| a.mount_point.cmp(&b.mount_point))
            }),
            DriveSortOrder::TotalDesc => self.drives.sort_by(|a, b| {
                b.total_bytes
                    .cmp(&a.total_bytes)
                    .then_with(|| a.mount_point.cmp(&b.mount_point))
            }),
        }
        if let Some(m) = sel_mount {
            self.selected_drive_idx = self
                .drives
                .iter()
                .position(|d| d.mount_point == m)
                .unwrap_or(0);
        } else {
            self.selected_drive_idx = 0;
        }
        unsafe {
            self.load_drive_icons();
        }
    }

    unsafe fn load_drive_icons(&mut self) {
        unsafe {
            for icon in self.drive_icons.drain(..) {
                if !icon.is_invalid() {
                    let _ = DestroyIcon(icon);
                }
            }
            for d in &self.drives {
                let mut sfi = SHFILEINFOW::default();
                let wpath = to_wide(&d.mount_point.to_string_lossy());
                SHGetFileInfoW(
                    PCWSTR(wpath.as_ptr()),
                    windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
                    Some(&mut sfi),
                    std::mem::size_of::<SHFILEINFOW>() as u32,
                    SHGFI_ICON | SHGFI_LARGEICON,
                );
                self.drive_icons.push(sfi.hIcon);
            }
        }
    }

    fn active_target_path(&self) -> Option<PathBuf> {
        if let Some(p) = &self.custom_path {
            Some(p.clone())
        } else {
            self.drives
                .get(self.selected_drive_idx)
                .map(|d| d.mount_point.clone())
        }
    }

    fn active_fs_path(&self) -> Option<PathBuf> {
        if !self.viewing_computer {
            if let Some(tree) = &self.tree {
                if let Some(sel) = self.selected_node {
                    return Some(tree.full_path(sel));
                }
                return Some(tree.full_path(self.current_dir));
            }
        }
        self.active_target_path()
    }

    fn update_toolbar_layout(&mut self, width: i32) {
        let can_analyze = !self.scanning && self.active_target_path().is_some();
        let can_back = !self.viewing_computer;
        let has_path = self.active_fs_path().is_some();
        let can_del = !self.viewing_computer
            && self
                .tree
                .as_ref()
                .zip(self.selected_node)
                .is_some_and(|(t, s)| s != t.root);

        self.menubar_items = vec![
            MenuBarItem { idx: 0, label: "File", rect: RECT { left: 6, top: 2, right: 44, bottom: MENUBAR_H - 2 } },
            MenuBarItem { idx: 1, label: "Edit", rect: RECT { left: 46, top: 2, right: 86, bottom: MENUBAR_H - 2 } },
            MenuBarItem { idx: 2, label: "View", rect: RECT { left: 88, top: 2, right: 132, bottom: MENUBAR_H - 2 } },
            MenuBarItem { idx: 3, label: "Help", rect: RECT { left: 134, top: 2, right: 178, bottom: MENUBAR_H - 2 } },
        ];

        let defs: &[(u16, &str, &str, bool, bool, i32)] = &[
            (IDM_HOME, "H", "Home", !self.viewing_computer, false, 78),
            (
                IDM_ANALYZE,
                if self.scanning { "X" } else { "A" },
                if self.scanning { "Stop" } else { "Analyze" },
                if self.scanning { true } else { can_analyze },
                true,
                88,
            ),
            (IDM_BACK, "B", "Back", can_back, false, 72),
            (IDM_EXPLORER, "E", "Explorer", has_path, false, 88),
            (IDM_CMD, "C", "Command Prompt", has_path, false, 156),
            (IDM_PROPERTIES, "P", "Properties", true, false, 106),
            (IDM_DELETE, "D", "Delete (to Recycle Bin)", can_del, false, 180),
        ];

        self.toolbar_btns.clear();
        let mut x = 8;
        for &(id, shortcut, label, enabled, primary, w) in defs {
            if x + w > width - 90 && id != IDM_ANALYZE {
                continue;
            }
            self.toolbar_btns.push(ToolbarBtn {
                id,
                shortcut,
                label,
                rect: RECT {
                    left: x,
                    top: MENUBAR_H + 6,
                    right: x + w,
                    bottom: TOP_CHROME_H - 6,
                },
                primary,
                enabled,
            });
            x += w + 6;
        }

        // Right-aligned Chart toggle button (Light/Dark moved into View -> Theme submenu)
        let chart_w = 96;
        if width > x + chart_w + 16 {
            self.toolbar_btns.push(ToolbarBtn {
                id: IDM_TOGGLE_CHART,
                shortcut: "",
                label: if self.show_chart { "Hide Chart" } else { "Show Chart" },
                rect: RECT {
                    left: width - chart_w - 10,
                    top: MENUBAR_H + 6,
                    right: width - 10,
                    bottom: TOP_CHROME_H - 6,
                },
                primary: false,
                enabled: true,
            });
        }
    }

    unsafe fn apply_theme(&mut self) {
        let pal = self.theme.palette();
        self.dark_mode = pal.is_dark;
        let dark_val: i32 = if pal.is_dark { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark_val as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            let caption_col: u32 = pal.caption_bgr;
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(35),
                &caption_col as *const u32 as *const _,
                std::mem::size_of::<u32>() as u32,
            );

            let theme_str = if pal.is_dark {
                to_wide("DarkMode_Explorer")
            } else {
                to_wide("Explorer")
            };
            let _ = SetWindowTheme(self.tree_hwnd, PCWSTR(theme_str.as_ptr()), PCWSTR::null());
            let _ = SetWindowTheme(self.list_hwnd, PCWSTR(theme_str.as_ptr()), PCWSTR::null());
            if self.header_hwnd.0 != std::ptr::null_mut() {
                let hdr_theme = if pal.is_dark {
                    to_wide("DarkMode_ItemsView")
                } else {
                    to_wide("ItemsView")
                };
                let _ = SetWindowTheme(self.header_hwnd, PCWSTR(hdr_theme.as_ptr()), PCWSTR::null());
            }

            if let Some(old_b) = self.menu_brush.take() {
                let _ = DeleteObject(old_b.into());
            }

            let bg = pal.surface_bg;
            let fg = pal.text_main;

            SendMessageW(self.tree_hwnd, TVM_SETBKCOLOR, Some(WPARAM(0)), Some(LPARAM(bg.0 as isize)));
            SendMessageW(self.tree_hwnd, TVM_SETTEXTCOLOR, Some(WPARAM(0)), Some(LPARAM(fg.0 as isize)));

            SendMessageW(self.list_hwnd, LVM_SETBKCOLOR, Some(WPARAM(0)), Some(LPARAM(bg.0 as isize)));
            SendMessageW(self.list_hwnd, LVM_SETTEXTBKCOLOR, Some(WPARAM(0)), Some(LPARAM(bg.0 as isize)));
            SendMessageW(self.list_hwnd, LVM_SETTEXTCOLOR, Some(WPARAM(0)), Some(LPARAM(fg.0 as isize)));

            let _ = InvalidateRect(Some(self.hwnd), None, true);
            let _ = InvalidateRect(Some(self.tree_hwnd), None, true);
            let _ = InvalidateRect(Some(self.list_hwnd), None, true);
            if self.header_hwnd.0 != std::ptr::null_mut() {
                let _ = InvalidateRect(Some(self.header_hwnd), None, true);
            }
        }
    }

    unsafe fn populate_tree(&mut self) {
        self.suppress_tree_sel = true;
        unsafe {
            SendMessageW(self.tree_hwnd, TVM_DELETEITEM, Some(WPARAM(0)), Some(LPARAM(0)));
            self.tree_tags.clear();

            let root_idx = self.tree_tags.len();
            self.tree_tags.push(TreeItemTag::Computer);
            let comp_icon = computer_icon_index();
            let comp_text = to_wide("Computer");
            let root_insert = TVINSERTSTRUCTW {
                hParent: Default::default(),
                hInsertAfter: Default::default(),
                Anonymous: windows::Win32::UI::Controls::TVINSERTSTRUCTW_0 {
                    item: TVITEMW {
                        mask: TVIF_TEXT | TVIF_PARAM | TVIF_STATE | TVIF_CHILDREN | TVIF_IMAGE | TVIF_SELECTEDIMAGE,
                        pszText: PWSTR(comp_text.as_ptr() as *mut u16),
                        iImage: comp_icon,
                        iSelectedImage: comp_icon,
                        state: TVIS_EXPANDED,
                        stateMask: TVIS_EXPANDED,
                        cChildren: TVITEMEXW_CHILDREN(1),
                        lParam: LPARAM(root_idx as isize),
                        ..Default::default()
                    },
                },
            };
            let h_comp = SendMessageW(
                self.tree_hwnd,
                TVM_INSERTITEMW,
                Some(WPARAM(0)),
                Some(LPARAM(&root_insert as *const _ as isize)),
            );
            let mut h_selected = h_comp.0;

            let drives = self.drives.clone();
            for (idx, d) in drives.iter().enumerate() {
                let d_tag_idx = self.tree_tags.len();
                self.tree_tags.push(TreeItemTag::Drive(idx));
                let has_tree = self
                    .tree
                    .as_ref()
                    .is_some_and(|t| t.root_path == d.mount_point);

                let d_icon = shell_icon_index(&d.mount_point.to_string_lossy(), true, true);
                let d_text = to_wide(&d.display_title());
                let d_insert = TVINSERTSTRUCTW {
                    hParent: windows::Win32::UI::Controls::HTREEITEM(h_comp.0),
                    hInsertAfter: Default::default(),
                    Anonymous: windows::Win32::UI::Controls::TVINSERTSTRUCTW_0 {
                        item: TVITEMW {
                            mask: TVIF_TEXT | TVIF_PARAM | TVIF_CHILDREN | TVIF_IMAGE | TVIF_SELECTEDIMAGE | if has_tree { TVIF_STATE } else { Default::default() },
                            pszText: PWSTR(d_text.as_ptr() as *mut u16),
                            iImage: d_icon,
                            iSelectedImage: d_icon,
                            state: if has_tree { TVIS_EXPANDED } else { Default::default() },
                            stateMask: TVIS_EXPANDED,
                            cChildren: TVITEMEXW_CHILDREN(if has_tree { 1 } else { 0 }),
                            lParam: LPARAM(d_tag_idx as isize),
                            ..Default::default()
                        },
                    },
                };
                let h_drive = SendMessageW(
                    self.tree_hwnd,
                    TVM_INSERTITEMW,
                    Some(WPARAM(0)),
                    Some(LPARAM(&d_insert as *const _ as isize)),
                );

                if !self.viewing_computer && self.custom_path.is_none() && self.selected_drive_idx == idx {
                    h_selected = h_drive.0;
                }

                if has_tree {
                    if let Some(tree) = self.tree.clone() {
                        self.insert_tree_children(
                            windows::Win32::UI::Controls::HTREEITEM(h_drive.0),
                            &tree,
                            tree.root,
                            0,
                            &mut h_selected,
                        );
                    }
                }
            }

            SendMessageW(
                self.tree_hwnd,
                TVM_SELECTITEM,
                Some(WPARAM(TVGN_CARET as usize)),
                Some(LPARAM(h_selected)),
            );
        }
        self.suppress_tree_sel = false;
    }

    unsafe fn insert_tree_children(
        &mut self,
        parent_htree: windows::Win32::UI::Controls::HTREEITEM,
        tree: &ScanTree,
        parent_nid: NodeId,
        depth: usize,
        h_selected: &mut isize,
    ) {
        let ancestors = if !self.viewing_computer {
            tree.ancestors(self.current_dir)
        } else {
            Vec::new()
        };
        let on_active_path = ancestors.contains(&parent_nid);
        if depth > 2 && !on_active_path {
            return;
        }
        let mut dirs: Vec<NodeId> = tree
            .node(parent_nid)
            .children
            .iter()
            .copied()
            .filter(|&cid| {
                let n = tree.node(cid);
                n.is_dir && !n.deleted
            })
            .collect();
        dirs.sort_by(|&a, &b| tree.node(b).size.cmp(&tree.node(a).size));

        let mut shown: Vec<NodeId> = dirs.iter().copied().take(40).collect();
        for &cid in &dirs {
            if ancestors.contains(&cid) && !shown.contains(&cid) {
                shown.push(cid);
            }
        }

        let folder_icon = self.folder_icon;
        for cid in shown {
            let n = tree.node(cid);
            let tag_idx = self.tree_tags.len();
            self.tree_tags.push(TreeItemTag::Node(cid));
            let has_sub = n
                .children
                .iter()
                .any(|&gc| tree.node(gc).is_dir && !tree.node(gc).deleted);
            let txt = to_wide(&n.name);
            let ins = TVINSERTSTRUCTW {
                hParent: parent_htree,
                hInsertAfter: Default::default(),
                Anonymous: windows::Win32::UI::Controls::TVINSERTSTRUCTW_0 {
                    item: TVITEMW {
                        mask: TVIF_TEXT | TVIF_PARAM | TVIF_CHILDREN | TVIF_IMAGE | TVIF_SELECTEDIMAGE,
                        pszText: PWSTR(txt.as_ptr() as *mut u16),
                        iImage: folder_icon,
                        iSelectedImage: folder_icon,
                        cChildren: TVITEMEXW_CHILDREN(if has_sub { 1 } else { 0 }),
                        lParam: LPARAM(tag_idx as isize),
                        ..Default::default()
                    },
                },
            };
            unsafe {
                let h_node = SendMessageW(
                    self.tree_hwnd,
                    TVM_INSERTITEMW,
                    Some(WPARAM(0)),
                    Some(LPARAM(&ins as *const _ as isize)),
                );
                if !self.viewing_computer && self.current_dir == cid {
                    *h_selected = h_node.0;
                    SendMessageW(
                        self.tree_hwnd,
                        TVM_EXPAND,
                        Some(WPARAM(TVE_EXPAND.0 as usize)),
                        Some(LPARAM(parent_htree.0)),
                    );
                }
                if !self.viewing_computer && ancestors.contains(&cid) && cid != self.current_dir {
                    self.insert_tree_children(
                        windows::Win32::UI::Controls::HTREEITEM(h_node.0),
                        tree,
                        cid,
                        depth + 1,
                        h_selected,
                    );
                }
            }
        }
    }

    unsafe fn cached_icon_for_row(&mut self, row: usize) -> i32 {
        let Some(tag) = self.list_tags.get(row).cloned() else {
            return 0;
        };
        match tag {
            ListItemTag::Drive(d_idx) => {
                if let Some(d) = self.drives.get(d_idx) {
                    let key = format!("drv:{}", d.mount_point.display());
                    if let Some(&ic) = self.ext_icon_cache.get(&key) {
                        return ic;
                    }
                    let ic = unsafe { shell_icon_index(&d.mount_point.to_string_lossy(), true, true) };
                    self.ext_icon_cache.insert(key, ic);
                    ic
                } else {
                    0
                }
            }
            ListItemTag::Node(nid) => {
                let Some(tree) = &self.tree else {
                    return 0;
                };
                let n = tree.node(nid);
                if n.is_dir {
                    return self.folder_icon;
                }
                let ext = n.extension.to_ascii_lowercase();
                if let Some(&ic) = self.ext_icon_cache.get(&ext) {
                    return ic;
                }
                let sample = if ext.is_empty() {
                    "file".to_string()
                } else {
                    format!("file.{}", ext)
                };
                let ic = unsafe { shell_icon_index(&sample, false, false) };
                self.ext_icon_cache.insert(ext, ic);
                ic
            }
        }
    }

    fn disp_text_for_cell(&self, row: usize, col: i32) -> String {
        let Some(tag) = self.list_tags.get(row) else {
            return String::new();
        };
        match tag {
            ListItemTag::Drive(d_idx) => {
                let Some(d) = self.drives.get(*d_idx) else {
                    return String::new();
                };
                match col {
                    0 => d.display_title(),
                    1 => format_bytes(d.total_bytes),
                    2 => format_bytes(d.available_bytes),
                    3 => format!("{:.0}%", self.list_pcts.get(row).copied().unwrap_or(0.0) * 100.0),
                    4 => match self.list_statuses.get(row).copied().unwrap_or(0) {
                        2 => "Analyzing...".to_string(),
                        1 => "Analyzed".to_string(),
                        _ => "Not analyzed".to_string(),
                    },
                    _ => String::new(),
                }
            }
            ListItemTag::Node(nid) => {
                let Some(tree) = &self.tree else {
                    return String::new();
                };
                let n = tree.node(*nid);
                match col {
                    0 => n.name.clone(),
                    1 => format_bytes(n.size),
                    2 => format!("{:.1}%", self.list_pcts.get(row).copied().unwrap_or(0.0) * 100.0),
                    3 => {
                        if n.is_dir {
                            format_count(n.file_count)
                        } else {
                            "1".to_string()
                        }
                    }
                    4 => {
                        if n.is_dir {
                            format_count(n.dir_count)
                        } else {
                            "-".to_string()
                        }
                    }
                    _ => String::new(),
                }
            }
        }
    }

    unsafe fn populate_list(&mut self) {
        unsafe {
            SendMessageW(self.list_hwnd, LVM_SETITEMCOUNT, Some(WPARAM(0)), Some(LPARAM(0)));
            while SendMessageW(self.list_hwnd, LVM_DELETECOLUMN, Some(WPARAM(0)), Some(LPARAM(0))).0 != 0 {}
            self.list_tags.clear();
            self.list_pcts.clear();
            self.list_statuses.clear();

            if self.viewing_computer || self.tree.is_none() {
                self.is_computer_list = true;
                let cols: &[(&str, i32, LVCOLUMNW_FORMAT)] = &[
                    ("Name", 190, LVCFMT_LEFT),
                    ("Total Size", 90, LVCFMT_RIGHT),
                    ("Free Size", 90, LVCFMT_RIGHT),
                    ("Percentage", 145, LVCFMT_LEFT),
                    ("Status", 105, LVCFMT_LEFT),
                ];
                for (i, &(name, w, fmt)) in cols.iter().enumerate() {
                    let wname = to_wide(name);
                    let col = LVCOLUMNW {
                        mask: LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
                        fmt,
                        cx: w,
                        pszText: PWSTR(wname.as_ptr() as *mut u16),
                        ..Default::default()
                    };
                    SendMessageW(
                        self.list_hwnd,
                        LVM_INSERTCOLUMNW,
                        Some(WPARAM(i)),
                        Some(LPARAM(&col as *const _ as isize)),
                    );
                }

                for (idx, d) in self.drives.iter().enumerate() {
                    self.list_tags.push(ListItemTag::Drive(idx));
                    self.list_pcts.push(d.usage_fraction());
                    let is_analyzing = self.scanning
                        && self.scan_target_label == d.mount_point.to_string_lossy();
                    let is_analyzed = self
                        .tree
                        .as_ref()
                        .is_some_and(|t| t.root_path == d.mount_point)
                        || self.analyzed_roots.contains(&d.mount_point);
                    self.list_statuses.push(if is_analyzing {
                        2
                    } else if is_analyzed {
                        1
                    } else {
                        0
                    });
                }
            } else if let Some(tree) = self.tree.clone() {
                self.is_computer_list = false;
                let cols: &[(&str, i32, LVCOLUMNW_FORMAT)] = &[
                    ("Name", 230, LVCFMT_LEFT),
                    ("Size", 90, LVCFMT_RIGHT),
                    ("Percentage", 145, LVCFMT_LEFT),
                    ("Files", 75, LVCFMT_RIGHT),
                    ("Folders", 75, LVCFMT_RIGHT),
                ];
                for (i, &(name, w, fmt)) in cols.iter().enumerate() {
                    let wname = to_wide(name);
                    let col = LVCOLUMNW {
                        mask: LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
                        fmt,
                        cx: w,
                        pszText: PWSTR(wname.as_ptr() as *mut u16),
                        ..Default::default()
                    };
                    SendMessageW(
                        self.list_hwnd,
                        LVM_INSERTCOLUMNW,
                        Some(WPARAM(i)),
                        Some(LPARAM(&col as *const _ as isize)),
                    );
                }

                let dir_node = tree.node(self.current_dir);
                let parent_sz = dir_node.size.max(1) as f64;
                let mut children: Vec<NodeId> = dir_node
                    .children
                    .iter()
                    .copied()
                    .filter(|&id| !tree.node(id).deleted)
                    .collect();

                children.sort_by(|&a, &b| {
                    let na = tree.node(a);
                    let nb = tree.node(b);
                    let ord = match self.list_sort_col {
                        ListSortCol::Name => na.name.to_lowercase().cmp(&nb.name.to_lowercase()),
                        ListSortCol::Size | ListSortCol::FreeOrShare => na.size.cmp(&nb.size),
                    };
                    if self.list_sort_desc { ord.reverse() } else { ord }
                });

                self.list_tags.reserve(children.len());
                self.list_pcts.reserve(children.len());
                self.list_statuses.reserve(children.len());
                for nid in children {
                    let n = tree.node(nid);
                    self.list_tags.push(ListItemTag::Node(nid));
                    let frac = (n.size as f64 / parent_sz).clamp(0.0, 1.0) as f32;
                    self.list_pcts.push(frac);
                    self.list_statuses.push(if n.is_dir { 1 } else { 0 });
                }
            }

            SendMessageW(
                self.list_hwnd,
                LVM_SETITEMCOUNT,
                Some(WPARAM(self.list_tags.len())),
                Some(LPARAM(0)),
            );
            let show_cards = self.viewing_computer || self.tree.is_none();
            let _ = ShowWindow(self.list_hwnd, if show_cards { SW_HIDE } else { SW_SHOW });
            if show_cards {
                let mut rc = RECT::default();
                let _ = GetClientRect(self.hwnd, &mut rc);
                self.layout_children(rc.right - rc.left, rc.bottom - rc.top);
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            } else {
                let _ = InvalidateRect(Some(self.list_hwnd), None, true);
            }
        }
    }

    fn start_scan(&mut self, path: PathBuf) {
        if self.scanning {
            return;
        }
        let progress = Arc::new(ScanProgress::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();

        self.scanning = true;
        self.scan_progress = Arc::clone(&progress);
        self.scan_cancel = Arc::clone(&cancel);
        self.scan_target_label = path.to_string_lossy().into_owned();
        self.scan_rx = Some(rx);
        self.tree = None;

        let hwnd_raw = self.hwnd.0 as isize;
        thread::spawn(move || {
            let result = scan_path(path, progress, cancel);
            let _ = tx.send(result);
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_raw as *mut _)),
                    WM_APP_SCAN_DONE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });

        unsafe {
            if let Some(old_dlg) = self.scan_popup_hwnd.take() {
                let _ = DestroyWindow(old_dlg);
            }
            self.scan_popup_hwnd = show_scan_popup(
                self.hwnd,
                self.theme,
                self.dark_mode,
                self.font_bold,
                self.font_regular,
                self.font_small,
                &self.scan_target_label,
                Arc::clone(&self.scan_progress),
                Arc::clone(&self.scan_cancel),
            );
            SetTimer(Some(self.hwnd), TIMER_SCAN_POLL, 80, None);
            let mut rc = RECT::default();
            let _ = GetClientRect(self.hwnd, &mut rc);
            self.layout_children(rc.right - rc.left, rc.bottom - rc.top);
            self.populate_list();
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    unsafe fn handle_command(&mut self, cmd_id: u16) {
        match cmd_id {
            IDM_HOME => {
                if !self.viewing_computer {
                    self.viewing_computer = true;
                    unsafe {
                        let mut rc = RECT::default();
                        let _ = GetClientRect(self.hwnd, &mut rc);
                        self.update_toolbar_layout(rc.right - rc.left);
                        self.populate_tree();
                        self.populate_list();
                        let _ = InvalidateRect(Some(self.hwnd), None, false);
                    }
                }
            }
            IDM_ANALYZE => {
                if self.scanning {
                    self.scan_cancel.store(true, Ordering::Relaxed);
                } else if let Some(target) = self.active_target_path() {
                    self.start_scan(target);
                }
            }
            IDM_BACK => {
                if !self.viewing_computer {
                    if let Some(tree) = &self.tree {
                        if self.current_dir != tree.root {
                            if let Some(pid) = tree.node(self.current_dir).parent {
                                self.current_dir = pid;
                                self.selected_node = Some(pid);
                                unsafe {
                                    self.populate_tree();
                                    self.populate_list();
                                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                                }
                                return;
                            }
                        }
                    }
                    self.viewing_computer = true;
                    unsafe {
                        let mut rc = RECT::default();
                        let _ = GetClientRect(self.hwnd, &mut rc);
                        self.update_toolbar_layout(rc.right - rc.left);
                        self.populate_tree();
                        self.populate_list();
                        let _ = InvalidateRect(Some(self.hwnd), None, false);
                    }
                }
            }
            IDM_OPEN_ITEM => {
                if self.viewing_computer {
                    if let Some(d) = self.drives.get(self.selected_drive_idx).cloned() {
                        let already = self.tree.as_ref().is_some_and(|t| t.root_path == d.mount_point);
                        if already {
                            self.viewing_computer = false;
                            if let Some(t) = &self.tree {
                                self.current_dir = t.root;
                                self.selected_node = Some(t.root);
                            }
                            unsafe {
                                let mut rc = RECT::default();
                                let _ = GetClientRect(self.hwnd, &mut rc);
                                self.update_toolbar_layout(rc.right - rc.left);
                                self.populate_tree();
                                self.populate_list();
                                let _ = InvalidateRect(Some(self.hwnd), None, false);
                            }
                        } else {
                            self.start_scan(d.mount_point);
                        }
                    }
                } else if let (Some(tree), Some(sel)) = (&self.tree, self.selected_node) {
                    if tree.node(sel).is_dir {
                        self.current_dir = sel;
                        self.selected_node = Some(sel);
                        unsafe {
                            let mut rc = RECT::default();
                            let _ = GetClientRect(self.hwnd, &mut rc);
                            self.update_toolbar_layout(rc.right - rc.left);
                            self.populate_tree();
                            self.populate_list();
                            let _ = InvalidateRect(Some(self.hwnd), None, false);
                        }
                    } else {
                        let p = tree.full_path(sel);
                        let verb = to_wide("open");
                        let file = to_wide(&p.to_string_lossy());
                        unsafe {
                            ShellExecuteW(
                                Some(self.hwnd),
                                PCWSTR(verb.as_ptr()),
                                PCWSTR(file.as_ptr()),
                                PCWSTR::null(),
                                PCWSTR::null(),
                                SW_SHOW,
                            );
                        }
                    }
                }
            }
            IDM_EXPLORER => {
                if let Some(p) = self.active_fs_path() {
                    let wide = if p.is_dir() {
                        to_wide(&p.to_string_lossy())
                    } else {
                        to_wide(&format!("/select,{}", p.display()))
                    };
                    let verb = to_wide("open");
                    let exe = to_wide("explorer.exe");
                    unsafe {
                        ShellExecuteW(
                            Some(self.hwnd),
                            PCWSTR(verb.as_ptr()),
                            PCWSTR(exe.as_ptr()),
                            PCWSTR(wide.as_ptr()),
                            PCWSTR::null(),
                            SW_SHOW,
                        );
                    }
                }
            }
            IDM_CMD => {
                if let Some(p) = self.active_fs_path() {
                    let dir = if p.is_dir() {
                        p
                    } else {
                        p.parent().map(Path::to_path_buf).unwrap_or(p)
                    };
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "cmd.exe", "/K", "cd", "/d"])
                        .arg(dir)
                        .spawn();
                }
            }
            IDM_PROPERTIES => {
                if let Some(p) = self.active_fs_path() {
                    let verb = to_wide("properties");
                    let file = to_wide(&p.to_string_lossy());
                    let mut sei = SHELLEXECUTEINFOW {
                        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
                        fMask: SEE_MASK_INVOKEIDLIST,
                        hwnd: self.hwnd,
                        lpVerb: PCWSTR(verb.as_ptr()),
                        lpFile: PCWSTR(file.as_ptr()),
                        nShow: SW_SHOW.0,
                        ..Default::default()
                    };
                    unsafe {
                        let _ = ShellExecuteExW(&mut sei);
                    }
                }
            }
            IDM_DELETE => {
                if !self.viewing_computer {
                    if let (Some(tree_arc), Some(sel)) = (&mut self.tree, self.selected_node) {
                        if sel != tree_arc.root {
                            let path = tree_arc.full_path(sel);
                            match trash::delete(&path) {
                                Ok(()) => {
                                    let tree_mut = Arc::make_mut(tree_arc);
                                    if tree_mut.ancestors(self.current_dir).contains(&sel) {
                                        self.current_dir =
                                            tree_mut.node(sel).parent.unwrap_or(tree_mut.root);
                                    }
                                    tree_mut.mark_deleted(sel);
                                    self.selected_node = None;
                                    unsafe {
                                        self.populate_tree();
                                        self.populate_list();
                                        let _ = InvalidateRect(Some(self.hwnd), None, false);
                                    }
                                }
                                Err(err) => {
                                    let emsg = to_wide(&format!("Failed to delete: {}", err));
                                    let ecap = to_wide("Error");
                                    unsafe {
                                        MessageBoxW(
                                            Some(self.hwnd),
                                            PCWSTR(emsg.as_ptr()),
                                            PCWSTR(ecap.as_ptr()),
                                            MB_OK | MB_ICONERROR,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
            IDM_DELETE_PERM => {
                if !self.viewing_computer {
                    if let (Some(tree_arc), Some(sel)) = (&mut self.tree, self.selected_node) {
                        if sel != tree_arc.root {
                            let node = tree_arc.node(sel).clone();
                            let path = tree_arc.full_path(sel);
                            let confirmed = unsafe {
                                show_perm_delete_dialog(
                                    self.hwnd,
                                    self.theme,
                                    self.dark_mode,
                                    self.font_bold,
                                    self.font_regular,
                                    self.font_small,
                                    &path,
                                    node.size,
                                    node.is_dir,
                                )
                            };
                            if confirmed {
                                let del_res = if node.is_dir {
                                    std::fs::remove_dir_all(&path)
                                } else {
                                    std::fs::remove_file(&path)
                                };
                                match del_res {
                                    Ok(()) => {
                                        let tree_mut = Arc::make_mut(tree_arc);
                                        if tree_mut.ancestors(self.current_dir).contains(&sel) {
                                            self.current_dir =
                                                tree_mut.node(sel).parent.unwrap_or(tree_mut.root);
                                        }
                                        tree_mut.mark_deleted(sel);
                                        self.selected_node = None;
                                        unsafe {
                                            self.populate_tree();
                                            self.populate_list();
                                            let _ = InvalidateRect(Some(self.hwnd), None, false);
                                        }
                                    }
                                    Err(err) => {
                                        let emsg = to_wide(&format!("Failed to delete: {}", err));
                                        let ecap = to_wide("Error");
                                        unsafe {
                                            MessageBoxW(
                                                Some(self.hwnd),
                                                PCWSTR(emsg.as_ptr()),
                                                PCWSTR(ecap.as_ptr()),
                                                MB_OK | MB_ICONERROR,
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            IDM_BROWSE => {
                if !self.scanning {
                    let title = to_wide("Select Folder to Analyze");
                    let mut bi = BROWSEINFOW {
                        hwndOwner: self.hwnd,
                        lpszTitle: PCWSTR(title.as_ptr()),
                        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
                        ..Default::default()
                    };
                    unsafe {
                        let pidl = SHBrowseForFolderW(&mut bi);
                        if !pidl.is_null() {
                            let mut buf = [0u16; 260];
                            if SHGetPathFromIDListW(pidl, &mut buf).as_bool() {
                                let folder = PathBuf::from(from_wide(&buf));
                                self.custom_path = Some(folder.clone());
                                self.start_scan(folder);
                            }
                        }
                    }
                }
            }
            IDM_EXPORT_CSV => {
                if let Some(tree) = &self.tree {
                    let mut file_buf = to_wide("disk-space-report.csv");
                    file_buf.resize(260, 0);
                    let filter = to_wide("CSV Files (*.csv)\0*.csv\0All Files (*.*)\0*.*\0\0");
                    let mut ofn = OPENFILENAMEW {
                        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
                        hwndOwner: self.hwnd,
                        lpstrFilter: PCWSTR(filter.as_ptr()),
                        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
                        nMaxFile: file_buf.len() as u32,
                        Flags: OFN_OVERWRITEPROMPT,
                        ..Default::default()
                    };
                    unsafe {
                        if GetSaveFileNameW(&mut ofn).as_bool() {
                            let save_path = PathBuf::from(from_wide(&file_buf));
                            let mut csv = String::from(
                                "Name,Type,SizeBytes,SizeFormatted,SharePercent,Files,Folders,FullPath\n",
                            );
                            let dir_node = tree.node(self.current_dir);
                            let parent_sz = dir_node.size.max(1) as f64;
                            for &nid in &dir_node.children {
                                let n = tree.node(nid);
                                if n.deleted {
                                    continue;
                                }
                                let kind = if n.is_dir { "Folder" } else { "File" };
                                let pct = (n.size as f64 / parent_sz) * 100.0;
                                let full = tree.full_path(nid);
                                csv.push_str(&format!(
                                    "\"{}\",{},{},\"{}\",{:.2},{},{},\"{}\"\n",
                                    n.name.replace('"', "\"\""),
                                    kind,
                                    n.size,
                                    format_bytes(n.size),
                                    pct,
                                    n.file_count,
                                    n.dir_count,
                                    full.display().to_string().replace('"', "\"\""),
                                ));
                            }
                            let _ = std::fs::write(&save_path, csv);
                        }
                    }
                }
            }
            IDM_REFRESH => {
                self.drives = discover_drives();
                self.sort_drives();
                unsafe {
                    self.populate_tree();
                    self.populate_list();
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
            }
            IDM_COPY_PATH => {
                if let Some(p) = self.active_fs_path() {
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", &format!("echo {}|clip", p.display())])
                        .spawn();
                }
            }
            IDM_SORT_LETTER
            | IDM_SORT_AVAIL_DESC
            | IDM_SORT_AVAIL_ASC
            | IDM_SORT_USED_DESC
            | IDM_SORT_TOTAL_DESC => {
                self.drive_sort = match cmd_id {
                    IDM_SORT_AVAIL_DESC => DriveSortOrder::AvailableDesc,
                    IDM_SORT_AVAIL_ASC => DriveSortOrder::AvailableAsc,
                    IDM_SORT_USED_DESC => DriveSortOrder::UsedDesc,
                    IDM_SORT_TOTAL_DESC => DriveSortOrder::TotalDesc,
                    _ => DriveSortOrder::NameAsc,
                };
                self.sort_drives();
                unsafe {
                    self.populate_tree();
                    self.populate_list();
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
            }
            IDM_TOGGLE_THEME => {
                self.theme = match self.theme {
                    AppTheme::CleanDaylight => AppTheme::MidnightSlate,
                    _ => AppTheme::CleanDaylight,
                };
                save_theme_pref(self.theme);
                unsafe {
                    let mut rc = RECT::default();
                    let _ = GetClientRect(self.hwnd, &mut rc);
                    self.update_toolbar_layout(rc.right - rc.left);
                    self.apply_theme();
                }
            }
            IDM_THEME_SLATE | IDM_THEME_CYBER | IDM_THEME_NORDIC | IDM_THEME_EMERALD | IDM_THEME_DAYLIGHT => {
                self.theme = match cmd_id {
                    IDM_THEME_CYBER => AppTheme::CyberNeon,
                    IDM_THEME_NORDIC => AppTheme::NordicFrost,
                    IDM_THEME_EMERALD => AppTheme::EmeraldForest,
                    IDM_THEME_DAYLIGHT => AppTheme::CleanDaylight,
                    _ => AppTheme::MidnightSlate,
                };
                save_theme_pref(self.theme);
                unsafe {
                    let mut rc = RECT::default();
                    let _ = GetClientRect(self.hwnd, &mut rc);
                    self.update_toolbar_layout(rc.right - rc.left);
                    self.apply_theme();
                }
            }
            IDM_TOGGLE_CHART => {
                self.show_chart = !self.show_chart;
                unsafe {
                    let mut rc = RECT::default();
                    let _ = GetClientRect(self.hwnd, &mut rc);
                    self.layout_children(rc.right - rc.left, rc.bottom - rc.top);
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
            }
            IDM_ABOUT => {
                unsafe {
                    show_about_window(hwnd_or_self(self.hwnd), self.theme, self.dark_mode, self.font_bold, self.font_regular, self.font_small);
                }
            }
            IDM_EXIT => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            _ => {}
        }
    }

    unsafe fn layout_children(&mut self, width: i32, height: i32) {
        let body_top = TOP_CHROME_H;
        let body_h = (height - body_top - STATUS_H).max(60);
        self.split_x = self.split_x.clamp(160, (width - 280).max(170));
        let chart_w = if self.show_chart && width > self.split_x + SPLITTER_W + 260 + CHART_W {
            CHART_W
        } else {
            0
        };
        let show_cards = self.viewing_computer || self.tree.is_none();
        self.drive_cards.clear();
        self.cards_max_scroll = 0;
        self.cards_sb_track = RECT::default();
        self.cards_sb_thumb = RECT::default();
        unsafe {
            let _ = SetWindowPos(
                self.tree_hwnd,
                None,
                0,
                body_top,
                self.split_x,
                body_h,
                SWP_NOZORDER,
            );
            let list_x = self.split_x + SPLITTER_W;
            let list_w = (width - list_x - chart_w).max(100);
            let _ = SetWindowPos(
                self.list_hwnd,
                None,
                list_x,
                body_top,
                list_w,
                body_h,
                SWP_NOZORDER,
            );
            let _ = ShowWindow(self.list_hwnd, if show_cards { SW_HIDE } else { SW_SHOW });

            if show_cards && !self.drives.is_empty() {
                let pad_x = 18;
                let header_h = 52;
                let gap = 14;
                let card_h = 148;
                let cols_guess = if list_w >= 520 && self.drives.len() > 1 { 2 } else { 1 };
                let rows = ((self.drives.len() as i32) + cols_guess - 1) / cols_guess;
                let total_h = header_h + rows * card_h + (rows - 1).max(0) * gap + 14;
                self.cards_max_scroll = (total_h - body_h).max(0);
                self.cards_scroll_y = self.cards_scroll_y.clamp(0, self.cards_max_scroll);

                let sb_w = if self.cards_max_scroll > 0 { 14 } else { 0 };
                let content_w = (list_w - sb_w).max(200);
                let cols = if content_w >= 520 && self.drives.len() > 1 { 2 } else { 1 };
                let card_w = ((content_w - pad_x * 2 - gap * (cols - 1)) / cols).max(200);

                if self.cards_max_scroll > 0 {
                    let track_top = body_top + header_h;
                    let track_bot = (body_top + body_h - 8).max(track_top + 24);
                    let track_h = (track_bot - track_top).max(24);
                    self.cards_sb_track = RECT {
                        left: list_x + list_w - 12,
                        top: track_top,
                        right: list_x + list_w - 4,
                        bottom: track_bot,
                    };
                    let view_h = (body_h - header_h).max(40);
                    let scroll_content_h = (total_h - header_h).max(view_h);
                    let thumb_h = ((track_h as f32 * (view_h as f32 / scroll_content_h as f32))
                        .round() as i32)
                        .clamp(28, track_h);
                    let travel = (track_h - thumb_h).max(1);
                    let thumb_top = track_top
                        + ((self.cards_scroll_y as f32 / self.cards_max_scroll as f32)
                            * travel as f32)
                            .round() as i32;
                    self.cards_sb_thumb = RECT {
                        left: self.cards_sb_track.left,
                        top: thumb_top,
                        right: self.cards_sb_track.right,
                        bottom: thumb_top + thumb_h,
                    };
                }

                for (idx, _) in self.drives.iter().enumerate() {
                    let col = (idx as i32) % cols;
                    let row = (idx as i32) / cols;
                    let cx = list_x + pad_x + col * (card_w + gap);
                    let cy = body_top + header_h + row * (card_h + gap) - self.cards_scroll_y;
                    let card_rc = RECT {
                        left: cx,
                        top: cy,
                        right: cx + card_w,
                        bottom: cy + card_h,
                    };
                    let btn_h = 26;
                    let btn_y = card_rc.bottom - 12 - btn_h;
                    let analyze_rc = RECT {
                        left: card_rc.right - 14 - 76,
                        top: btn_y,
                        right: card_rc.right - 14,
                        bottom: btn_y + btn_h,
                    };
                    let open_rc = RECT {
                        left: analyze_rc.left - 8 - 62,
                        top: btn_y,
                        right: analyze_rc.left - 8,
                        bottom: btn_y + btn_h,
                    };
                    self.drive_cards.push(DriveCardHit {
                        drive_idx: idx,
                        card_rc,
                        open_rc,
                        analyze_rc,
                    });
                }
            }
        }
        self.update_toolbar_layout(width);
    }
}

unsafe fn shortcut_cmd_for_vk(vk: u16) -> Option<u16> {
    unsafe {
        if GetKeyState(0x11) < 0 || GetKeyState(0x12) < 0 {
            return None;
        }
        let shift = (GetKeyState(0x10) as u16 & 0x8000) != 0;
        match vk {
            0x48 => Some(IDM_HOME),       // H
            0x41 => Some(IDM_ANALYZE),    // A
            0x42 | 0x08 => Some(IDM_BACK), // B or Backspace
            0x45 => Some(IDM_EXPLORER),   // E
            0x43 => Some(IDM_CMD),        // C
            0x50 => Some(IDM_PROPERTIES), // P
            0x44 => Some(IDM_DELETE),     // D
            0x2E => Some(if shift { IDM_DELETE_PERM } else { IDM_DELETE }), // Del / Shift+Del
            0x74 => Some(IDM_REFRESH),    // F5
            0x70 => Some(IDM_ABOUT),      // F1
            _ => None,
        }
    }
}

unsafe fn try_forward_shortcut(child_hwnd: HWND, vk: u16) -> bool {
    unsafe {
        if let Some(cmd) = shortcut_cmd_for_vk(vk) {
            if let Ok(parent) = windows::Win32::UI::WindowsAndMessaging::GetParent(child_hwnd) {
                SendMessageW(parent, WM_COMMAND, Some(WPARAM(cmd as usize)), Some(LPARAM(0)));
                return true;
            }
        }
        false
    }
}

unsafe extern "system" fn tree_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == WM_NOTIFY {
            let nm = &*(lparam.0 as *const NMHDR);
            if nm.code == NM_CUSTOMDRAW {
                if let Ok(parent) = windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd) {
                    let res = SendMessageW(parent, WM_NOTIFY, Some(wparam), Some(lparam));
                    if res.0 != 0 {
                        return res;
                    }
                }
            }
        }
        if msg == WM_KEYDOWN && try_forward_shortcut(hwnd, wparam.0 as u16) {
            return LRESULT(0);
        }
        if msg == WM_SETCURSOR && (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
            let mut pt = windows::Win32::Foundation::POINT::default();
            if GetCursorPos(&mut pt).is_ok() && ScreenToClient(hwnd, &mut pt).as_bool() {
                let mut hti = TVHITTESTINFO {
                    pt,
                    ..Default::default()
                };
                SendMessageW(
                    hwnd,
                    TVM_HITTEST,
                    Some(WPARAM(0)),
                    Some(LPARAM(&mut hti as *mut _ as isize)),
                );
                if hti.hItem.0 != 0 {
                    SetCursor(LoadCursorW(None, IDC_HAND).ok());
                    return LRESULT(1);
                }
            }
        }
        if let Some(orig) = ORIG_TREE_PROC {
            CallWindowProcW(Some(orig), hwnd, msg, wparam, lparam)
        } else {
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe extern "system" fn list_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == WM_NOTIFY {
            let nm = &*(lparam.0 as *const NMHDR);
            if nm.code == NM_CUSTOMDRAW {
                if let Ok(parent) = windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd) {
                    let res = SendMessageW(parent, WM_NOTIFY, Some(wparam), Some(lparam));
                    if res.0 != 0 {
                        return res;
                    }
                }
            }
        }
        if msg == WM_KEYDOWN && try_forward_shortcut(hwnd, wparam.0 as u16) {
            return LRESULT(0);
        }
        if msg == WM_SETCURSOR && (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
            let mut pt = windows::Win32::Foundation::POINT::default();
            if GetCursorPos(&mut pt).is_ok() && ScreenToClient(hwnd, &mut pt).as_bool() {
                let mut hti = LVHITTESTINFO {
                    pt,
                    ..Default::default()
                };
                SendMessageW(
                    hwnd,
                    LVM_HITTEST,
                    Some(WPARAM(0)),
                    Some(LPARAM(&mut hti as *mut _ as isize)),
                );
                if hti.iItem >= 0 {
                    SetCursor(LoadCursorW(None, IDC_HAND).ok());
                    return LRESULT(1);
                }
            }
        }
        if let Some(orig) = ORIG_LIST_PROC {
            CallWindowProcW(Some(orig), hwnd, msg, wparam, lparam)
        } else {
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == WM_CREATE {
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            let hinst = cs.hInstance;

            let font_regular = create_ui_font(-14, false);
            let font_bold = create_ui_font(-14, true);
            let font_small = create_ui_font(-12, false);

            let tree_hwnd = CreateWindowExW(
                Default::default(),
                WC_TREEVIEWW,
                PCWSTR::null(),
                windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    WS_CHILD.0
                        | WS_VISIBLE.0
                        | TVS_HASBUTTONS
                        | TVS_HASLINES
                        | TVS_LINESATROOT
                        | TVS_SHOWSELALWAYS,
                ),
                0,
                TOP_CHROME_H,
                230,
                400,
                Some(hwnd),
                Some(windows::Win32::UI::WindowsAndMessaging::HMENU(
                    IDC_TREE as isize as *mut _,
                )),
                Some(hinst),
                None,
            )
            .unwrap_or_default();

            let list_hwnd = CreateWindowExW(
                Default::default(),
                WC_LISTVIEWW,
                PCWSTR::null(),
                windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    WS_CHILD.0
                        | WS_VISIBLE.0
                        | LVS_REPORT
                        | LVS_SHOWSELALWAYS
                        | LVS_SINGLESEL
                        | LVS_OWNERDATA,
                ),
                235,
                TOP_CHROME_H,
                680,
                400,
                Some(hwnd),
                Some(windows::Win32::UI::WindowsAndMessaging::HMENU(
                    IDC_LIST as isize as *mut _,
                )),
                Some(hinst),
                None,
            )
            .unwrap_or_default();

            let _ = SetWindowTheme(tree_hwnd, PCWSTR(to_wide("Explorer").as_ptr()), PCWSTR::null());
            let _ = SetWindowTheme(list_hwnd, PCWSTR(to_wide("Explorer").as_ptr()), PCWSTR::null());
            SendMessageW(
                list_hwnd,
                LVM_SETEXTENDEDLISTVIEWSTYLE,
                Some(WPARAM(0)),
                Some(LPARAM((LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as isize)),
            );

            // Modern comfortable TreeView row height (TVM_SETITEMHEIGHT = 0x111B)
            SendMessageW(tree_hwnd, 0x111B, Some(WPARAM(24)), Some(LPARAM(0)));
            let sys_iml = get_sys_imagelist();
            if sys_iml != 0 {
                SendMessageW(
                    tree_hwnd,
                    TVM_SETIMAGELIST,
                    Some(WPARAM(TVSIL_NORMAL as usize)),
                    Some(LPARAM(sys_iml)),
                );
                SendMessageW(
                    list_hwnd,
                    LVM_SETIMAGELIST,
                    Some(WPARAM(LVSIL_SMALL as usize)),
                    Some(LPARAM(sys_iml)),
                );
            }
            let header_raw = SendMessageW(list_hwnd, LVM_GETHEADER, Some(WPARAM(0)), Some(LPARAM(0))).0;
            let header_hwnd = HWND(header_raw as *mut _);

            // Subclass TreeView and ListView for pointing-hand hover cursor
            let orig_tree = SetWindowLongPtrW(tree_hwnd, GWLP_WNDPROC, tree_subclass_proc as isize);
            if orig_tree != 0 {
                ORIG_TREE_PROC = Some(std::mem::transmute(orig_tree));
            }
            let orig_list = SetWindowLongPtrW(list_hwnd, GWLP_WNDPROC, list_subclass_proc as isize);
            if orig_list != 0 {
                ORIG_LIST_PROC = Some(std::mem::transmute(orig_list));
            }

            let mut drives = discover_drives();
            drives.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));

            let init_theme = load_theme_pref();
            let mut state = Box::new(AppState {
                hwnd,
                tree_hwnd,
                list_hwnd,
                header_hwnd,
                menu_brush: None,
                font_regular,
                font_bold,
                font_small,
                scan_tick: 0,
                drives,
                drive_icons: Vec::new(),
                drive_sort: DriveSortOrder::NameAsc,
                selected_drive_idx: 0,
                viewing_computer: true,
                custom_path: None,
                tree: None,
                analyzed_roots: HashSet::new(),
                current_dir: 0,
                selected_node: None,
                list_sort_col: ListSortCol::Size,
                list_sort_desc: true,
                scanning: false,
                scan_progress: Arc::new(ScanProgress::default()),
                scan_cancel: Arc::new(AtomicBool::new(false)),
                scan_target_label: String::new(),
                scan_rx: None,
                scan_popup_hwnd: None,
                theme: init_theme,
                dark_mode: init_theme.palette().is_dark,
                show_chart: true,
                split_x: 245,
                dragging_split: false,
                toolbar_btns: Vec::new(),
                menubar_items: Vec::new(),
                popup_entries: Vec::new(),
                drive_cards: Vec::new(),
                cards_scroll_y: 0,
                cards_max_scroll: 0,
                cards_sb_track: RECT::default(),
                cards_sb_thumb: RECT::default(),
                dragging_cards_scroll: false,
                cards_drag_offset: 0,
                hovered_btn: None,
                hovered_menu: None,
                hovered_card: None,
                hovered_card_btn: None,
                tracking_mouse: false,
                tree_tags: Vec::new(),
                list_tags: Vec::new(),
                list_pcts: Vec::new(),
                list_statuses: Vec::new(),
                is_computer_list: true,
                folder_icon: shell_icon_index("folder", true, false),
                ext_icon_cache: HashMap::new(),
                suppress_tree_sel: false,
            });

            state.load_drive_icons();
            state.apply_theme();
            state.populate_tree();
            state.populate_list();

            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            state.layout_children(rc.right - rc.left, rc.bottom - rc.top);

            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);

            // Check GitHub for updates in background on every launch
            let hwnd_val = hwnd.0 as usize;
            thread::spawn(move || {
                if let UpdateCheckResult::UpdateAvailable(info) = check_for_updates() {
                    let target = HWND(hwnd_val as *mut _);
                    if IsWindow(Some(target)).as_bool() {
                        let ptr = Box::into_raw(Box::new(info));
                        let _ = PostMessageW(
                            Some(target),
                            WM_APP_UPDATE_FOUND,
                            WPARAM(0),
                            LPARAM(ptr as isize),
                        );
                    }
                }
            });

            return LRESULT(0);
        }

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let state = &mut *ptr;

        match msg {
            WM_GETMINMAXINFO => {
                let mmi = &mut *(lparam.0 as *mut windows::Win32::UI::WindowsAndMessaging::MINMAXINFO);
                mmi.ptMinTrackSize.x = 820;
                mmi.ptMinTrackSize.y = 520;
                return LRESULT(0);
            }
            WM_SIZE => {
                let w = (lparam.0 & 0xFFFF) as i32;
                let h = ((lparam.0 >> 16) & 0xFFFF) as i32;
                state.layout_children(w, h);
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            WM_COMMAND => {
                let cmd_id = (wparam.0 & 0xFFFF) as u16;
                state.handle_command(cmd_id);
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                match vk {
                    0x48 => state.handle_command(IDM_HOME),       // H
                    0x41 => state.handle_command(IDM_ANALYZE),    // A
                    0x42 | 0x08 => state.handle_command(IDM_BACK), // B or Backspace
                    0x45 => state.handle_command(IDM_EXPLORER),   // E
                    0x43 => state.handle_command(IDM_CMD),        // C
                    0x50 => state.handle_command(IDM_PROPERTIES), // P
                    0x44 => state.handle_command(IDM_DELETE),       // D
                    0x2E => {
                        let shift = (GetKeyState(0x10) as u16 & 0x8000) != 0;
                        state.handle_command(if shift { IDM_DELETE_PERM } else { IDM_DELETE });
                    }
                    0x74 => state.handle_command(IDM_REFRESH),    // F5
                    0x70 => state.handle_command(IDM_ABOUT),      // F1
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_TIMER => {
                if wparam.0 == TIMER_SCAN_POLL {
                    state.scan_tick = state.scan_tick.wrapping_add(1);
                    if let Some(shwnd) = state.scan_popup_hwnd {
                        if IsWindow(Some(shwnd)).as_bool() {
                            SendMessageW(
                                shwnd,
                                WM_APP_SCAN_TICK,
                                Some(WPARAM(state.scan_tick as usize)),
                                Some(LPARAM(0)),
                            );
                        }
                    }
                }
                return LRESULT(0);
            }
            WM_APP_UPDATE_FOUND => {
                if lparam.0 != 0 {
                    let info = *Box::from_raw(lparam.0 as *mut UpdateInfo);
                    show_update_dialog(
                        hwnd,
                        state.theme,
                        state.dark_mode,
                        state.font_bold,
                        state.font_regular,
                        state.font_small,
                        info,
                    );
                }
                return LRESULT(0);
            }
            WM_APP_SCAN_DONE => {
                let _ = KillTimer(Some(hwnd), TIMER_SCAN_POLL);
                state.scanning = false;
                if let Some(shwnd) = state.scan_popup_hwnd.take() {
                    let _ = DestroyWindow(shwnd);
                }
                if let Some(rx) = state.scan_rx.take() {
                    if let Ok(Some(tree)) = rx.try_recv() {
                        state.analyzed_roots.insert(tree.root_path.clone());
                        state.current_dir = tree.root;
                        state.selected_node = Some(tree.root);
                        state.viewing_computer = false;
                        state.tree = Some(Arc::new(tree));
                    }
                }
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                state.layout_children(rc.right - rc.left, rc.bottom - rc.top);
                state.populate_tree();
                state.populate_list();
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            WM_SETCURSOR => {
                if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                    let mut pt = windows::Win32::Foundation::POINT::default();
                    if GetCursorPos(&mut pt).is_ok() && ScreenToClient(hwnd, &mut pt).as_bool() {
                        let mut rc = RECT::default();
                        let _ = GetClientRect(hwnd, &mut rc);
                        let in_split = pt.y >= TOP_CHROME_H
                            && pt.y <= rc.bottom - STATUS_H
                            && pt.x >= state.split_x - 2
                            && pt.x <= state.split_x + SPLITTER_W + 2;
                        if in_split || state.dragging_split {
                            SetCursor(LoadCursorW(None, IDC_SIZEWE).ok());
                            return LRESULT(1);
                        }
                        if state.hovered_btn.is_some()
                            || state.hovered_menu.is_some()
                            || state.hovered_card.is_some()
                            || state.hovered_card_btn.is_some()
                        {
                            SetCursor(LoadCursorW(None, IDC_HAND).ok());
                            return LRESULT(1);
                        }
                    }
                }
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if !state.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    state.tracking_mouse = true;
                }
                if state.dragging_cards_scroll && state.cards_max_scroll > 0 {
                    let track_h = (state.cards_sb_track.bottom - state.cards_sb_track.top).max(1);
                    let thumb_h = (state.cards_sb_thumb.bottom - state.cards_sb_thumb.top).max(1);
                    let travel = (track_h - thumb_h).max(1);
                    let rel = (y - state.cards_drag_offset - state.cards_sb_track.top).clamp(0, travel);
                    state.cards_scroll_y = ((rel as f32 / travel as f32)
                        * state.cards_max_scroll as f32)
                        .round() as i32;
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    state.layout_children(rc.right - rc.left, rc.bottom - rc.top);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
                if state.dragging_split {
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    state.split_x = x;
                    state.layout_children(rc.right - rc.left, rc.bottom - rc.top);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
                let new_hover = state
                    .toolbar_btns
                    .iter()
                    .find(|b| {
                        b.enabled
                            && x >= b.rect.left
                            && x <= b.rect.right
                            && y >= b.rect.top
                            && y <= b.rect.bottom
                    })
                    .map(|b| b.id);
                let new_mhover = state
                    .menubar_items
                    .iter()
                    .find(|m| x >= m.rect.left && x <= m.rect.right && y >= m.rect.top && y <= m.rect.bottom)
                    .map(|m| m.idx);
                let mut need_redraw = false;
                if new_hover != state.hovered_btn || new_mhover != state.hovered_menu {
                    state.hovered_btn = new_hover;
                    state.hovered_menu = new_mhover;
                    let _ = InvalidateRect(
                        Some(hwnd),
                        Some(&RECT {
                            left: 0,
                            top: 0,
                            right: 2000,
                            bottom: TOP_CHROME_H,
                        }),
                        false,
                    );
                }
                let (new_card, new_card_btn) = if (state.viewing_computer || state.tree.is_none())
                    && y >= TOP_CHROME_H + 50
                {
                    if let Some(c) = state.drive_cards.iter().find(|c| {
                        x >= c.card_rc.left && x <= c.card_rc.right && y >= c.card_rc.top && y <= c.card_rc.bottom
                    }) {
                        let btn = if x >= c.open_rc.left && x <= c.open_rc.right && y >= c.open_rc.top && y <= c.open_rc.bottom {
                            Some((c.drive_idx, 1u8))
                        } else if x >= c.analyze_rc.left && x <= c.analyze_rc.right && y >= c.analyze_rc.top && y <= c.analyze_rc.bottom {
                            Some((c.drive_idx, 2u8))
                        } else {
                            None
                        };
                        (Some(c.drive_idx), btn)
                    } else {
                        (None, None)
                    }
                } else {
                    (None, None)
                };
                if new_card != state.hovered_card || new_card_btn != state.hovered_card_btn {
                    state.hovered_card = new_card;
                    state.hovered_card_btn = new_card_btn;
                    need_redraw = true;
                }
                if need_redraw {
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    let cards_rc = RECT {
                        left: state.split_x + SPLITTER_W,
                        top: TOP_CHROME_H,
                        right: rc.right,
                        bottom: rc.bottom - STATUS_H,
                    };
                    let _ = InvalidateRect(Some(hwnd), Some(&cards_rc), false);
                }
                return LRESULT(0);
            }
            WM_MOUSELEAVE => {
                state.tracking_mouse = false;
                let had_chrome = state.hovered_btn.is_some() || state.hovered_menu.is_some();
                let had_card = state.hovered_card.is_some() || state.hovered_card_btn.is_some();
                if had_chrome || had_card {
                    state.hovered_btn = None;
                    state.hovered_menu = None;
                    state.hovered_card = None;
                    state.hovered_card_btn = None;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                if y >= TOP_CHROME_H
                    && y <= rc.bottom - STATUS_H
                    && x >= state.split_x - 2
                    && x <= state.split_x + SPLITTER_W + 2
                {
                    state.dragging_split = true;
                    SetCapture(hwnd);
                    return LRESULT(0);
                }
                if let Some(m) = state
                    .menubar_items
                    .iter()
                    .find(|m| x >= m.rect.left && x <= m.rect.right && y >= m.rect.top && y <= m.rect.bottom)
                {
                    let idx = m.idx;
                    let left = m.rect.left;
                    show_menu_popup(hwnd, state, idx, left);
                    return LRESULT(0);
                }
                if let Some(btn) = state.toolbar_btns.iter().find(|b| {
                    b.enabled
                        && x >= b.rect.left
                        && x <= b.rect.right
                        && y >= b.rect.top
                        && y <= b.rect.bottom
                }) {
                    let id = btn.id;
                    state.handle_command(id);
                    return LRESULT(0);
                }
                if state.viewing_computer || state.tree.is_none() {
                    if state.cards_max_scroll > 0
                        && x >= state.cards_sb_track.left - 4
                        && x <= state.cards_sb_track.right + 4
                        && y >= state.cards_sb_track.top
                        && y <= state.cards_sb_track.bottom
                    {
                        if y >= state.cards_sb_thumb.top && y <= state.cards_sb_thumb.bottom {
                            state.cards_drag_offset = y - state.cards_sb_thumb.top;
                        } else {
                            let thumb_h = state.cards_sb_thumb.bottom - state.cards_sb_thumb.top;
                            state.cards_drag_offset = thumb_h / 2;
                            let track_h = (state.cards_sb_track.bottom - state.cards_sb_track.top).max(1);
                            let travel = (track_h - thumb_h).max(1);
                            let rel = (y - state.cards_drag_offset - state.cards_sb_track.top).clamp(0, travel);
                            state.cards_scroll_y = ((rel as f32 / travel as f32)
                                * state.cards_max_scroll as f32)
                                .round() as i32;
                            state.layout_children(rc.right - rc.left, rc.bottom - rc.top);
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                        state.dragging_cards_scroll = true;
                        SetCapture(hwnd);
                        return LRESULT(0);
                    }
                    if y >= TOP_CHROME_H + 50 {
                        if let Some(c) = state.drive_cards.iter().find(|c| {
                            x >= c.card_rc.left && x <= c.card_rc.right && y >= c.card_rc.top && y <= c.card_rc.bottom
                        }).cloned() {
                            state.selected_drive_idx = c.drive_idx;
                            state.update_toolbar_layout(rc.right - rc.left);
                            let _ = InvalidateRect(Some(hwnd), None, false);
                            if x >= c.open_rc.left && x <= c.open_rc.right && y >= c.open_rc.top && y <= c.open_rc.bottom {
                                state.handle_command(IDM_OPEN_ITEM);
                            } else if x >= c.analyze_rc.left && x <= c.analyze_rc.right && y >= c.analyze_rc.top && y <= c.analyze_rc.bottom {
                                state.handle_command(IDM_ANALYZE);
                            }
                            return LRESULT(0);
                        }
                    }
                }
                return LRESULT(0);
            }
            WM_MOUSEWHEEL => {
                if (state.viewing_computer || state.tree.is_none()) && state.cards_max_scroll > 0 {
                    let delta = ((wparam.0 >> 16) as i16) as i32;
                    let step = ((delta as f32 / 120.0) * 56.0).round() as i32;
                    let next = (state.cards_scroll_y - step).clamp(0, state.cards_max_scroll);
                    if next != state.cards_scroll_y {
                        state.cards_scroll_y = next;
                        let mut rc = RECT::default();
                        let _ = GetClientRect(hwnd, &mut rc);
                        state.layout_children(rc.right - rc.left, rc.bottom - rc.top);
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    return LRESULT(0);
                }
            }
            WM_LBUTTONDBLCLK => {
                if state.viewing_computer || state.tree.is_none() {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    if let Some(c) = state.drive_cards.iter().find(|c| {
                        x >= c.card_rc.left && x <= c.card_rc.right && y >= c.card_rc.top && y <= c.card_rc.bottom
                    }).cloned() {
                        state.selected_drive_idx = c.drive_idx;
                        let mut rc = RECT::default();
                        let _ = GetClientRect(hwnd, &mut rc);
                        state.update_toolbar_layout(rc.right - rc.left);
                        state.handle_command(IDM_OPEN_ITEM);
                        return LRESULT(0);
                    }
                }
                return LRESULT(0);
            }
            WM_RBUTTONUP => {
                if state.viewing_computer || state.tree.is_none() {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    if let Some(c) = state.drive_cards.iter().find(|c| {
                        x >= c.card_rc.left && x <= c.card_rc.right && y >= c.card_rc.top && y <= c.card_rc.bottom
                    }).cloned() {
                        state.selected_drive_idx = c.drive_idx;
                        let mut rc = RECT::default();
                        let _ = GetClientRect(hwnd, &mut rc);
                        state.update_toolbar_layout(rc.right - rc.left);
                        let _ = InvalidateRect(Some(hwnd), None, false);
                        show_context_menu(hwnd, state);
                        return LRESULT(0);
                    }
                }
                return LRESULT(0);
            }
            WM_MEASUREITEM => {
                let mis = &mut *(lparam.0 as *mut MEASUREITEMSTRUCT);
                if mis.CtlType == ODT_MENU {
                    mis.itemWidth = 255;
                    let idx = mis.itemData;
                    mis.itemHeight = if state.popup_entries.get(idx).is_some_and(|e| e.is_sep) {
                        9
                    } else {
                        26
                    };
                    return LRESULT(1);
                }
            }
            WM_DRAWITEM => {
                let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
                if dis.CtlType == ODT_MENU {
                    let idx = dis.itemData;
                    if let Some(entry) = state.popup_entries.get(idx) {
                        let pal = state.theme.palette();
                        let dark = pal.is_dark;
                        if entry.is_sep {
                            let b = CreateSolidBrush(pal.chrome_bg);
                            FillRect(dis.hDC, &dis.rcItem, b);
                            let _ = DeleteObject(b.into());
                            let sep_p = CreatePen(PS_SOLID, 1, pal.border);
                            let op = SelectObject(dis.hDC, sep_p.into());
                            let mid_y = (dis.rcItem.top + dis.rcItem.bottom) / 2;
                            let _ = MoveToEx(dis.hDC, dis.rcItem.left + 8, mid_y, None);
                            let _ = LineTo(dis.hDC, dis.rcItem.right - 8, mid_y);
                            SelectObject(dis.hDC, op);
                            let _ = DeleteObject(sep_p.into());
                            return LRESULT(1);
                        }
                        let selected = (dis.itemState.0 & ODS_SELECTED.0) != 0 && entry.enabled;
                        let bg = if selected {
                            if dark { pal.accent_hover } else { rgb(219, 234, 254) }
                        } else {
                            pal.chrome_bg
                        };
                        let fg = if !entry.enabled {
                            pal.text_muted
                        } else if selected && dark {
                            rgb(255, 255, 255)
                        } else {
                            pal.text_main
                        };
                        let b = CreateSolidBrush(bg);
                        FillRect(dis.hDC, &dis.rcItem, b);
                        let _ = DeleteObject(b.into());

                        let old_f = SelectObject(dis.hDC, state.font_regular.into());
                        SetBkMode(dis.hDC, TRANSPARENT);
                        SetTextColor(dis.hDC, fg);

                        let mut lbl_rc = RECT {
                            left: dis.rcItem.left + 12,
                            top: dis.rcItem.top,
                            right: dis.rcItem.right - 88,
                            bottom: dis.rcItem.bottom,
                        };
                        let mut wlbl = to_wide(&entry.label);
                        DrawTextW(dis.hDC, &mut wlbl, &mut lbl_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                        if !entry.shortcut.is_empty() {
                            SetTextColor(
                                dis.hDC,
                                if selected && dark {
                                    rgb(220, 230, 255)
                                } else if dark {
                                    rgb(148, 163, 184)
                                } else {
                                    rgb(100, 116, 139)
                                },
                            );
                            let mut sc_rc = RECT {
                                left: dis.rcItem.right - 84,
                                top: dis.rcItem.top,
                                right: dis.rcItem.right - 10,
                                bottom: dis.rcItem.bottom,
                            };
                            let mut wsc = to_wide(entry.shortcut);
                            DrawTextW(
                                dis.hDC,
                                &mut wsc,
                                &mut sc_rc,
                                windows::Win32::Graphics::Gdi::DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
                            );
                        }
                        SelectObject(dis.hDC, old_f);
                        return LRESULT(1);
                    }
                }
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                if state.dragging_split || state.dragging_cards_scroll {
                    state.dragging_split = false;
                    state.dragging_cards_scroll = false;
                    let _ = ReleaseCapture();
                }
                return LRESULT(0);
            }
            WM_NOTIFY => {
                let nm = &*(lparam.0 as *const NMHDR);
                if nm.hwndFrom == state.tree_hwnd {
                    if nm.code == TVN_SELCHANGEDW {
                        if state.suppress_tree_sel {
                            return LRESULT(0);
                        }
                        let nmtv = &*(lparam.0 as *const NMTREEVIEWW);
                        let tag_idx = nmtv.itemNew.lParam.0 as usize;
                        if let Some(tag) = state.tree_tags.get(tag_idx).cloned() {
                            match tag {
                                TreeItemTag::Computer => {
                                    state.viewing_computer = true;
                                    state.custom_path = None;
                                }
                                TreeItemTag::Drive(d_idx) => {
                                    state.selected_drive_idx = d_idx;
                                    state.custom_path = None;
                                    if let Some(d) = state.drives.get(d_idx) {
                                        if let Some(t) = &state.tree {
                                            if t.root_path == d.mount_point {
                                                state.viewing_computer = false;
                                                state.current_dir = t.root;
                                                state.selected_node = Some(t.root);
                                            } else {
                                                state.viewing_computer = true;
                                            }
                                        } else {
                                            state.viewing_computer = true;
                                        }
                                    }
                                }
                                TreeItemTag::Node(nid) => {
                                    state.viewing_computer = false;
                                    state.current_dir = nid;
                                    state.selected_node = Some(nid);
                                }
                            }
                            let mut rc = RECT::default();
                            let _ = GetClientRect(hwnd, &mut rc);
                            state.update_toolbar_layout(rc.right - rc.left);
                            state.populate_list();
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    } else if nm.code == TVN_ITEMEXPANDINGW {
                        // Lazy-handled during populate_tree
                    } else if nm.code == NM_RCLICK {
                        show_context_menu(hwnd, state);
                    }
                } else if nm.hwndFrom == state.header_hwnd && nm.code == NM_CUSTOMDRAW && state.dark_mode {
                    let cd = &mut *(lparam.0 as *mut NMCUSTOMDRAW);
                    match cd.dwDrawStage {
                        CDDS_PREPAINT => return LRESULT(CDRF_NOTIFYITEMDRAW as isize),
                        CDDS_ITEMPREPAINT => {
                            let pal = state.theme.palette();
                            let bg_b = CreateSolidBrush(pal.chrome_bg);
                            FillRect(cd.hdc, &cd.rc, bg_b);
                            let _ = DeleteObject(bg_b.into());

                            let div_p = CreatePen(PS_SOLID, 1, pal.border);
                            let op = SelectObject(cd.hdc, div_p.into());
                            let _ = MoveToEx(cd.hdc, cd.rc.right - 1, cd.rc.top + 3, None);
                            let _ = LineTo(cd.hdc, cd.rc.right - 1, cd.rc.bottom - 3);
                            let _ = MoveToEx(cd.hdc, cd.rc.left, cd.rc.bottom - 1, None);
                            let _ = LineTo(cd.hdc, cd.rc.right, cd.rc.bottom - 1);
                            SelectObject(cd.hdc, op);
                            let _ = DeleteObject(div_p.into());

                            let col_idx = cd.dwItemSpec;
                            let title = if state.is_computer_list {
                                match col_idx {
                                    0 => "Name",
                                    1 => "Total Size",
                                    2 => "Free Size",
                                    3 => "Percentage",
                                    4 => "Status",
                                    _ => "",
                                }
                            } else {
                                match col_idx {
                                    0 => "Name",
                                    1 => "Size",
                                    2 => "Percentage",
                                    3 => "Files",
                                    4 => "Folders",
                                    _ => "",
                                }
                            };
                            let old_f = SelectObject(cd.hdc, state.font_small.into());
                            SetBkMode(cd.hdc, TRANSPARENT);
                            SetTextColor(cd.hdc, rgb(230, 237, 243));
                            let mut txt_rc = RECT {
                                left: cd.rc.left + 8,
                                top: cd.rc.top,
                                right: cd.rc.right - 8,
                                bottom: cd.rc.bottom,
                            };
                            let mut wtxt = to_wide(title);
                            DrawTextW(
                                cd.hdc,
                                &mut wtxt,
                                &mut txt_rc,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                            );
                            SelectObject(cd.hdc, old_f);
                            return LRESULT(CDRF_SKIPDEFAULT as isize);
                        }
                        _ => {}
                    }
                } else if nm.hwndFrom == state.list_hwnd {
                    if nm.code == LVN_GETDISPINFOW {
                        let nmlvdi = &mut *(lparam.0 as *mut NMLVDISPINFOW);
                        let row = nmlvdi.item.iItem as usize;
                        if (nmlvdi.item.mask & LVIF_IMAGE).0 != 0 {
                            nmlvdi.item.iImage = state.cached_icon_for_row(row);
                        }
                        if (nmlvdi.item.mask & LVIF_TEXT).0 != 0 && !nmlvdi.item.pszText.is_null() {
                            let text = state.disp_text_for_cell(row, nmlvdi.item.iSubItem);
                            let wide = to_wide(&text);
                            let max_chars = (nmlvdi.item.cchTextMax as usize).max(1);
                            let copy_len = wide.len().min(max_chars);
                            std::ptr::copy_nonoverlapping(
                                wide.as_ptr(),
                                nmlvdi.item.pszText.0,
                                copy_len,
                            );
                            *nmlvdi.item.pszText.0.add(copy_len - 1) = 0;
                        }
                        return LRESULT(0);
                    } else if nm.code == NM_CUSTOMDRAW {
                        let cd = &mut *(lparam.0 as *mut NMLVCUSTOMDRAW);
                        match cd.nmcd.dwDrawStage {
                            CDDS_PREPAINT => return LRESULT(CDRF_NOTIFYITEMDRAW as isize),
                            CDDS_ITEMPREPAINT => return LRESULT(CDRF_NOTIFYSUBITEMDRAW as isize),
                            s if s == NMCUSTOMDRAW_DRAW_STAGE(CDDS_ITEMPREPAINT.0 | CDDS_SUBITEM.0) => {
                                let row = cd.nmcd.dwItemSpec;
                                let col = cd.iSubItem;
                                let pct_col = if state.is_computer_list { 3 } else { 2 };
                                if col == pct_col {
                                    if let Some(&frac) = state.list_pcts.get(row) {
                                        draw_listview_progress_cell(
                                            cd.nmcd.hdc,
                                            &cd.nmcd.rc,
                                            frac,
                                            state.theme.palette(),
                                            state.font_small,
                                        );
                                        return LRESULT(CDRF_SKIPDEFAULT as isize);
                                    }
                                } else if state.is_computer_list && col == 4 {
                                    if let Some(&st) = state.list_statuses.get(row) {
                                        cd.clrText = match st {
                                            2 => rgb(59, 130, 246),
                                            1 => rgb(22, 163, 74),
                                            _ => if state.dark_mode { rgb(148, 163, 184) } else { rgb(100, 116, 139) },
                                        };
                                        return LRESULT(CDRF_NEWFONT as isize);
                                    }
                                }
                                return LRESULT(CDRF_DODEFAULT as isize);
                            }
                            _ => {}
                        }
                    } else if nm.code == NM_CLICK {
                        let sel = SendMessageW(
                            state.list_hwnd,
                            LVM_GETNEXTITEM,
                            Some(WPARAM(usize::MAX)),
                            Some(LPARAM(LVNI_SELECTED as isize)),
                        )
                        .0;
                        if sel >= 0 {
                            if let Some(tag) = state.list_tags.get(sel as usize).cloned() {
                                match tag {
                                    ListItemTag::Drive(d_idx) => {
                                        state.selected_drive_idx = d_idx;
                                        state.custom_path = None;
                                    }
                                    ListItemTag::Node(nid) => {
                                        state.selected_node = Some(nid);
                                    }
                                }
                                let mut rc = RECT::default();
                                let _ = GetClientRect(hwnd, &mut rc);
                                state.update_toolbar_layout(rc.right - rc.left);
                                let _ = InvalidateRect(Some(hwnd), None, false);
                            }
                        }
                    } else if nm.code == NM_RCLICK {
                        let sel = SendMessageW(
                            state.list_hwnd,
                            LVM_GETNEXTITEM,
                            Some(WPARAM(usize::MAX)),
                            Some(LPARAM(LVNI_SELECTED as isize)),
                        )
                        .0;
                        if sel >= 0 {
                            if let Some(tag) = state.list_tags.get(sel as usize).cloned() {
                                match tag {
                                    ListItemTag::Drive(d_idx) => {
                                        state.selected_drive_idx = d_idx;
                                        state.custom_path = None;
                                    }
                                    ListItemTag::Node(nid) => {
                                        state.selected_node = Some(nid);
                                    }
                                }
                            }
                        }
                        show_context_menu(hwnd, state);
                    } else if nm.code == NM_DBLCLK {
                        let sel = SendMessageW(
                            state.list_hwnd,
                            LVM_GETNEXTITEM,
                            Some(WPARAM(usize::MAX)),
                            Some(LPARAM(LVNI_SELECTED as isize)),
                        )
                        .0;
                        if sel >= 0 {
                            if let Some(tag) = state.list_tags.get(sel as usize).cloned() {
                                match tag {
                                    ListItemTag::Drive(d_idx) => {
                                        state.selected_drive_idx = d_idx;
                                        state.custom_path = None;
                                        if let Some(d) = state.drives.get(d_idx) {
                                            let already = state
                                                .tree
                                                .as_ref()
                                                .is_some_and(|t| t.root_path == d.mount_point);
                                            if already {
                                                state.viewing_computer = false;
                                                if let Some(t) = &state.tree {
                                                    state.current_dir = t.root;
                                                    state.selected_node = Some(t.root);
                                                }
                                                state.populate_tree();
                                                state.populate_list();
                                            } else {
                                                state.start_scan(d.mount_point.clone());
                                            }
                                        }
                                    }
                                    ListItemTag::Node(nid) => {
                                        if let Some(tree) = &state.tree {
                                            if tree.node(nid).is_dir {
                                                state.current_dir = nid;
                                                state.selected_node = Some(nid);
                                                state.populate_tree();
                                                state.populate_list();
                                                let _ = InvalidateRect(Some(hwnd), None, false);
                                            } else {
                                                let p = tree.full_path(nid);
                                                let verb = to_wide("open");
                                                let file = to_wide(&p.to_string_lossy());
                                                ShellExecuteW(
                                                    Some(hwnd),
                                                    PCWSTR(verb.as_ptr()),
                                                    PCWSTR(file.as_ptr()),
                                                    PCWSTR::null(),
                                                    PCWSTR::null(),
                                                    SW_SHOW,
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if nm.code == windows::Win32::UI::Controls::LVN_COLUMNCLICK {
                        let nmlv = &*(lparam.0 as *const NMLISTVIEW);
                        if !state.is_computer_list {
                            let clicked = match nmlv.iSubItem {
                                0 => ListSortCol::Name,
                                _ => ListSortCol::Size,
                            };
                            if state.list_sort_col == clicked {
                                state.list_sort_desc = !state.list_sort_desc;
                            } else {
                                state.list_sort_col = clicked;
                                state.list_sort_desc = clicked != ListSortCol::Name;
                            }
                            state.populate_list();
                        }
                    }
                }
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                paint_chrome(hdc, &rc, state);
                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
            WM_DESTROY => {
                if let Some(shwnd) = state.scan_popup_hwnd.take() {
                    let _ = DestroyWindow(shwnd);
                }
                for icon in state.drive_icons.drain(..) {
                    if !icon.is_invalid() {
                        let _ = DestroyIcon(icon);
                    }
                }
                if let Some(b) = state.menu_brush.take() {
                    let _ = DeleteObject(b.into());
                }
                let _ = DeleteObject(state.font_regular.into());
                let _ = DeleteObject(state.font_bold.into());
                let _ = DeleteObject(state.font_small.into());
                drop(Box::from_raw(ptr));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }

        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}


unsafe fn draw_listview_progress_cell(
    hdc: HDC,
    rc: &RECT,
    frac: f32,
    pal: ThemePalette,
    font: HFONT,
) {
    unsafe {
        let cell_bg = CreateSolidBrush(pal.surface_bg);
        FillRect(hdc, rc, cell_bg);
        let _ = DeleteObject(cell_bg.into());

        let bar_rc = RECT {
            left: rc.left + 8,
            top: rc.top + 6,
            right: (rc.right - 46).max(rc.left + 24),
            bottom: rc.bottom - 6,
        };
        let track_brush = CreateSolidBrush(pal.track_bg);
        let border_pen = CreatePen(PS_SOLID, 1, pal.border);
        let old_b = SelectObject(hdc, track_brush.into());
        let old_p = SelectObject(hdc, border_pen.into());
        let _ = RoundRect(hdc, bar_rc.left, bar_rc.top, bar_rc.right, bar_rc.bottom, 6, 6);
        SelectObject(hdc, old_b);
        SelectObject(hdc, old_p);
        let _ = DeleteObject(track_brush.into());
        let _ = DeleteObject(border_pen.into());

        let fill_w = (((bar_rc.right - bar_rc.left - 2) as f32) * frac.clamp(0.0, 1.0)) as i32;
        if fill_w > 0 {
            let fill_color = if frac > 0.90 {
                rgb(239, 68, 68)
            } else if frac > 0.75 {
                rgb(245, 158, 11)
            } else {
                pal.good
            };
            let fill_brush = CreateSolidBrush(fill_color);
            let fill_pen = CreatePen(PS_SOLID, 1, fill_color);
            let ob = SelectObject(hdc, fill_brush.into());
            let op = SelectObject(hdc, fill_pen.into());
            let _ = RoundRect(
                hdc,
                bar_rc.left + 1,
                bar_rc.top + 1,
                (bar_rc.left + 1 + fill_w).max(bar_rc.left + 6),
                bar_rc.bottom - 1,
                5,
                5,
            );
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            let _ = DeleteObject(fill_brush.into());
            let _ = DeleteObject(fill_pen.into());
        }

        let old_f = SelectObject(hdc, font.into());
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, pal.text_muted);
        let mut txt_rc = RECT {
            left: bar_rc.right + 6,
            top: rc.top,
            right: rc.right - 4,
            bottom: rc.bottom,
        };
        let mut txt = to_wide(&format!("{:.0}%", frac * 100.0));
        DrawTextW(hdc, &mut txt, &mut txt_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        SelectObject(hdc, old_f);
    }
}

unsafe fn paint_chrome(hdc: HDC, rc: &RECT, state: &AppState) {
    unsafe {
        let pal = state.theme.palette();
        let dark = pal.is_dark;
        let chrome_bg = pal.chrome_bg;
        let menu_bg = pal.menu_bg;
        let sep_color = pal.border;
        let text_main = pal.text_main;
        let text_muted = pal.text_muted;

        let mb_brush = CreateSolidBrush(menu_bg);
        let mb_rc = RECT { left: 0, top: 0, right: rc.right, bottom: MENUBAR_H };
        FillRect(hdc, &mb_rc, mb_brush);
        let _ = DeleteObject(mb_brush.into());

        let bg_brush = CreateSolidBrush(chrome_bg);
        let top_rc = RECT { left: 0, top: MENUBAR_H, right: rc.right, bottom: TOP_CHROME_H };
        FillRect(hdc, &top_rc, bg_brush);
        let bot_rc = RECT { left: 0, top: (rc.bottom - STATUS_H).max(0), right: rc.right, bottom: rc.bottom };
        FillRect(hdc, &bot_rc, bg_brush);
        let split_rc = RECT {
            left: state.split_x,
            top: TOP_CHROME_H,
            right: state.split_x + SPLITTER_W,
            bottom: (rc.bottom - STATUS_H).max(TOP_CHROME_H),
        };
        FillRect(hdc, &split_rc, bg_brush);
        let _ = DeleteObject(bg_brush.into());

        // Hairline separators + subtle splitter grip dots
        let pen = CreatePen(PS_SOLID, 1, sep_color);
        let old_p = SelectObject(hdc, pen.into());
        let _ = MoveToEx(hdc, 0, MENUBAR_H - 1, None);
        let _ = LineTo(hdc, rc.right, MENUBAR_H - 1);
        let _ = MoveToEx(hdc, 0, TOP_CHROME_H - 1, None);
        let _ = LineTo(hdc, rc.right, TOP_CHROME_H - 1);
        let _ = MoveToEx(hdc, 0, (rc.bottom - STATUS_H).max(0), None);
        let _ = LineTo(hdc, rc.right, (rc.bottom - STATUS_H).max(0));
        let _ = MoveToEx(hdc, state.split_x, TOP_CHROME_H, None);
        let _ = LineTo(hdc, state.split_x, (rc.bottom - STATUS_H).max(TOP_CHROME_H));
        let _ = MoveToEx(hdc, state.split_x + SPLITTER_W - 1, TOP_CHROME_H, None);
        let _ = LineTo(hdc, state.split_x + SPLITTER_W - 1, (rc.bottom - STATUS_H).max(TOP_CHROME_H));
        SelectObject(hdc, old_p);
        let _ = DeleteObject(pen.into());

        SetBkMode(hdc, TRANSPARENT);

        // Draw Custom Menu Bar items (File, Edit, View, Help)
        let old_mf = SelectObject(hdc, state.font_regular.into());
        for m in &state.menubar_items {
            if state.hovered_menu == Some(m.idx) {
                let hb = CreateSolidBrush(if dark { rgb(34, 42, 56) } else { rgb(226, 232, 240) });
                let hp = CreatePen(PS_SOLID, 1, sep_color);
                let ob = SelectObject(hdc, hb.into());
                let op = SelectObject(hdc, hp.into());
                let _ = RoundRect(hdc, m.rect.left, m.rect.top, m.rect.right, m.rect.bottom, 6, 6);
                SelectObject(hdc, ob);
                SelectObject(hdc, op);
                let _ = DeleteObject(hb.into());
                let _ = DeleteObject(hp.into());
            }
            SetTextColor(hdc, text_main);
            let mut wlbl = to_wide(m.label);
            let mut mrc = m.rect;
            DrawTextW(hdc, &mut wlbl, &mut mrc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
        SelectObject(hdc, old_mf);

        // Draw Modern Pill Toolbar Buttons with Keycap Shortcut Badges
        for btn in &state.toolbar_btns {
            let is_hov = state.hovered_btn == Some(btn.id);
            let fill = if btn.primary && btn.enabled {
                if state.scanning {
                    rgb(220, 38, 38)
                } else if is_hov {
                    pal.accent_hover
                } else {
                    pal.accent
                }
            } else if is_hov && btn.enabled {
                pal.btn_hover
            } else {
                pal.btn_bg
            };
            let stroke = if btn.primary && btn.enabled {
                fill
            } else if is_hov && btn.enabled {
                pal.accent
            } else {
                sep_color
            };

            let b_brush = CreateSolidBrush(fill);
            let b_pen = CreatePen(PS_SOLID, 1, stroke);
            let ob = SelectObject(hdc, b_brush.into());
            let op = SelectObject(hdc, b_pen.into());
            let _ = RoundRect(hdc, btn.rect.left, btn.rect.top, btn.rect.right, btn.rect.bottom, 8, 8);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            let _ = DeleteObject(b_brush.into());
            let _ = DeleteObject(b_pen.into());

            if !btn.shortcut.is_empty() {
                // Mini Keycap Badge
                let badge_rc = RECT {
                    left: btn.rect.left + 7,
                    top: btn.rect.top + 6,
                    right: btn.rect.left + 25,
                    bottom: btn.rect.bottom - 6,
                };
                let badge_fill = if btn.primary && btn.enabled {
                    if state.scanning { rgb(185, 28, 28) } else { pal.accent_dark }
                } else {
                    pal.track_bg
                };
                let bb = CreateSolidBrush(badge_fill);
                let bp = CreatePen(PS_SOLID, 1, badge_fill);
                let ob2 = SelectObject(hdc, bb.into());
                let op2 = SelectObject(hdc, bp.into());
                let _ = RoundRect(hdc, badge_rc.left, badge_rc.top, badge_rc.right, badge_rc.bottom, 5, 5);
                SelectObject(hdc, ob2);
                SelectObject(hdc, op2);
                let _ = DeleteObject(bb.into());
                let _ = DeleteObject(bp.into());

                let old_sf = SelectObject(hdc, state.font_small.into());
                SetTextColor(
                    hdc,
                    if btn.primary && btn.enabled {
                        rgb(255, 255, 255)
                    } else if btn.enabled {
                        if dark { rgb(96, 165, 250) } else { rgb(37, 99, 235) }
                    } else {
                        text_muted
                    },
                );
                let mut wsc = to_wide(btn.shortcut);
                let mut brc = badge_rc;
                DrawTextW(hdc, &mut wsc, &mut brc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                SelectObject(hdc, old_sf);

                let old_f = SelectObject(hdc, state.font_regular.into());
                SetTextColor(
                    hdc,
                    if btn.primary && btn.enabled {
                        rgb(255, 255, 255)
                    } else if btn.enabled {
                        text_main
                    } else {
                        text_muted
                    },
                );
                let mut wtxt = to_wide(btn.label);
                let mut trc = RECT {
                    left: badge_rc.right + 6,
                    top: btn.rect.top,
                    right: btn.rect.right - 6,
                    bottom: btn.rect.bottom,
                };
                DrawTextW(hdc, &mut wtxt, &mut trc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                SelectObject(hdc, old_f);
            } else {
                let old_f = SelectObject(hdc, state.font_regular.into());
                SetTextColor(hdc, if btn.enabled { text_main } else { text_muted });
                let mut wtxt = to_wide(btn.label);
                let mut trc = btn.rect;
                DrawTextW(hdc, &mut wtxt, &mut trc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                SelectObject(hdc, old_f);
            }
        }

        // Storage Round Chart panel on the right side
        let body_top = TOP_CHROME_H;
        let show_chart = state.show_chart && rc.right > state.split_x + SPLITTER_W + 260 + CHART_W;
        let chart_w = if show_chart { CHART_W } else { 0 };

        if state.viewing_computer || state.tree.is_none() {
            let cards_rc = RECT {
                left: state.split_x + SPLITTER_W,
                top: body_top,
                right: (rc.right - chart_w).max(state.split_x + SPLITTER_W + 100),
                bottom: (rc.bottom - STATUS_H).max(body_top),
            };
            paint_drive_cards(hdc, &cards_rc, state);
        }

        if show_chart {
            let chart_rc = RECT {
                left: rc.right - CHART_W,
                top: body_top,
                right: rc.right,
                bottom: (rc.bottom - STATUS_H).max(body_top),
            };
            paint_chart_panel(hdc, &chart_rc, state);
        }

        // Draw Bottom Summary Bar (matching screenshot)
        let st_top = (rc.bottom - STATUS_H).max(0);
        let (title, total_sz, free_sz, used_sz, files_cnt, folders_cnt) = if !state.viewing_computer {
            if let Some(tree) = &state.tree {
                let nid = state.selected_node.unwrap_or(state.current_dir);
                let n = tree.node(nid);
                let lbl = if nid == tree.root {
                    tree.root_path.to_string_lossy().into_owned()
                } else {
                    n.name.clone()
                };
                if let Some(d) = state.drives.get(state.selected_drive_idx) {
                    if nid == tree.root && state.custom_path.is_none() {
                        (d.display_title(), d.total_bytes, d.available_bytes, d.used_bytes, n.file_count, n.dir_count)
                    } else {
                        (lbl, n.size, d.available_bytes, n.size, n.file_count, n.dir_count)
                    }
                } else {
                    (lbl, n.size, 0, n.size, n.file_count, n.dir_count)
                }
            } else {
                ("This PC".to_string(), 0, 0, 0, 0, 0)
            }
        } else {
            let total: u64 = state.drives.iter().map(|d| d.total_bytes).sum();
            let free: u64 = state.drives.iter().map(|d| d.available_bytes).sum();
            let used = total.saturating_sub(free);
            let files = state.tree.as_ref().map(|t| t.root_node().file_count).unwrap_or(0);
            let dirs = state.tree.as_ref().map(|t| t.root_node().dir_count).unwrap_or(0);
            ("This PC".to_string(), total, free, used, files, dirs)
        };

        let used_frac = if total_sz > 0 {
            (used_sz as f32 / total_sz as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // Left: Target title
        let old_f = SelectObject(hdc, state.font_bold.into());
        SetTextColor(hdc, text_main);
        let mut left_rc = RECT {
            left: 14,
            top: st_top + 6,
            right: 220,
            bottom: rc.bottom - 6,
        };
        let mut wtitle = to_wide(&title);
        DrawTextW(
            hdc,
            &mut wtitle,
            &mut left_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        SelectObject(hdc, old_f);

        // Middle: Used space bar + Total size + Free size
        let mid_x = 240;
        let old_sf = SelectObject(hdc, state.font_small.into());

        SetTextColor(hdc, rgb(22, 163, 74));
        let mut used_lbl = to_wide("Used space:");
        let mut ul_rc = RECT { left: mid_x, top: st_top + 6, right: mid_x + 76, bottom: st_top + 24 };
        DrawTextW(hdc, &mut used_lbl, &mut ul_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

        let bar_rc = RECT { left: mid_x + 78, top: st_top + 8, right: mid_x + 190, bottom: st_top + 22 };
        let tr_b = CreateSolidBrush(if dark { rgb(45, 52, 62) } else { rgb(226, 232, 240) });
        FillRect(hdc, &bar_rc, tr_b);
        let _ = DeleteObject(tr_b.into());
        let fw = (((bar_rc.right - bar_rc.left) as f32) * used_frac) as i32;
        if fw > 0 {
            let fb = CreateSolidBrush(rgb(34, 197, 94));
            let fr = RECT { left: bar_rc.left, top: bar_rc.top, right: bar_rc.left + fw, bottom: bar_rc.bottom };
            FillRect(hdc, &fr, fb);
            let _ = DeleteObject(fb.into());
        }
        SetTextColor(hdc, text_main);
        let mut pct_w = to_wide(&format!("{:.0}%", used_frac * 100.0));
        let mut prc = RECT { left: bar_rc.right + 6, top: st_top + 6, right: bar_rc.right + 46, bottom: st_top + 24 };
        DrawTextW(hdc, &mut pct_w, &mut prc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

        SetTextColor(hdc, rgb(22, 163, 74));
        let mut tot_w = to_wide(&format!("Total size: {}   ·   Free size: {}", format_bytes(total_sz), format_bytes(free_sz)));
        let mut tr_rc = RECT { left: mid_x, top: st_top + 26, right: mid_x + 280, bottom: rc.bottom - 4 };
        DrawTextW(hdc, &mut tot_w, &mut tr_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

        // Right: Total contents (Files / Folders)
        let right_x = (rc.right - 210).max(mid_x + 290);
        SetTextColor(hdc, text_main);
        let mut tc_w = to_wide("Total contents");
        let mut tc_rc = RECT { left: right_x, top: st_top + 6, right: rc.right - 12, bottom: st_top + 24 };
        DrawTextW(hdc, &mut tc_w, &mut tc_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

        SetTextColor(hdc, text_muted);
        let mut ff_w = to_wide(&format!("Files: {}   ·   Folders: {}", format_count(files_cnt), format_count(folders_cnt)));
        let mut ff_rc = RECT { left: right_x, top: st_top + 26, right: rc.right - 12, bottom: rc.bottom - 4 };
        DrawTextW(hdc, &mut ff_w, &mut ff_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        SelectObject(hdc, old_sf);
    }
}

unsafe fn paint_drive_cards(hdc: HDC, rc: &RECT, state: &AppState) {
    unsafe {
        let pal = state.theme.palette();
        let bg_brush = CreateSolidBrush(pal.chrome_bg);
        FillRect(hdc, rc, bg_brush);
        let _ = DeleteObject(bg_brush.into());

        SetBkMode(hdc, TRANSPARENT);
        let total_cap: u64 = state.drives.iter().map(|d| d.total_bytes).sum();
        let total_free: u64 = state.drives.iter().map(|d| d.available_bytes).sum();

        let old_f = SelectObject(hdc, state.font_bold.into());
        SetTextColor(hdc, pal.text_main);
        let mut hdr_w = to_wide("Drives & Storage");
        let mut hdr_rc = RECT {
            left: rc.left + 18,
            top: rc.top + 10,
            right: rc.right - 18,
            bottom: rc.top + 32,
        };
        DrawTextW(
            hdc,
            &mut hdr_w,
            &mut hdr_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | windows::Win32::Graphics::Gdi::DT_NOPREFIX,
        );

        SelectObject(hdc, state.font_small.into());
        SetTextColor(hdc, pal.text_muted);
        let mut sub_w = to_wide(&format!(
            "{} drives · {} total · {} available",
            state.drives.len(),
            format_bytes(total_cap),
            format_bytes(total_free)
        ));
        let mut sub_rc = RECT {
            left: rc.left + 18,
            top: rc.top + 30,
            right: rc.right - 18,
            bottom: rc.top + 46,
        };
        DrawTextW(hdc, &mut sub_w, &mut sub_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

        let saved = SaveDC(hdc);
        IntersectClipRect(hdc, rc.left, rc.top + 50, rc.right, rc.bottom);

        for hit in &state.drive_cards {
            let Some(d) = state.drives.get(hit.drive_idx) else {
                continue;
            };
            let r = hit.card_rc;
            if r.bottom <= rc.top + 50 || r.top >= rc.bottom {
                continue;
            }
            let is_sel = state.selected_drive_idx == hit.drive_idx;
            let is_hov = state.hovered_card == Some(hit.drive_idx);
            let card_bg = if is_sel {
                pal.btn_hover
            } else if is_hov {
                pal.btn_bg
            } else {
                pal.surface_bg
            };
            let border_col = if is_sel {
                pal.accent
            } else if is_hov {
                pal.accent_hover
            } else {
                pal.border
            };

            let cb = CreateSolidBrush(card_bg);
            let cp = CreatePen(PS_SOLID, if is_sel { 2 } else { 1 }, border_col);
            let ob = SelectObject(hdc, cb.into());
            let op = SelectObject(hdc, cp.into());
            let _ = RoundRect(hdc, r.left, r.top, r.right, r.bottom, 12, 12);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            let _ = DeleteObject(cb.into());
            let _ = DeleteObject(cp.into());

            let is_analyzing = state.scanning
                && state.scan_target_label == d.mount_point.to_string_lossy();
            let is_analyzed = state
                .tree
                .as_ref()
                .is_some_and(|t| t.root_path == d.mount_point)
                || state.analyzed_roots.contains(&d.mount_point);

            // Drive icon (native 32x32 shell icon, fallback to letter badge)
            let badge_rc = RECT {
                left: r.left + 14,
                top: r.top + 12,
                right: r.left + 46,
                bottom: r.top + 44,
            };
            let hicon = state
                .drive_icons
                .get(hit.drive_idx)
                .copied()
                .unwrap_or_default();
            if !hicon.is_invalid() {
                let _ = DrawIconEx(
                    hdc,
                    badge_rc.left,
                    badge_rc.top,
                    hicon,
                    32,
                    32,
                    0,
                    None,
                    DI_NORMAL,
                );
            } else {
                let badge_col = if is_analyzed { pal.good } else { pal.accent };
                let bb = CreateSolidBrush(badge_col);
                let bp = CreatePen(PS_SOLID, 1, badge_col);
                let ob2 = SelectObject(hdc, bb.into());
                let op2 = SelectObject(hdc, bp.into());
                let _ = RoundRect(hdc, badge_rc.left, badge_rc.top, badge_rc.right, badge_rc.bottom, 8, 8);
                SelectObject(hdc, ob2);
                SelectObject(hdc, op2);
                let _ = DeleteObject(bb.into());
                let _ = DeleteObject(bp.into());

                let letter = d
                    .mount_point
                    .to_string_lossy()
                    .chars()
                    .take(2)
                    .collect::<String>();
                SelectObject(hdc, state.font_bold.into());
                SetTextColor(hdc, rgb(255, 255, 255));
                let mut let_w = to_wide(&letter);
                let mut let_rc = badge_rc;
                DrawTextW(hdc, &mut let_w, &mut let_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }

            // Status pill on second row right
            let status_txt = if is_analyzing {
                "Analyzing..."
            } else if is_analyzed {
                "Analyzed"
            } else {
                "Not analyzed"
            };
            let pill_w = if is_analyzing || is_analyzed { 76 } else { 86 };
            let pill_rc = RECT {
                left: r.right - 14 - pill_w,
                top: r.top + 31,
                right: r.right - 14,
                bottom: r.top + 49,
            };
            let pill_bg = if is_analyzing {
                pal.accent
            } else if is_analyzed {
                pal.good
            } else {
                pal.track_bg
            };
            let pb = CreateSolidBrush(pill_bg);
            let pp = CreatePen(PS_SOLID, 1, pill_bg);
            let ob3 = SelectObject(hdc, pb.into());
            let op3 = SelectObject(hdc, pp.into());
            let _ = RoundRect(hdc, pill_rc.left, pill_rc.top, pill_rc.right, pill_rc.bottom, 10, 10);
            SelectObject(hdc, ob3);
            SelectObject(hdc, op3);
            let _ = DeleteObject(pb.into());
            let _ = DeleteObject(pp.into());

            SelectObject(hdc, state.font_small.into());
            SetTextColor(
                hdc,
                if is_analyzing || is_analyzed {
                    rgb(255, 255, 255)
                } else {
                    pal.text_muted
                },
            );
            let mut st_w = to_wide(status_txt);
            let mut st_rc = pill_rc;
            DrawTextW(hdc, &mut st_w, &mut st_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

            // Drive title (full width) & type subtitle
            SelectObject(hdc, state.font_bold.into());
            SetTextColor(hdc, pal.text_main);
            let mut title_w = to_wide(&d.display_title());
            let mut title_rc = RECT {
                left: badge_rc.right + 10,
                top: r.top + 11,
                right: r.right - 14,
                bottom: r.top + 30,
            };
            DrawTextW(hdc, &mut title_w, &mut title_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

            SelectObject(hdc, state.font_small.into());
            SetTextColor(hdc, pal.text_muted);
            let fs_label = if d.file_system.is_empty() {
                d.kind_label.clone()
            } else {
                format!("{} · {}", d.kind_label, d.file_system)
            };
            let mut fs_w = to_wide(&fs_label);
            let mut fs_rc = RECT {
                left: badge_rc.right + 10,
                top: r.top + 31,
                right: pill_rc.left - 8,
                bottom: r.top + 49,
            };
            DrawTextW(hdc, &mut fs_w, &mut fs_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

            // Usage progress bar + percentage
            let bar_top = r.top + 58;
            let bar_bot = bar_top + 9;
            let bar_left = r.left + 14;
            let bar_right = r.right - 54;
            let frac = d.usage_fraction().clamp(0.0, 1.0);
            let tb = CreateSolidBrush(pal.track_bg);
            let tp = CreatePen(PS_SOLID, 1, pal.track_bg);
            let ob4 = SelectObject(hdc, tb.into());
            let op4 = SelectObject(hdc, tp.into());
            let _ = RoundRect(hdc, bar_left, bar_top, bar_right, bar_bot, 5, 5);
            SelectObject(hdc, ob4);
            SelectObject(hdc, op4);
            let _ = DeleteObject(tb.into());
            let _ = DeleteObject(tp.into());

            let fill_w = (((bar_right - bar_left) as f32) * frac).round() as i32;
            if fill_w > 4 {
                let fill_col = if frac >= 0.85 {
                    rgb(239, 68, 68)
                } else if frac >= 0.65 {
                    pal.accent
                } else {
                    pal.good
                };
                let fb = CreateSolidBrush(fill_col);
                let fp = CreatePen(PS_SOLID, 1, fill_col);
                let ob5 = SelectObject(hdc, fb.into());
                let op5 = SelectObject(hdc, fp.into());
                let _ = RoundRect(hdc, bar_left, bar_top, (bar_left + fill_w).min(bar_right), bar_bot, 5, 5);
                SelectObject(hdc, ob5);
                SelectObject(hdc, op5);
                let _ = DeleteObject(fb.into());
                let _ = DeleteObject(fp.into());
            }

            SetTextColor(hdc, pal.text_main);
            let mut pct_w = to_wide(&format!("{:.0}%", frac * 100.0));
            let mut pct_rc = RECT {
                left: bar_right + 6,
                top: bar_top - 4,
                right: r.right - 14,
                bottom: bar_bot + 4,
            };
            DrawTextW(
                hdc,
                &mut pct_w,
                &mut pct_rc,
                windows::Win32::Graphics::Gdi::DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
            );

            // Free / total text (full width below progress bar)
            SetTextColor(hdc, pal.text_main);
            let mut free_w = to_wide(&format!(
                "{} free of {}",
                format_bytes(d.available_bytes),
                format_bytes(d.total_bytes)
            ));
            let mut free_rc = RECT {
                left: r.left + 14,
                top: bar_bot + 7,
                right: r.right - 14,
                bottom: bar_bot + 25,
            };
            DrawTextW(hdc, &mut free_w, &mut free_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

            // Open & Analyze buttons
            let open_hov = state.hovered_card_btn == Some((hit.drive_idx, 1));
            let obg = if open_hov { pal.btn_hover } else { pal.btn_bg };
            let ob_br = CreateSolidBrush(obg);
            let ob_pn = CreatePen(PS_SOLID, 1, if open_hov { pal.accent } else { pal.border });
            let oob = SelectObject(hdc, ob_br.into());
            let oop = SelectObject(hdc, ob_pn.into());
            let _ = RoundRect(hdc, hit.open_rc.left, hit.open_rc.top, hit.open_rc.right, hit.open_rc.bottom, 7, 7);
            SelectObject(hdc, oob);
            SelectObject(hdc, oop);
            let _ = DeleteObject(ob_br.into());
            let _ = DeleteObject(ob_pn.into());

            SetTextColor(hdc, pal.text_main);
            let mut open_w = to_wide("Open");
            let mut open_rc = hit.open_rc;
            DrawTextW(hdc, &mut open_w, &mut open_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

            let an_hov = state.hovered_card_btn == Some((hit.drive_idx, 2));
            let abg = if an_hov { pal.accent_hover } else { pal.accent };
            let ab_br = CreateSolidBrush(abg);
            let ab_pn = CreatePen(PS_SOLID, 1, abg);
            let aob = SelectObject(hdc, ab_br.into());
            let aop = SelectObject(hdc, ab_pn.into());
            let _ = RoundRect(hdc, hit.analyze_rc.left, hit.analyze_rc.top, hit.analyze_rc.right, hit.analyze_rc.bottom, 7, 7);
            SelectObject(hdc, aob);
            SelectObject(hdc, aop);
            let _ = DeleteObject(ab_br.into());
            let _ = DeleteObject(ab_pn.into());

            SetTextColor(hdc, rgb(255, 255, 255));
            let mut an_w = to_wide("Analyze");
            let mut an_rc = hit.analyze_rc;
            DrawTextW(hdc, &mut an_w, &mut an_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }

        let _ = RestoreDC(hdc, saved);

        if state.cards_max_scroll > 0 {
            let tr = state.cards_sb_track;
            let tb = CreateSolidBrush(pal.track_bg);
            let tp = CreatePen(PS_SOLID, 1, pal.track_bg);
            let ob = SelectObject(hdc, tb.into());
            let op = SelectObject(hdc, tp.into());
            let _ = RoundRect(hdc, tr.left, tr.top, tr.right, tr.bottom, 6, 6);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            let _ = DeleteObject(tb.into());
            let _ = DeleteObject(tp.into());

            let th = state.cards_sb_thumb;
            let th_col = if state.dragging_cards_scroll {
                pal.accent
            } else {
                pal.text_muted
            };
            let hb = CreateSolidBrush(th_col);
            let hp = CreatePen(PS_SOLID, 1, th_col);
            let ob2 = SelectObject(hdc, hb.into());
            let op2 = SelectObject(hdc, hp.into());
            let _ = RoundRect(hdc, th.left, th.top, th.right, th.bottom, 6, 6);
            SelectObject(hdc, ob2);
            SelectObject(hdc, op2);
            let _ = DeleteObject(hb.into());
            let _ = DeleteObject(hp.into());
        }

        SelectObject(hdc, old_f);
    }
}

unsafe fn paint_chart_panel(hdc: HDC, rc: &RECT, state: &AppState) {
    unsafe {
        let pal = state.theme.palette();
        let bg = pal.surface_bg;
        let track_bg = pal.track_bg;
        let sep_color = pal.border;
        let text_main = pal.text_main;
        let text_muted = pal.text_muted;

        let b = CreateSolidBrush(bg);
        FillRect(hdc, rc, b);
        let _ = DeleteObject(b.into());

        // Left border line
        let pen = CreatePen(PS_SOLID, 1, sep_color);
        let op = SelectObject(hdc, pen.into());
        let _ = MoveToEx(hdc, rc.left, rc.top, None);
        let _ = LineTo(hdc, rc.left, rc.bottom);
        SelectObject(hdc, op);
        let _ = DeleteObject(pen.into());

        let palette: [COLORREF; 7] = [
            rgb(59, 130, 246),  // Blue
            rgb(16, 185, 129),  // Emerald
            rgb(245, 158, 11),  // Amber
            rgb(168, 85, 247),  // Purple
            rgb(236, 72, 153),  // Pink
            rgb(20, 184, 166),  // Teal
            rgb(100, 116, 139), // Slate (Other / Free)
        ];

        let mut slices: Vec<(String, u64, f32)> = Vec::new();
        let header_title: String;
        let center_label: String;

        if state.is_computer_list || state.tree.is_none() {
            header_title = "Drive Space Breakdown".to_string();
            let total_cap: u64 = state.drives.iter().map(|d| d.total_bytes).sum();
            let total_free: u64 = state.drives.iter().map(|d| d.available_bytes).sum();
            center_label = format_bytes(total_cap);
            let denom = total_cap.max(1) as f64;
            for d in state.drives.iter().take(5) {
                slices.push((
                    format!("{} (Used)", d.display_title()),
                    d.used_bytes,
                    (d.used_bytes as f64 / denom) as f32,
                ));
            }
            if total_free > 0 {
                slices.push((
                    "Free Space".to_string(),
                    total_free,
                    (total_free as f64 / denom) as f32,
                ));
            }
        } else if let Some(tree) = &state.tree {
            let dir_node = tree.node(state.current_dir);
            let dir_name = if state.current_dir == tree.root {
                tree.root_path.to_string_lossy().into_owned()
            } else {
                dir_node.name.clone()
            };
            header_title = format!("Breakdown: {}", dir_name);
            center_label = format_bytes(dir_node.size);
            let parent_sz = dir_node.size.max(1) as f64;
            let mut kids: Vec<NodeId> = dir_node
                .children
                .iter()
                .copied()
                .filter(|&id| !tree.node(id).deleted)
                .collect();
            kids.sort_by(|&a, &b| tree.node(b).size.cmp(&tree.node(a).size));

            let mut top_sum: u64 = 0;
            for nid in kids.into_iter().take(6) {
                let n = tree.node(nid);
                if n.size == 0 {
                    continue;
                }
                top_sum += n.size;
                slices.push((
                    n.name.clone(),
                    n.size,
                    (n.size as f64 / parent_sz) as f32,
                ));
            }
            let rest = dir_node.size.saturating_sub(top_sum);
            if rest > 0 {
                slices.push(("Other".to_string(), rest, (rest as f64 / parent_sz) as f32));
            }
        } else {
            header_title = "Storage Chart".to_string();
            center_label = "0 B".to_string();
        }

        SetBkMode(hdc, TRANSPARENT);
        let old_f = SelectObject(hdc, state.font_bold.into());
        SetTextColor(hdc, text_main);
        let mut hrc = RECT {
            left: rc.left + 14,
            top: rc.top + 8,
            right: rc.right - 12,
            bottom: rc.top + 30,
        };
        let mut wtitle = to_wide(&header_title);
        DrawTextW(hdc, &mut wtitle, &mut hrc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        SelectObject(hdc, old_f);

        // Draw High-Quality Anti-Aliased Round Donut Chart via 32-bit DIB
        let avail_w = (rc.right - rc.left - 24).max(80);
        let avail_h = (rc.bottom - rc.top - 180).max(80);
        let dia = avail_w.min(avail_h).clamp(120, 196);
        let cx = (rc.left + rc.right) / 2;
        let cy = rc.top + 36 + dia / 2;
        let r = dia / 2;
        let hole_r = (r as f32 * 0.54) as i32;
        let pie_rc = RECT {
            left: cx - r,
            top: cy - r,
            right: cx + r,
            bottom: cy + r,
        };

        draw_aa_donut_chart(hdc, cx, cy, r as f32, hole_r as f32, bg, track_bg, &slices, &palette);

        // Center total size label inside donut
        let old_bf = SelectObject(hdc, state.font_bold.into());
        SetTextColor(hdc, text_main);
        let mut crc = RECT {
            left: cx - hole_r + 2,
            top: cy - 12,
            right: cx + hole_r - 2,
            bottom: cy + 12,
        };
        let mut wc = to_wide(&center_label);
        DrawTextW(hdc, &mut wc, &mut crc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        SelectObject(hdc, old_bf);

        // Legend list below the round chart
        let old_sf = SelectObject(hdc, state.font_small.into());
        let leg_top = pie_rc.bottom + 14;
        for (i, (name, bytes, frac)) in slices.iter().enumerate() {
            let y = leg_top + (i as i32) * 22;
            if y + 18 > rc.bottom - 8 {
                break;
            }
            let col = palette[i % palette.len()];
            let dot_b = CreateSolidBrush(col);
            let dot_p = CreatePen(PS_SOLID, 1, col);
            let odb = SelectObject(hdc, dot_b.into());
            let odp = SelectObject(hdc, dot_p.into());
            let _ = RoundRect(hdc, rc.left + 14, y + 4, rc.left + 24, y + 14, 3, 3);
            SelectObject(hdc, odb);
            SelectObject(hdc, odp);
            let _ = DeleteObject(dot_b.into());
            let _ = DeleteObject(dot_p.into());

            SetTextColor(hdc, text_main);
            let mut nrc = RECT {
                left: rc.left + 30,
                top: y,
                right: rc.right - 96,
                bottom: y + 18,
            };
            let mut wn = to_wide(name);
            DrawTextW(hdc, &mut wn, &mut nrc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

            SetTextColor(hdc, text_muted);
            let mut vrc = RECT {
                left: rc.right - 94,
                top: y,
                right: rc.right - 12,
                bottom: y + 18,
            };
            let mut wv = to_wide(&format!("{} ({:.0}%)", format_bytes(*bytes), *frac * 100.0));
            DrawTextW(
                hdc,
                &mut wv,
                &mut vrc,
                windows::Win32::Graphics::Gdi::DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
            );
        }
        SelectObject(hdc, old_sf);
    }
}

unsafe fn draw_aa_donut_chart(
    hdc: HDC,
    cx: i32,
    cy: i32,
    outer_r: f32,
    inner_r: f32,
    bg_col: COLORREF,
    track_col: COLORREF,
    slices: &[(String, u64, f32)],
    palette: &[COLORREF],
) {
    let pad = 4;
    let size = ((outer_r * 2.0).ceil() as i32) + pad * 2;
    let half = size as f32 * 0.5;

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe {
        let mem_dc = CreateCompatibleDC(Some(hdc));
        let Ok(hbm) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
        else {
            let _ = DeleteDC(mem_dc);
            return;
        };
        if bits_ptr.is_null() {
            let _ = DeleteObject(hbm.into());
            let _ = DeleteDC(mem_dc);
            return;
        }

        // Precompute slice angular spans [start, end) in [0..TAU) starting from top (-PI/2)
        let total_frac: f32 = slices.iter().map(|s| s.2).sum::<f32>().max(0.0001);
        let mut spans: Vec<(f32, f32, COLORREF)> = Vec::with_capacity(slices.len());
        let mut cur = 0.0f32;
        for (i, (_, _, f)) in slices.iter().enumerate() {
            let sweep = (*f / total_frac) * std::f32::consts::TAU;
            if sweep > 0.005 {
                spans.push((cur, cur + sweep, palette[i % palette.len()]));
                cur += sweep;
            }
        }

        let unpack = |c: COLORREF| -> (f32, f32, f32) {
            let v = c.0;
            ((v & 0xFF) as f32, ((v >> 8) & 0xFF) as f32, ((v >> 16) & 0xFF) as f32)
        };
        let (bg_r, bg_g, bg_b) = unpack(bg_col);
        let (tr_r, tr_g, tr_b) = unpack(track_col);

        let pixels = std::slice::from_raw_parts_mut(bits_ptr as *mut u32, (size * size) as usize);
        let aa = 1.25f32;
        let gap_rad = 0.022f32; // clean 1.5px visual separator between slices

        for py in 0..size {
            let dy = (py as f32 + 0.5) - half;
            for px in 0..size {
                let dx = (px as f32 + 0.5) - half;
                let dist = (dx * dx + dy * dy).sqrt();

                // Signed distance to ring [inner_r, outer_r]
                let outer_cov = ((outer_r - dist) / aa + 0.5).clamp(0.0, 1.0);
                let inner_cov = ((dist - inner_r) / aa + 0.5).clamp(0.0, 1.0);
                let ring_cov = outer_cov * inner_cov;

                let (mut r_out, mut g_out, mut b_out) = (bg_r, bg_g, bg_b);
                if ring_cov > 0.001 {
                    // Angle in [0..TAU) clockwise from 12 o'clock
                    let mut ang = dy.atan2(dx) + std::f32::consts::FRAC_PI_2;
                    if ang < 0.0 {
                        ang += std::f32::consts::TAU;
                    }

                    let mut slice_col = None;
                    let mut edge_cov = 1.0f32;
                    for &(s0, s1, col) in &spans {
                        if ang >= s0 && ang < s1 {
                            slice_col = Some(col);
                            if spans.len() > 1 {
                                let d_start = (ang - s0) * dist;
                                let d_end = (s1 - ang) * dist;
                                let min_d = d_start.min(d_end);
                                let half_gap = gap_rad * dist * 0.5;
                                edge_cov = ((min_d - half_gap) / aa + 0.5).clamp(0.0, 1.0);
                            }
                            break;
                        }
                    }

                    let (sr, sg, sb) = if let Some(c) = slice_col {
                        let (cr, cg, cb) = unpack(c);
                        (
                            bg_r + (cr - bg_r) * edge_cov,
                            bg_g + (cg - bg_g) * edge_cov,
                            bg_b + (cb - bg_b) * edge_cov,
                        )
                    } else {
                        (tr_r, tr_g, tr_b)
                    };

                    r_out = bg_r + (sr - bg_r) * ring_cov;
                    g_out = bg_g + (sg - bg_g) * ring_cov;
                    b_out = bg_b + (sb - bg_b) * ring_cov;
                }

                let rr = (r_out.clamp(0.0, 255.0) as u32) & 0xFF;
                let gg = (g_out.clamp(0.0, 255.0) as u32) & 0xFF;
                let bb = (b_out.clamp(0.0, 255.0) as u32) & 0xFF;
                pixels[(py * size + px) as usize] = (0xFF << 24) | (rr << 16) | (gg << 8) | bb;
            }
        }

        let old_bm = SelectObject(mem_dc, hbm.into());
        let _ = BitBlt(
            hdc,
            cx - size / 2,
            cy - size / 2,
            size,
            size,
            Some(mem_dc),
            0,
            0,
            SRCCOPY,
        );
        SelectObject(mem_dc, old_bm);
        let _ = DeleteObject(hbm.into());
        let _ = DeleteDC(mem_dc);
    }
}

struct AboutWindowData {
    parent: HWND,
    theme: AppTheme,
    dark_mode: bool,
    font_bold: HFONT,
    font_regular: HFONT,
    font_small: HFONT,
    btn_rect: RECT,
    btn_hover: bool,
    upd_rect: RECT,
    upd_hover: bool,
    checking: bool,
    status_msg: String,
}

fn hwnd_or_self(h: HWND) -> HWND {
    h
}

unsafe fn show_about_window(
    parent: HWND,
    theme: AppTheme,
    dark_mode: bool,
    font_bold: HFONT,
    font_regular: HFONT,
    font_small: HFONT,
) {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let cls = to_wide("DiskAnalyzerAboutDlg");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(about_wnd_proc),
            hInstance: hinst,
            hIcon: LoadIconW(Some(hinst), PCWSTR(1 as *const u16)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let mut prc = RECT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(parent, &mut prc);
        let w = 430;
        let h = 472;
        let x = prc.left + ((prc.right - prc.left) - w) / 2;
        let y = prc.top + ((prc.bottom - prc.top) - h) / 2;

        let data = Box::into_raw(Box::new(AboutWindowData {
            parent,
            theme,
            dark_mode,
            font_bold,
            font_regular,
            font_small,
            btn_rect: RECT { left: w - 114, top: h - 78, right: w - 24, bottom: h - 46 },
            btn_hover: false,
            upd_rect: RECT { left: 16, top: h - 78, right: 158, bottom: h - 46 },
            upd_hover: false,
            checking: false,
            status_msg: String::new(),
        }));

        let title = to_wide("About Disk Space Analyzer");
        let Ok(dlg) = CreateWindowExW(
            windows::Win32::UI::WindowsAndMessaging::WS_EX_DLGMODALFRAME,
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                windows::Win32::UI::WindowsAndMessaging::WS_POPUP.0
                    | windows::Win32::UI::WindowsAndMessaging::WS_CAPTION.0
                    | windows::Win32::UI::WindowsAndMessaging::WS_SYSMENU.0,
            ),
            x,
            y,
            w,
            h,
            Some(parent),
            None,
            Some(hinst),
            Some(data as *const _),
        ) else {
            drop(Box::from_raw(data));
            return;
        };

        let dark_val: i32 = if dark_mode { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            dlg,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = ShowWindow(dlg, SW_SHOW);
    }
}

unsafe extern "system" fn about_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == WM_CREATE {
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            return LRESULT(0);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AboutWindowData;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let data = &mut *ptr;

        match msg {
            WM_APP_ABOUT_UPDATE_STATUS => {
                data.checking = false;
                if lparam.0 != 0 {
                    let res = *Box::from_raw(lparam.0 as *mut UpdateCheckResult);
                    match res {
                        UpdateCheckResult::UpToDate => {
                            data.status_msg = format!("Up to date (v{}).", CURRENT_VERSION);
                        }
                        UpdateCheckResult::NotConfigured => {
                            data.status_msg = "GitHub repo not configured yet.".to_string();
                        }
                        UpdateCheckResult::Error(e) => {
                            data.status_msg = format!("Check failed: {}", e);
                        }
                        UpdateCheckResult::UpdateAvailable(info) => {
                            data.status_msg = format!("Update v{} found!", info.version);
                            let p = data.parent;
                            let th = data.theme;
                            let dm = data.dark_mode;
                            let fb = data.font_bold;
                            let fr = data.font_regular;
                            let fs = data.font_small;
                            let _ = DestroyWindow(hwnd);
                            show_update_dialog(p, th, dm, fb, fr, fs, info);
                            return LRESULT(0);
                        }
                    }
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            WM_SETCURSOR => {
                if data.btn_hover || data.upd_hover {
                    SetCursor(LoadCursorW(None, IDC_HAND).ok());
                    return LRESULT(1);
                }
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let hov = x >= data.btn_rect.left
                    && x <= data.btn_rect.right
                    && y >= data.btn_rect.top
                    && y <= data.btn_rect.bottom;
                let uhov = !data.checking
                    && x >= data.upd_rect.left
                    && x <= data.upd_rect.right
                    && y >= data.upd_rect.top
                    && y <= data.upd_rect.bottom;
                if hov != data.btn_hover || uhov != data.upd_hover {
                    data.btn_hover = hov;
                    data.upd_hover = uhov;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if x >= data.btn_rect.left
                    && x <= data.btn_rect.right
                    && y >= data.btn_rect.top
                    && y <= data.btn_rect.bottom
                {
                    let _ = DestroyWindow(hwnd);
                } else if !data.checking
                    && x >= data.upd_rect.left
                    && x <= data.upd_rect.right
                    && y >= data.upd_rect.top
                    && y <= data.upd_rect.bottom
                {
                    data.checking = true;
                    data.status_msg = "Checking GitHub for updates...".to_string();
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    let dlg_val = hwnd.0 as usize;
                    thread::spawn(move || {
                        let res = check_for_updates();
                        let target = HWND(dlg_val as *mut _);
                        if IsWindow(Some(target)).as_bool() {
                            let ptr = Box::into_raw(Box::new(res));
                            let _ = PostMessageW(
                                Some(target),
                                WM_APP_ABOUT_UPDATE_STATUS,
                                WPARAM(0),
                                LPARAM(ptr as isize),
                            );
                        }
                    });
                }
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                if vk == 0x1B || vk == 0x0D {
                    let _ = DestroyWindow(hwnd);
                }
                return LRESULT(0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let dark = data.dark_mode;
                let bg = if dark { rgb(18, 22, 29) } else { rgb(246, 248, 250) };
                let card = if dark { rgb(26, 32, 42) } else { rgb(255, 255, 255) };
                let border = if dark { rgb(48, 54, 61) } else { rgb(208, 215, 222) };
                let text_main = if dark { rgb(230, 237, 243) } else { rgb(24, 24, 27) };
                let text_muted = if dark { rgb(148, 163, 184) } else { rgb(100, 116, 139) };

                let bg_b = CreateSolidBrush(bg);
                FillRect(hdc, &rc, bg_b);
                let _ = DeleteObject(bg_b.into());

                // Accent Header Banner
                let hdr_rc = RECT { left: 0, top: 0, right: rc.right, bottom: 78 };
                let hdr_b = CreateSolidBrush(rgb(30, 64, 175));
                FillRect(hdc, &hdr_rc, hdr_b);
                let _ = DeleteObject(hdr_b.into());

                SetBkMode(hdc, TRANSPARENT);
                let old_f = SelectObject(hdc, data.font_bold.into());
                SetTextColor(hdc, rgb(255, 255, 255));
                let mut t1 = to_wide(&format!("Disk Space Analyzer   v{}", CURRENT_VERSION));
                let mut r1 = RECT { left: 20, top: 14, right: rc.right - 20, bottom: 40 };
                DrawTextW(hdc, &mut t1, &mut r1, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                SelectObject(hdc, old_f);

                let old_sf = SelectObject(hdc, data.font_small.into());
                SetTextColor(hdc, rgb(219, 234, 254));
                let mut t2 = to_wide("Ultra-Lightweight Native Windows Storage Analyzer (Rust + Win32)");
                let mut r2 = RECT { left: 20, top: 42, right: rc.right - 20, bottom: 64 };
                DrawTextW(hdc, &mut t2, &mut r2, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                // Author Card
                let c1 = RECT { left: 16, top: 92, right: rc.right - 16, bottom: 148 };
                let cb = CreateSolidBrush(card);
                let cp = CreatePen(PS_SOLID, 1, border);
                let ob = SelectObject(hdc, cb.into());
                let op = SelectObject(hdc, cp.into());
                let _ = RoundRect(hdc, c1.left, c1.top, c1.right, c1.bottom, 8, 8);
                SelectObject(hdc, ob);
                SelectObject(hdc, op);
                let _ = DeleteObject(cb.into());
                let _ = DeleteObject(cp.into());

                SelectObject(hdc, data.font_bold.into());
                SetTextColor(hdc, rgb(96, 165, 250));
                let mut a1 = to_wide("Developed by:  Mr. Dipendu Das");
                let mut ar1 = RECT { left: 30, top: 98, right: rc.right - 30, bottom: 122 };
                DrawTextW(hdc, &mut a1, &mut ar1, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                SelectObject(hdc, data.font_small.into());
                SetTextColor(hdc, text_muted);
                let mut a2 = to_wide("Native Win32 UI · Virtual ListView · < 10 MB RAM Footprint");
                let mut ar2 = RECT { left: 30, top: 122, right: rc.right - 30, bottom: 142 };
                DrawTextW(hdc, &mut a2, &mut ar2, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                // Shortcuts & Features Card
                let c2 = RECT { left: 16, top: 160, right: rc.right - 16, bottom: rc.bottom - 58 };
                let cb2 = CreateSolidBrush(card);
                let cp2 = CreatePen(PS_SOLID, 1, border);
                let ob2 = SelectObject(hdc, cb2.into());
                let op2 = SelectObject(hdc, cp2.into());
                let _ = RoundRect(hdc, c2.left, c2.top, c2.right, c2.bottom, 8, 8);
                SelectObject(hdc, ob2);
                SelectObject(hdc, op2);
                let _ = DeleteObject(cb2.into());
                let _ = DeleteObject(cp2.into());

                SelectObject(hdc, data.font_bold.into());
                SetTextColor(hdc, text_main);
                let mut sh_hdr = to_wide("Keyboard Shortcuts");
                let mut shr = RECT { left: 30, top: 168, right: rc.right - 30, bottom: 190 };
                DrawTextW(hdc, &mut sh_hdr, &mut shr, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                SelectObject(hdc, data.font_small.into());
                let shortcuts = [
                    ("A", "Analyze selected drive or folder"),
                    ("B / Backspace", "Go back to parent folder / Computer"),
                    ("E", "Open in Windows Explorer"),
                    ("C", "Open Command Prompt at path"),
                    ("P", "Show Windows Properties"),
                    ("D / Delete", "Move selected item to Recycle Bin"),
                    ("F5", "Refresh drives"),
                    ("F1", "Open this About dialog"),
                ];
                for (i, (k, desc)) in shortcuts.iter().enumerate() {
                    let y = 194 + (i as i32) * 19;
                    SetTextColor(hdc, rgb(52, 211, 153));
                    let mut wk = to_wide(k);
                    let mut kr = RECT { left: 30, top: y, right: 135, bottom: y + 18 };
                    DrawTextW(hdc, &mut wk, &mut kr, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                    SetTextColor(hdc, text_main);
                    let mut wd = to_wide(desc);
                    let mut dr = RECT { left: 138, top: y, right: rc.right - 26, bottom: y + 18 };
                    DrawTextW(hdc, &mut wd, &mut dr, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                }

                // Check for Updates Button
                let upd_rc = RECT {
                    left: 16,
                    top: rc.bottom - 44,
                    right: 158,
                    bottom: rc.bottom - 14,
                };
                data.upd_rect = upd_rc;
                let pal = data.theme.palette();
                let u_bg = if data.upd_hover { pal.btn_hover } else { pal.btn_bg };
                let ub = CreateSolidBrush(u_bg);
                let up = CreatePen(PS_SOLID, 1, if data.upd_hover { pal.accent } else { border });
                let ou1 = SelectObject(hdc, ub.into());
                let ou2 = SelectObject(hdc, up.into());
                let _ = RoundRect(hdc, upd_rc.left, upd_rc.top, upd_rc.right, upd_rc.bottom, 6, 6);
                SelectObject(hdc, ou1);
                SelectObject(hdc, ou2);
                let _ = DeleteObject(ub.into());
                let _ = DeleteObject(up.into());

                SelectObject(hdc, data.font_regular.into());
                SetTextColor(hdc, if data.checking { text_muted } else { text_main });
                let mut wupd = to_wide(if data.checking { "Checking..." } else { "Check for Updates" });
                let mut urc = upd_rc;
                DrawTextW(hdc, &mut wupd, &mut urc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                if !data.status_msg.is_empty() {
                    SelectObject(hdc, data.font_small.into());
                    SetTextColor(hdc, text_muted);
                    let mut st_w = to_wide(&data.status_msg);
                    let mut st_rc = RECT {
                        left: 16,
                        top: rc.bottom - 68,
                        right: rc.right - 16,
                        bottom: rc.bottom - 48,
                    };
                    DrawTextW(hdc, &mut st_w, &mut st_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                }

                // Close Button
                let btn_rc = RECT {
                    left: rc.right - 106,
                    top: rc.bottom - 44,
                    right: rc.right - 16,
                    bottom: rc.bottom - 14,
                };
                data.btn_rect = btn_rc;
                let btn_col = if data.btn_hover { rgb(29, 78, 216) } else { rgb(37, 99, 235) };
                let bb = CreateSolidBrush(btn_col);
                let bp = CreatePen(PS_SOLID, 1, btn_col);
                let ob3 = SelectObject(hdc, bb.into());
                let op3 = SelectObject(hdc, bp.into());
                let _ = RoundRect(hdc, btn_rc.left, btn_rc.top, btn_rc.right, btn_rc.bottom, 6, 6);
                SelectObject(hdc, ob3);
                SelectObject(hdc, op3);
                let _ = DeleteObject(bb.into());
                let _ = DeleteObject(bp.into());

                SelectObject(hdc, data.font_regular.into());
                SetTextColor(hdc, rgb(255, 255, 255));
                let mut wclose = to_wide("Close");
                let mut brc = btn_rc;
                DrawTextW(hdc, &mut wclose, &mut brc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                SelectObject(hdc, old_sf);
                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
            WM_DESTROY => {
                drop(Box::from_raw(ptr));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

struct UpdateDialogData {
    theme: AppTheme,
    font_bold: HFONT,
    font_regular: HFONT,
    font_small: HFONT,
    info: UpdateInfo,
    downloading: bool,
    pct: u32,
    status_text: String,
    cancel: Arc<AtomicBool>,
    later_rect: RECT,
    install_rect: RECT,
    hover_btn: u8,
}

unsafe fn show_update_dialog(
    parent: HWND,
    theme: AppTheme,
    dark_mode: bool,
    font_bold: HFONT,
    font_regular: HFONT,
    font_small: HFONT,
    info: UpdateInfo,
) {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let cls = to_wide("DiskAnalyzerUpdateDlg");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(update_wnd_proc),
            hInstance: hinst,
            hIcon: LoadIconW(Some(hinst), PCWSTR(1 as *const u16)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let mut prc = RECT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(parent, &mut prc);
        let w = 470;
        let h = 300;
        let x = prc.left + ((prc.right - prc.left) - w) / 2;
        let y = prc.top + ((prc.bottom - prc.top) - h) / 2;

        let data = Box::into_raw(Box::new(UpdateDialogData {
            theme,
            font_bold,
            font_regular,
            font_small,
            info,
            downloading: false,
            pct: 0,
            status_text: String::new(),
            cancel: Arc::new(AtomicBool::new(false)),
            later_rect: RECT { left: w - 266, top: h - 76, right: w - 180, bottom: h - 44 },
            install_rect: RECT { left: w - 170, top: h - 76, right: w - 20, bottom: h - 44 },
            hover_btn: 0,
        }));

        let title = to_wide("Update Available");
        let Ok(dlg) = CreateWindowExW(
            windows::Win32::UI::WindowsAndMessaging::WS_EX_DLGMODALFRAME,
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                windows::Win32::UI::WindowsAndMessaging::WS_POPUP.0
                    | windows::Win32::UI::WindowsAndMessaging::WS_CAPTION.0
                    | windows::Win32::UI::WindowsAndMessaging::WS_SYSMENU.0,
            ),
            x,
            y,
            w,
            h,
            Some(parent),
            None,
            Some(hinst),
            Some(data as *const _),
        ) else {
            drop(Box::from_raw(data));
            return;
        };

        let dark_val: i32 = if dark_mode { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            dlg,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = ShowWindow(dlg, SW_SHOW);
    }
}

unsafe extern "system" fn update_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == WM_CREATE {
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            return LRESULT(0);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut UpdateDialogData;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let data = &mut *ptr;

        match msg {
            WM_APP_DL_PROGRESS => {
                data.pct = (wparam.0 as u32).min(100);
                let dl_bytes = lparam.0 as u64;
                data.status_text = format!(
                    "Downloading {}... {}% ({})",
                    data.info.file_name,
                    data.pct,
                    format_bytes(dl_bytes)
                );
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            WM_APP_DL_DONE => {
                data.downloading = false;
                if lparam.0 != 0 {
                    let res = *Box::from_raw(lparam.0 as *mut Result<PathBuf, String>);
                    match res {
                        Ok(path) => {
                            if let Err(e) = launch_installer(&path) {
                                data.status_text = e;
                            } else {
                                let _ = DestroyWindow(hwnd);
                                return LRESULT(0);
                            }
                        }
                        Err(e) => {
                            data.status_text = e;
                        }
                    }
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            WM_SETCURSOR => {
                if data.hover_btn != 0 {
                    SetCursor(LoadCursorW(None, IDC_HAND).ok());
                    return LRESULT(1);
                }
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let new_hov = if x >= data.later_rect.left
                    && x <= data.later_rect.right
                    && y >= data.later_rect.top
                    && y <= data.later_rect.bottom
                {
                    1
                } else if !data.downloading
                    && x >= data.install_rect.left
                    && x <= data.install_rect.right
                    && y >= data.install_rect.top
                    && y <= data.install_rect.bottom
                {
                    2
                } else {
                    0
                };
                if new_hov != data.hover_btn {
                    data.hover_btn = new_hov;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if x >= data.later_rect.left
                    && x <= data.later_rect.right
                    && y >= data.later_rect.top
                    && y <= data.later_rect.bottom
                {
                    data.cancel.store(true, Ordering::Relaxed);
                    let _ = DestroyWindow(hwnd);
                } else if !data.downloading
                    && x >= data.install_rect.left
                    && x <= data.install_rect.right
                    && y >= data.install_rect.top
                    && y <= data.install_rect.bottom
                {
                    data.downloading = true;
                    data.pct = 0;
                    data.cancel.store(false, Ordering::Relaxed);
                    data.status_text = format!("Downloading {}...", data.info.file_name);
                    let _ = InvalidateRect(Some(hwnd), None, false);

                    let url = data.info.download_url.clone();
                    let dest = update_download_path(&data.info.file_name);
                    let cancel = Arc::clone(&data.cancel);
                    let dlg_val = hwnd.0 as usize;
                    thread::spawn(move || {
                        let res = download_file_with_progress(&url, &dest, &cancel, |dl, total| {
                            let pct = if total > 0 {
                                ((dl.saturating_mul(100)) / total).min(100) as usize
                            } else {
                                0
                            };
                            let target = HWND(dlg_val as *mut _);
                            if IsWindow(Some(target)).as_bool() {
                                let _ = PostMessageW(
                                    Some(target),
                                    WM_APP_DL_PROGRESS,
                                    WPARAM(pct),
                                    LPARAM(dl as isize),
                                );
                            }
                        })
                        .map(|()| dest);
                        let target = HWND(dlg_val as *mut _);
                        if IsWindow(Some(target)).as_bool() {
                            let ptr = Box::into_raw(Box::new(res));
                            let _ = PostMessageW(
                                Some(target),
                                WM_APP_DL_DONE,
                                WPARAM(0),
                                LPARAM(ptr as isize),
                            );
                        }
                    });
                }
                return LRESULT(0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let pal = data.theme.palette();

                let bg_b = CreateSolidBrush(pal.chrome_bg);
                FillRect(hdc, &rc, bg_b);
                let _ = DeleteObject(bg_b.into());

                SetBkMode(hdc, TRANSPARENT);

                // Accent icon badge
                let ico_rc = RECT { left: 20, top: 18, right: 54, bottom: 52 };
                let ib = CreateSolidBrush(pal.accent);
                let ip = CreatePen(PS_SOLID, 1, pal.accent);
                let oib = SelectObject(hdc, ib.into());
                let oip = SelectObject(hdc, ip.into());
                let _ = RoundRect(hdc, ico_rc.left, ico_rc.top, ico_rc.right, ico_rc.bottom, 10, 10);
                SelectObject(hdc, oib);
                SelectObject(hdc, oip);
                let _ = DeleteObject(ib.into());
                let _ = DeleteObject(ip.into());

                let old_f = SelectObject(hdc, data.font_bold.into());
                SetTextColor(hdc, rgb(255, 255, 255));
                let mut arrow_w = to_wide("↑");
                let mut arrow_rc = ico_rc;
                DrawTextW(hdc, &mut arrow_w, &mut arrow_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                SetTextColor(hdc, pal.text_main);
                let mut ttl_w = to_wide("New Update Found!");
                let mut ttl_rc = RECT { left: 66, top: 16, right: rc.right - 20, bottom: 36 };
                DrawTextW(hdc, &mut ttl_w, &mut ttl_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                SelectObject(hdc, data.font_small.into());
                SetTextColor(hdc, pal.good);
                let mut ver_w = to_wide(&format!(
                    "Version v{}  →  v{}  ({})",
                    CURRENT_VERSION, data.info.version, data.info.file_name
                ));
                let mut ver_rc = RECT { left: 66, top: 36, right: rc.right - 20, bottom: 54 };
                DrawTextW(hdc, &mut ver_w, &mut ver_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

                // Release notes card
                let card_rc = RECT { left: 20, top: 68, right: rc.right - 20, bottom: 184 };
                let cb = CreateSolidBrush(pal.surface_bg);
                let cp = CreatePen(PS_SOLID, 1, pal.border);
                let ocb = SelectObject(hdc, cb.into());
                let ocp = SelectObject(hdc, cp.into());
                let _ = RoundRect(hdc, card_rc.left, card_rc.top, card_rc.right, card_rc.bottom, 8, 8);
                SelectObject(hdc, ocb);
                SelectObject(hdc, ocp);
                let _ = DeleteObject(cb.into());
                let _ = DeleteObject(cp.into());

                let notes = if data.info.notes.trim().is_empty() {
                    "A new release is available on GitHub."
                } else {
                    data.info.notes.trim()
                };
                SetTextColor(hdc, pal.text_main);
                let mut nw = to_wide(notes);
                let mut nr = RECT {
                    left: card_rc.left + 12,
                    top: card_rc.top + 10,
                    right: card_rc.right - 12,
                    bottom: card_rc.bottom - 10,
                };
                DrawTextW(hdc, &mut nw, &mut nr, DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS);

                // Download progress bar
                if data.downloading || !data.status_text.is_empty() {
                    let bar_rc = RECT { left: 20, top: 194, right: rc.right - 20, bottom: 204 };
                    let tb = CreateSolidBrush(pal.track_bg);
                    let tp = CreatePen(PS_SOLID, 1, pal.border);
                    let otb = SelectObject(hdc, tb.into());
                    let otp = SelectObject(hdc, tp.into());
                    let _ = RoundRect(hdc, bar_rc.left, bar_rc.top, bar_rc.right, bar_rc.bottom, 5, 5);
                    SelectObject(hdc, otb);
                    SelectObject(hdc, otp);
                    let _ = DeleteObject(tb.into());
                    let _ = DeleteObject(tp.into());

                    let fw = (((bar_rc.right - bar_rc.left - 2) as u32) * data.pct / 100) as i32;
                    if fw > 4 {
                        let fb = CreateSolidBrush(pal.accent);
                        let fp = CreatePen(PS_SOLID, 1, pal.accent);
                        let ofb = SelectObject(hdc, fb.into());
                        let ofp = SelectObject(hdc, fp.into());
                        let _ = RoundRect(
                            hdc,
                            bar_rc.left + 1,
                            bar_rc.top + 1,
                            bar_rc.left + 1 + fw,
                            bar_rc.bottom - 1,
                            4,
                            4,
                        );
                        SelectObject(hdc, ofb);
                        SelectObject(hdc, ofp);
                        let _ = DeleteObject(fb.into());
                        let _ = DeleteObject(fp.into());
                    }

                    SetTextColor(hdc, pal.text_muted);
                    let mut st_w = to_wide(&data.status_text);
                    let mut st_rc = RECT { left: 20, top: 206, right: rc.right - 20, bottom: 222 };
                    DrawTextW(hdc, &mut st_w, &mut st_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                }

                // Later / Cancel button
                let l_bg = if data.hover_btn == 1 { pal.btn_hover } else { pal.btn_bg };
                let lbr = CreateSolidBrush(l_bg);
                let lpn = CreatePen(PS_SOLID, 1, pal.border);
                let ol1 = SelectObject(hdc, lbr.into());
                let op1 = SelectObject(hdc, lpn.into());
                let _ = RoundRect(
                    hdc,
                    data.later_rect.left,
                    data.later_rect.top,
                    data.later_rect.right,
                    data.later_rect.bottom,
                    7,
                    7,
                );
                SelectObject(hdc, ol1);
                SelectObject(hdc, op1);
                let _ = DeleteObject(lbr.into());
                let _ = DeleteObject(lpn.into());

                SelectObject(hdc, data.font_regular.into());
                SetTextColor(hdc, pal.text_main);
                let mut lw = to_wide(if data.downloading { "Cancel" } else { "Later" });
                let mut lr = data.later_rect;
                DrawTextW(hdc, &mut lw, &mut lr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                // Download & Install button
                let i_bg = if data.downloading {
                    pal.track_bg
                } else if data.hover_btn == 2 {
                    pal.accent_hover
                } else {
                    pal.accent
                };
                let ibr = CreateSolidBrush(i_bg);
                let ipn = CreatePen(PS_SOLID, 1, i_bg);
                let oi1 = SelectObject(hdc, ibr.into());
                let opi = SelectObject(hdc, ipn.into());
                let _ = RoundRect(
                    hdc,
                    data.install_rect.left,
                    data.install_rect.top,
                    data.install_rect.right,
                    data.install_rect.bottom,
                    7,
                    7,
                );
                SelectObject(hdc, oi1);
                SelectObject(hdc, opi);
                let _ = DeleteObject(ibr.into());
                let _ = DeleteObject(ipn.into());

                SetTextColor(
                    hdc,
                    if data.downloading { pal.text_muted } else { rgb(255, 255, 255) },
                );
                let mut iw = to_wide(if data.downloading { "Downloading..." } else { "Download & Install" });
                let mut ir = data.install_rect;
                DrawTextW(hdc, &mut iw, &mut ir, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                SelectObject(hdc, old_f);
                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
            WM_DESTROY => {
                data.cancel.store(true, Ordering::Relaxed);
                drop(Box::from_raw(ptr));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

struct PermDelData {
    theme: AppTheme,
    dark_mode: bool,
    font_bold: HFONT,
    font_regular: HFONT,
    font_small: HFONT,
    path_text: String,
    meta_text: String,
    cancel_rect: RECT,
    delete_rect: RECT,
    hover_btn: u8, // 0 none, 1 cancel, 2 delete
    confirmed: *mut bool,
}

unsafe fn show_perm_delete_dialog(
    parent: HWND,
    theme: AppTheme,
    dark_mode: bool,
    font_bold: HFONT,
    font_regular: HFONT,
    font_small: HFONT,
    path: &Path,
    size: u64,
    is_dir: bool,
) -> bool {
    unsafe {
        let mut confirmed = false;
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let cls = to_wide("DiskAnalyzerPermDelDlg");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(perm_del_wnd_proc),
            hInstance: hinst,
            hIcon: LoadIconW(Some(hinst), PCWSTR(1 as *const u16)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let mut prc = RECT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(parent, &mut prc);
        let w = 460;
        let h = 258;
        let x = prc.left + ((prc.right - prc.left) - w) / 2;
        let y = prc.top + ((prc.bottom - prc.top) - h) / 2;

        let data = Box::into_raw(Box::new(PermDelData {
            theme,
            dark_mode,
            font_bold,
            font_regular,
            font_small,
            path_text: path.display().to_string(),
            meta_text: format!(
                "{} · {}",
                if is_dir { "Folder" } else { "File" },
                format_bytes(size)
            ),
            cancel_rect: RECT { left: w - 252, top: h - 76, right: w - 166, bottom: h - 44 },
            delete_rect: RECT { left: w - 156, top: h - 76, right: w - 20, bottom: h - 44 },
            hover_btn: 0,
            confirmed: &mut confirmed as *mut bool,
        }));

        let title = to_wide("Permanent Delete Warning");
        let Ok(dlg) = CreateWindowExW(
            windows::Win32::UI::WindowsAndMessaging::WS_EX_DLGMODALFRAME,
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                windows::Win32::UI::WindowsAndMessaging::WS_POPUP.0
                    | windows::Win32::UI::WindowsAndMessaging::WS_CAPTION.0
                    | windows::Win32::UI::WindowsAndMessaging::WS_SYSMENU.0,
            ),
            x,
            y,
            w,
            h,
            Some(parent),
            None,
            Some(hinst),
            Some(data as *const _),
        ) else {
            drop(Box::from_raw(data));
            return false;
        };

        let dark_val: i32 = if dark_mode { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            dlg,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );

        let _ = EnableWindow(parent, false);
        let _ = ShowWindow(dlg, SW_SHOW);

        let mut msg = MSG::default();
        while IsWindow(Some(dlg)).as_bool() && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = EnableWindow(parent, true);
        let _ = SetForegroundWindow(parent);
        confirmed
    }
}

unsafe extern "system" fn perm_del_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == WM_CREATE {
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            return LRESULT(0);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PermDelData;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let data = &mut *ptr;

        match msg {
            WM_SETCURSOR => {
                if data.hover_btn != 0 {
                    SetCursor(LoadCursorW(None, IDC_HAND).ok());
                    return LRESULT(1);
                }
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let new_hov = if x >= data.cancel_rect.left
                    && x <= data.cancel_rect.right
                    && y >= data.cancel_rect.top
                    && y <= data.cancel_rect.bottom
                {
                    1
                } else if x >= data.delete_rect.left
                    && x <= data.delete_rect.right
                    && y >= data.delete_rect.top
                    && y <= data.delete_rect.bottom
                {
                    2
                } else {
                    0
                };
                if new_hov != data.hover_btn {
                    data.hover_btn = new_hov;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if x >= data.cancel_rect.left
                    && x <= data.cancel_rect.right
                    && y >= data.cancel_rect.top
                    && y <= data.cancel_rect.bottom
                {
                    *data.confirmed = false;
                    let _ = DestroyWindow(hwnd);
                } else if x >= data.delete_rect.left
                    && x <= data.delete_rect.right
                    && y >= data.delete_rect.top
                    && y <= data.delete_rect.bottom
                {
                    *data.confirmed = true;
                    let _ = DestroyWindow(hwnd);
                }
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                if vk == 0x1B {
                    *data.confirmed = false;
                    let _ = DestroyWindow(hwnd);
                }
                return LRESULT(0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let pal = data.theme.palette();
                let _ = data.dark_mode;

                let bg_b = CreateSolidBrush(pal.chrome_bg);
                FillRect(hdc, &rc, bg_b);
                let _ = DeleteObject(bg_b.into());

                SetBkMode(hdc, TRANSPARENT);

                // Red danger icon badge
                let ico_rc = RECT { left: 20, top: 18, right: 54, bottom: 52 };
                let danger = rgb(220, 38, 38);
                let ib = CreateSolidBrush(danger);
                let ip = CreatePen(PS_SOLID, 1, danger);
                let oib = SelectObject(hdc, ib.into());
                let oip = SelectObject(hdc, ip.into());
                let _ = RoundRect(hdc, ico_rc.left, ico_rc.top, ico_rc.right, ico_rc.bottom, 10, 10);
                SelectObject(hdc, oib);
                SelectObject(hdc, oip);
                let _ = DeleteObject(ib.into());
                let _ = DeleteObject(ip.into());

                let old_f = SelectObject(hdc, data.font_bold.into());
                SetTextColor(hdc, rgb(255, 255, 255));
                let mut bang_w = to_wide("!");
                let mut bang_rc = ico_rc;
                DrawTextW(hdc, &mut bang_w, &mut bang_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                // Title & warning subtitle
                SetTextColor(hdc, pal.text_main);
                let mut ttl_w = to_wide("Delete Permanently?");
                let mut ttl_rc = RECT { left: 66, top: 16, right: rc.right - 20, bottom: 38 };
                DrawTextW(hdc, &mut ttl_w, &mut ttl_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                SelectObject(hdc, data.font_small.into());
                SetTextColor(hdc, pal.text_muted);
                let mut sub_w = to_wide("This item will be permanently deleted and cannot be recovered from the Recycle Bin.");
                let mut sub_rc = RECT { left: 66, top: 38, right: rc.right - 20, bottom: 72 };
                DrawTextW(hdc, &mut sub_w, &mut sub_rc, DT_LEFT | DT_WORDBREAK);

                // Target item card
                let card_rc = RECT { left: 20, top: 84, right: rc.right - 20, bottom: 152 };
                let cb = CreateSolidBrush(pal.surface_bg);
                let cp = CreatePen(PS_SOLID, 1, pal.border);
                let ocb = SelectObject(hdc, cb.into());
                let ocp = SelectObject(hdc, cp.into());
                let _ = RoundRect(hdc, card_rc.left, card_rc.top, card_rc.right, card_rc.bottom, 8, 8);
                SelectObject(hdc, ocb);
                SelectObject(hdc, ocp);
                let _ = DeleteObject(cb.into());
                let _ = DeleteObject(cp.into());

                SelectObject(hdc, data.font_bold.into());
                SetTextColor(hdc, pal.text_main);
                let mut pw = to_wide(&data.path_text);
                let mut pr = RECT {
                    left: card_rc.left + 12,
                    top: card_rc.top + 10,
                    right: card_rc.right - 12,
                    bottom: card_rc.top + 34,
                };
                DrawTextW(hdc, &mut pw, &mut pr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

                SelectObject(hdc, data.font_small.into());
                SetTextColor(hdc, rgb(248, 113, 113));
                let mut mw = to_wide(&data.meta_text);
                let mut mr = RECT {
                    left: card_rc.left + 12,
                    top: card_rc.top + 36,
                    right: card_rc.right - 12,
                    bottom: card_rc.bottom - 10,
                };
                DrawTextW(hdc, &mut mw, &mut mr, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                // Cancel button
                let c_bg = if data.hover_btn == 1 { pal.btn_hover } else { pal.btn_bg };
                let cbr = CreateSolidBrush(c_bg);
                let cpn = CreatePen(PS_SOLID, 1, pal.border);
                let oc1 = SelectObject(hdc, cbr.into());
                let op1 = SelectObject(hdc, cpn.into());
                let _ = RoundRect(
                    hdc,
                    data.cancel_rect.left,
                    data.cancel_rect.top,
                    data.cancel_rect.right,
                    data.cancel_rect.bottom,
                    7,
                    7,
                );
                SelectObject(hdc, oc1);
                SelectObject(hdc, op1);
                let _ = DeleteObject(cbr.into());
                let _ = DeleteObject(cpn.into());

                SelectObject(hdc, data.font_regular.into());
                SetTextColor(hdc, pal.text_main);
                let mut cw = to_wide("Cancel");
                let mut cr = data.cancel_rect;
                DrawTextW(hdc, &mut cw, &mut cr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                // Delete Permanently button
                let d_bg = if data.hover_btn == 2 { rgb(239, 68, 68) } else { danger };
                let dbr = CreateSolidBrush(d_bg);
                let dpn = CreatePen(PS_SOLID, 1, d_bg);
                let od1 = SelectObject(hdc, dbr.into());
                let opd = SelectObject(hdc, dpn.into());
                let _ = RoundRect(
                    hdc,
                    data.delete_rect.left,
                    data.delete_rect.top,
                    data.delete_rect.right,
                    data.delete_rect.bottom,
                    7,
                    7,
                );
                SelectObject(hdc, od1);
                SelectObject(hdc, opd);
                let _ = DeleteObject(dbr.into());
                let _ = DeleteObject(dpn.into());

                SetTextColor(hdc, rgb(255, 255, 255));
                let mut dw = to_wide("Delete Permanently");
                let mut dr = data.delete_rect;
                DrawTextW(hdc, &mut dw, &mut dr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                SelectObject(hdc, old_f);
                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
            WM_DESTROY => {
                drop(Box::from_raw(ptr));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

struct ScanPopupData {
    theme: AppTheme,
    font_bold: HFONT,
    font_regular: HFONT,
    font_small: HFONT,
    target_label: String,
    progress: Arc<ScanProgress>,
    cancel: Arc<AtomicBool>,
    tick: u32,
    stop_rect: RECT,
    stop_hover: bool,
}

unsafe fn show_scan_popup(
    parent: HWND,
    theme: AppTheme,
    dark_mode: bool,
    font_bold: HFONT,
    font_regular: HFONT,
    font_small: HFONT,
    target_label: &str,
    progress: Arc<ScanProgress>,
    cancel: Arc<AtomicBool>,
) -> Option<HWND> {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let cls = to_wide("DiskAnalyzerScanPopup");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(scan_popup_wnd_proc),
            hInstance: hinst,
            hIcon: LoadIconW(Some(hinst), PCWSTR(1 as *const u16)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let mut prc = RECT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(parent, &mut prc);
        let w = 460;
        let h = 166;
        let x = prc.left + ((prc.right - prc.left) - w) / 2;
        let y = prc.top + ((prc.bottom - prc.top) - h) / 2;

        let data = Box::into_raw(Box::new(ScanPopupData {
            theme,
            font_bold,
            font_regular,
            font_small,
            target_label: target_label.to_string(),
            progress,
            cancel,
            tick: 0,
            stop_rect: RECT { left: w - 114, top: h - 72, right: w - 22, bottom: h - 42 },
            stop_hover: false,
        }));

        let title = to_wide("Analyzing Disk Space...");
        let Ok(dlg) = CreateWindowExW(
            windows::Win32::UI::WindowsAndMessaging::WS_EX_DLGMODALFRAME,
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                windows::Win32::UI::WindowsAndMessaging::WS_POPUP.0
                    | windows::Win32::UI::WindowsAndMessaging::WS_CAPTION.0
                    | windows::Win32::UI::WindowsAndMessaging::WS_SYSMENU.0,
            ),
            x,
            y,
            w,
            h,
            Some(parent),
            None,
            Some(hinst),
            Some(data as *const _),
        ) else {
            drop(Box::from_raw(data));
            return None;
        };

        let dark_val: i32 = if dark_mode { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            dlg,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = ShowWindow(dlg, SW_SHOW);
        Some(dlg)
    }
}

unsafe extern "system" fn scan_popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == WM_CREATE {
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            return LRESULT(0);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ScanPopupData;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let data = &mut *ptr;

        match msg {
            WM_APP_SCAN_TICK => {
                data.tick = wparam.0 as u32;
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            WM_SETCURSOR => {
                if data.stop_hover {
                    SetCursor(LoadCursorW(None, IDC_HAND).ok());
                    return LRESULT(1);
                }
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let hov = x >= data.stop_rect.left
                    && x <= data.stop_rect.right
                    && y >= data.stop_rect.top
                    && y <= data.stop_rect.bottom;
                if hov != data.stop_hover {
                    data.stop_hover = hov;
                    let _ = InvalidateRect(Some(hwnd), Some(&data.stop_rect), false);
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if x >= data.stop_rect.left
                    && x <= data.stop_rect.right
                    && y >= data.stop_rect.top
                    && y <= data.stop_rect.bottom
                {
                    data.cancel.store(true, Ordering::Relaxed);
                }
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                if wparam.0 as u16 == 0x1B {
                    data.cancel.store(true, Ordering::Relaxed);
                }
                return LRESULT(0);
            }
            m if m == windows::Win32::UI::WindowsAndMessaging::WM_CLOSE => {
                data.cancel.store(true, Ordering::Relaxed);
                return LRESULT(0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let pal = data.theme.palette();

                let bg_b = CreateSolidBrush(pal.chrome_bg);
                FillRect(hdc, &rc, bg_b);
                let _ = DeleteObject(bg_b.into());

                SetBkMode(hdc, TRANSPARENT);
                let old_f = SelectObject(hdc, data.font_bold.into());
                SetTextColor(hdc, pal.text_main);
                let mut ttl_w = to_wide(&format!("Analyzing {}", data.target_label));
                let mut ttl_rc = RECT { left: 20, top: 14, right: rc.right - 20, bottom: 38 };
                DrawTextW(hdc, &mut ttl_w, &mut ttl_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

                // Animated rounded progress bar
                let bar_rc = RECT { left: 20, top: 46, right: rc.right - 20, bottom: 60 };
                let tb = CreateSolidBrush(pal.track_bg);
                let tp = CreatePen(PS_SOLID, 1, pal.border);
                let otb = SelectObject(hdc, tb.into());
                let otp = SelectObject(hdc, tp.into());
                let _ = RoundRect(hdc, bar_rc.left, bar_rc.top, bar_rc.right, bar_rc.bottom, 7, 7);
                SelectObject(hdc, otb);
                SelectObject(hdc, otp);
                let _ = DeleteObject(tb.into());
                let _ = DeleteObject(tp.into());

                let track_w = (bar_rc.right - bar_rc.left - 2).max(1);
                let seg_w = (track_w / 3).max(40);
                let offset = ((data.tick as i32) * 18) % (track_w + seg_w);
                let seg_l = (bar_rc.left + 1 + offset - seg_w).max(bar_rc.left + 1);
                let seg_r = (bar_rc.left + 1 + offset).min(bar_rc.right - 1);
                if seg_r > seg_l + 4 {
                    let fb = CreateSolidBrush(pal.accent);
                    let fp = CreatePen(PS_SOLID, 1, pal.accent);
                    let ofb = SelectObject(hdc, fb.into());
                    let ofp = SelectObject(hdc, fp.into());
                    let _ = RoundRect(hdc, seg_l, bar_rc.top + 1, seg_r, bar_rc.bottom - 1, 6, 6);
                    SelectObject(hdc, ofb);
                    SelectObject(hdc, ofp);
                    let _ = DeleteObject(fb.into());
                    let _ = DeleteObject(fp.into());
                }

                // Live scan stats
                let (files, dirs, bytes, _) = data.progress.snapshot();
                SelectObject(hdc, data.font_small.into());
                SetTextColor(hdc, pal.text_muted);
                let mut st_w = to_wide(&format!(
                    "{} files · {} folders · {}",
                    format_count(files),
                    format_count(dirs),
                    format_bytes(bytes)
                ));
                let mut st_rc = RECT {
                    left: 20,
                    top: data.stop_rect.top,
                    right: data.stop_rect.left - 12,
                    bottom: data.stop_rect.bottom,
                };
                DrawTextW(hdc, &mut st_w, &mut st_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

                // Stop button
                let sb_col = if data.stop_hover { rgb(239, 68, 68) } else { pal.btn_bg };
                let sbr = CreateSolidBrush(sb_col);
                let spn = CreatePen(PS_SOLID, 1, if data.stop_hover { rgb(239, 68, 68) } else { pal.border });
                let osb = SelectObject(hdc, sbr.into());
                let osp = SelectObject(hdc, spn.into());
                let _ = RoundRect(
                    hdc,
                    data.stop_rect.left,
                    data.stop_rect.top,
                    data.stop_rect.right,
                    data.stop_rect.bottom,
                    7,
                    7,
                );
                SelectObject(hdc, osb);
                SelectObject(hdc, osp);
                let _ = DeleteObject(sbr.into());
                let _ = DeleteObject(spn.into());

                SelectObject(hdc, data.font_regular.into());
                SetTextColor(hdc, if data.stop_hover { rgb(255, 255, 255) } else { pal.text_main });
                let mut stop_w = to_wide("Stop");
                let mut stop_rc = data.stop_rect;
                DrawTextW(hdc, &mut stop_w, &mut stop_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                SelectObject(hdc, old_f);
                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
            WM_DESTROY => {
                drop(Box::from_raw(ptr));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

unsafe fn append_owner_item(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    state: &mut AppState,
    id: u16,
    label: &str,
    shortcut: &'static str,
    enabled: bool,
) {
    let idx = state.popup_entries.len();
    state.popup_entries.push(PopupEntry {
        label: label.to_string(),
        shortcut,
        enabled,
        is_sep: false,
    });
    let flags = MF_OWNERDRAW
        | if enabled {
            Default::default()
        } else {
            windows::Win32::UI::WindowsAndMessaging::MF_DISABLED
                | windows::Win32::UI::WindowsAndMessaging::MF_GRAYED
        };
    unsafe {
        let _ = AppendMenuW(menu, flags, id as usize, PCWSTR(idx as *const u16));
    }
}

unsafe fn append_owner_sep(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    state: &mut AppState,
) {
    let idx = state.popup_entries.len();
    state.popup_entries.push(PopupEntry {
        label: String::new(),
        shortcut: "",
        enabled: false,
        is_sep: true,
    });
    unsafe {
        let _ = AppendMenuW(
            menu,
            MF_OWNERDRAW
                | windows::Win32::UI::WindowsAndMessaging::MF_DISABLED
                | windows::Win32::UI::WindowsAndMessaging::MF_GRAYED,
            0,
            PCWSTR(idx as *const u16),
        );
    }
}

unsafe fn style_popup_bg(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    dark: bool,
) -> HBRUSH {
    unsafe {
        let brush = CreateSolidBrush(if dark { rgb(30, 35, 44) } else { rgb(255, 255, 255) });
        let mi = windows::Win32::UI::WindowsAndMessaging::MENUINFO {
            cbSize: std::mem::size_of::<windows::Win32::UI::WindowsAndMessaging::MENUINFO>() as u32,
            fMask: windows::Win32::UI::WindowsAndMessaging::MIM_BACKGROUND,
            hbrBack: brush,
            ..Default::default()
        };
        let _ = windows::Win32::UI::WindowsAndMessaging::SetMenuInfo(menu, &mi);
        brush
    }
}

unsafe fn show_menu_popup(hwnd: HWND, state: &mut AppState, menu_idx: usize, client_x: i32) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        state.popup_entries.clear();

        let can_analyze = !state.scanning && state.active_target_path().is_some();
        let has_path = state.active_fs_path().is_some();
        let can_del = !state.viewing_computer
            && state
                .tree
                .as_ref()
                .zip(state.selected_node)
                .is_some_and(|(t, s)| s != t.root);

        match menu_idx {
            0 => {
                append_owner_item(menu, state, IDM_ANALYZE, "Analyze Selected", "A", can_analyze);
                append_owner_item(menu, state, IDM_BROWSE, "Browse Folder...", "", !state.scanning);
                append_owner_item(menu, state, IDM_EXPORT_CSV, "Export CSV...", "", state.tree.is_some());
                append_owner_item(menu, state, IDM_REFRESH, "Refresh Drives", "F5", true);
                append_owner_sep(menu, state);
                append_owner_item(menu, state, IDM_EXIT, "Exit", "", true);
            }
            1 => {
                append_owner_item(menu, state, IDM_COPY_PATH, "Copy Path", "", has_path);
                append_owner_item(menu, state, IDM_PROPERTIES, "Properties", "P", has_path);
                append_owner_sep(menu, state);
                append_owner_item(menu, state, IDM_DELETE, "Delete (Recycle Bin)", "D", can_del);
                append_owner_item(menu, state, IDM_DELETE_PERM, "Delete Permanently", "", can_del);
            }
            2 => {
                append_owner_item(menu, state, IDM_HOME, "Home (Drives)", "H", !state.viewing_computer);
                append_owner_item(menu, state, IDM_BACK, "Back", "B", !state.viewing_computer);
                append_owner_item(menu, state, IDM_TOGGLE_CHART, "Show / Hide Storage Chart", "", true);
                append_owner_sep(menu, state);

                // Sort Drives submenu
                if let Ok(sort_sub) = CreatePopupMenu() {
                    let sort_items = [
                        (IDM_SORT_LETTER, DriveSortOrder::NameAsc, "Drive Letter (C, D, E)"),
                        (IDM_SORT_AVAIL_DESC, DriveSortOrder::AvailableDesc, "Available (Largest -> Lowest)"),
                        (IDM_SORT_AVAIL_ASC, DriveSortOrder::AvailableAsc, "Available (Lowest -> Largest)"),
                        (IDM_SORT_USED_DESC, DriveSortOrder::UsedDesc, "Used (Largest -> Lowest)"),
                        (IDM_SORT_TOTAL_DESC, DriveSortOrder::TotalDesc, "Total Capacity"),
                    ];
                    for (id, ord, lbl) in sort_items {
                        let prefix = if state.drive_sort == ord { "✓  " } else { "    " };
                        append_owner_item(sort_sub, state, id, &format!("{}{}", prefix, lbl), "", true);
                    }
                    let _ = style_popup_bg(sort_sub, state.dark_mode);
                    let idx = state.popup_entries.len();
                    state.popup_entries.push(PopupEntry {
                        label: "Sort Drives".to_string(),
                        shortcut: "▸",
                        enabled: true,
                        is_sep: false,
                    });
                    let _ = AppendMenuW(
                        menu,
                        MF_OWNERDRAW | windows::Win32::UI::WindowsAndMessaging::MF_POPUP,
                        sort_sub.0 as usize,
                        PCWSTR(idx as *const u16),
                    );
                }

                // Theme submenu
                if let Ok(theme_sub) = CreatePopupMenu() {
                    let theme_items = [
                        (IDM_THEME_SLATE, AppTheme::MidnightSlate),
                        (IDM_THEME_CYBER, AppTheme::CyberNeon),
                        (IDM_THEME_NORDIC, AppTheme::NordicFrost),
                        (IDM_THEME_EMERALD, AppTheme::EmeraldForest),
                        (IDM_THEME_DAYLIGHT, AppTheme::CleanDaylight),
                    ];
                    for (id, t) in theme_items {
                        let prefix = if state.theme == t { "✓  " } else { "    " };
                        append_owner_item(theme_sub, state, id, &format!("{}{}", prefix, t.label()), "", true);
                    }
                    let _ = style_popup_bg(theme_sub, state.dark_mode);
                    let idx = state.popup_entries.len();
                    state.popup_entries.push(PopupEntry {
                        label: "Theme".to_string(),
                        shortcut: "▸",
                        enabled: true,
                        is_sep: false,
                    });
                    let _ = AppendMenuW(
                        menu,
                        MF_OWNERDRAW | windows::Win32::UI::WindowsAndMessaging::MF_POPUP,
                        theme_sub.0 as usize,
                        PCWSTR(idx as *const u16),
                    );
                }
            }
            _ => {
                append_owner_item(menu, state, IDM_ABOUT, "About", "F1", true);
            }
        }

        let bg_brush = style_popup_bg(menu, state.dark_mode);
        let mut pt = windows::Win32::Foundation::POINT {
            x: client_x,
            y: MENUBAR_H,
        };
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut pt);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_RIGHTBUTTON, pt.x, pt.y, Some(0), hwnd, None);
        let _ = DestroyMenu(menu);
        let _ = DeleteObject(bg_brush.into());
    }
}

unsafe fn show_context_menu(hwnd: HWND, state: &mut AppState) {
    unsafe {
        let mut pt = windows::Win32::Foundation::POINT::default();
        if GetCursorPos(&mut pt).is_err() {
            return;
        }
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        state.popup_entries.clear();

        let can_del = !state.viewing_computer
            && state
                .tree
                .as_ref()
                .zip(state.selected_node)
                .is_some_and(|(t, s)| s != t.root);
        if can_del {
            append_owner_item(menu, state, IDM_DELETE, "Delete (Recycle Bin)", "Del", true);
            append_owner_item(menu, state, IDM_DELETE_PERM, "Delete Permanently", "Shift+Del", true);
            append_owner_sep(menu, state);
        }

        append_owner_item(menu, state, IDM_OPEN_ITEM, "Open", "", true);
        append_owner_item(menu, state, IDM_EXPLORER, "Open in Explorer", "E", true);
        append_owner_item(menu, state, IDM_ANALYZE, "Analyze", "A", !state.scanning);
        append_owner_item(menu, state, IDM_CMD, "Command Prompt", "C", true);
        append_owner_item(menu, state, IDM_PROPERTIES, "Properties", "P", true);

        let bg_brush = style_popup_bg(menu, state.dark_mode);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_RIGHTBUTTON, pt.x, pt.y, Some(0), hwnd, None);
        let _ = DestroyMenu(menu);
        let _ = DeleteObject(bg_brush.into());
    }
}
