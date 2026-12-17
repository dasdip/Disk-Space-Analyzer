#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::path::{Path, PathBuf};

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect,
    InvalidateRect, RoundRect, SelectObject, SetBkMode, SetTextColor, DrawTextW,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_BOLD, FW_NORMAL, HFONT,
    PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    REG_DWORD, REG_SZ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellExecuteW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, LoadCursorW, LoadIconW, MessageBoxW, PostQuitMessage,
    RegisterClassW, SetCursor, SetWindowLongPtrW, ShowWindow, TranslateMessage, CREATESTRUCTW,
    CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, IDC_ARROW, IDC_HAND, MB_ICONINFORMATION, MB_OK, MSG,
    SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WM_CREATE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WNDCLASSW, WS_CAPTION, WS_OVERLAPPED, WS_SYSMENU,
    WS_VISIBLE,
};

const PAYLOAD_EXE: &[u8] = include_bytes!("../../target/release/disk-space-analyzer.exe");
const APP_VERSION: &str = "1.0.0";

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

fn install_dir_default() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    base.join("Programs").join("DiskSpaceAnalyzer")
}

fn start_menu_lnk_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| {
        PathBuf::from(p)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Disk Space Analyzer.lnk")
    })
}

fn desktop_lnk_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Desktop").join("Disk Space Analyzer.lnk"))
}

unsafe fn create_shortcut(lnk_path: &Path, target_exe: &Path, work_dir: &Path) -> Result<(), String> {
    if let Some(parent) = lnk_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("CoCreateInstance failed: {}", e))?;
        let wtarget = to_wide(&target_exe.to_string_lossy());
        let wdir = to_wide(&work_dir.to_string_lossy());
        let wdesc = to_wide("Disk Space Analyzer - Fast & Lightweight Storage Analyzer");
        link.SetPath(PCWSTR(wtarget.as_ptr())).map_err(|e| e.to_string())?;
        link.SetWorkingDirectory(PCWSTR(wdir.as_ptr())).map_err(|e| e.to_string())?;
        link.SetDescription(PCWSTR(wdesc.as_ptr())).map_err(|e| e.to_string())?;
        link.SetIconLocation(PCWSTR(wtarget.as_ptr()), 0).map_err(|e| e.to_string())?;

        let pf: IPersistFile = link.cast().map_err(|e| e.to_string())?;
        let wlnk = to_wide(&lnk_path.to_string_lossy());
        pf.Save(PCWSTR(wlnk.as_ptr()), true).map_err(|e| e.to_string())?;
    }
    Ok(())
}

unsafe fn reg_set_sz(hkey: HKEY, name: &str, val: &str) {
    let wname = to_wide(name);
    let wval = to_wide(val);
    let bytes = unsafe {
        std::slice::from_raw_parts(wval.as_ptr() as *const u8, wval.len() * 2)
    };
    unsafe {
        let _ = RegSetValueExW(hkey, PCWSTR(wname.as_ptr()), Some(0), REG_SZ, Some(bytes));
    }
}

unsafe fn register_uninstall_entry(install_dir: &Path, exe_path: &Path, uninst_path: &Path) {
    let sub = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DiskSpaceAnalyzer");
    let mut hkey = HKEY::default();
    unsafe {
        if RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), &mut hkey).is_ok() {
            reg_set_sz(hkey, "DisplayName", "Disk Space Analyzer");
            reg_set_sz(hkey, "DisplayVersion", APP_VERSION);
            reg_set_sz(hkey, "Publisher", "Mr. Dipendu Das");
            reg_set_sz(hkey, "DisplayIcon", &exe_path.to_string_lossy());
            reg_set_sz(hkey, "InstallLocation", &install_dir.to_string_lossy());
            reg_set_sz(
                hkey,
                "UninstallString",
                &format!("\"{}\" --uninstall", uninst_path.display()),
            );
            let one: u32 = 1;
            let b1 = std::slice::from_raw_parts(&one as *const u32 as *const u8, 4);
            let wn = to_wide("NoModify");
            let wr = to_wide("NoRepair");
            let _ = RegSetValueExW(hkey, PCWSTR(wn.as_ptr()), Some(0), REG_DWORD, Some(b1));
            let _ = RegSetValueExW(hkey, PCWSTR(wr.as_ptr()), Some(0), REG_DWORD, Some(b1));
            let _ = RegCloseKey(hkey);
        }
    }
}

fn run_uninstall() {
    if let Some(p) = start_menu_lnk_path() {
        let _ = fs::remove_file(p);
    }
    if let Some(p) = desktop_lnk_path() {
        let _ = fs::remove_file(p);
    }
    unsafe {
        let sub = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DiskSpaceAnalyzer");
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()));
    }
    let dir = install_dir_default();
    let _ = fs::remove_file(dir.join("disk-space-analyzer.exe"));
    if let Ok(self_exe) = std::env::current_exe() {
        let cmd = format!(
            "ping 127.0.0.1 -n 2 > nul & del /f /q \"{}\" & rmdir /s /q \"{}\"",
            self_exe.display(),
            dir.display()
        );
        let _ = std::process::Command::new("cmd").args(["/C", &cmd]).spawn();
    }
    unsafe {
        let msg = to_wide("Disk Space Analyzer has been uninstalled.");
        let cap = to_wide("Uninstall Complete");
        MessageBoxW(None, PCWSTR(msg.as_ptr()), PCWSTR(cap.as_ptr()), MB_OK | MB_ICONINFORMATION);
    }
}

struct SetupState {
    font_bold: HFONT,
    font_regular: HFONT,
    font_small: HFONT,
    install_dir: PathBuf,
    start_menu: bool,
    desktop: bool,
    installed: bool,
    status_text: String,
    chk_sm_rect: RECT,
    chk_dt_rect: RECT,
    cancel_rect: RECT,
    install_rect: RECT,
    hover_id: u8, // 0 none, 1 sm, 2 dt, 3 cancel, 4 install
}

impl SetupState {
    fn perform_install(&mut self) {
        if let Err(e) = fs::create_dir_all(&self.install_dir) {
            self.status_text = format!("Failed to create folder: {}", e);
            return;
        }
        let exe_path = self.install_dir.join("disk-space-analyzer.exe");
        if let Err(e) = fs::write(&exe_path, PAYLOAD_EXE) {
            self.status_text = format!("Failed to write executable: {}", e);
            return;
        }
        let uninst_path = self.install_dir.join("uninstall.exe");
        if let Ok(cur) = std::env::current_exe() {
            let _ = fs::copy(&cur, &uninst_path);
        }

        unsafe {
            if self.start_menu {
                if let Some(lnk) = start_menu_lnk_path() {
                    let _ = create_shortcut(&lnk, &exe_path, &self.install_dir);
                }
            }
            if self.desktop {
                if let Some(lnk) = desktop_lnk_path() {
                    let _ = create_shortcut(&lnk, &exe_path, &self.install_dir);
                }
            }
            register_uninstall_entry(&self.install_dir, &exe_path, &uninst_path);
        }

        self.installed = true;
        self.status_text = "Installation complete! Start Menu shortcut created.".to_string();
    }
}

unsafe fn make_font(height: i32, bold: bool) -> HFONT {
    let face = to_wide("Segoe UI");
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
            windows::Win32::Graphics::Gdi::FONT_OUTPUT_PRECISION(0),
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            PCWSTR(face.as_ptr()),
        )
    }
}

fn pt_in(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

unsafe extern "system" fn setup_wnd_proc(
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
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SetupState;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let st = &mut *ptr;

        match msg {
            WM_SETCURSOR => {
                if st.hover_id != 0 {
                    SetCursor(LoadCursorW(None, IDC_HAND).ok());
                    return LRESULT(1);
                }
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let hov = if !st.installed && pt_in(st.chk_sm_rect, x, y) {
                    1
                } else if !st.installed && pt_in(st.chk_dt_rect, x, y) {
                    2
                } else if pt_in(st.cancel_rect, x, y) {
                    3
                } else if pt_in(st.install_rect, x, y) {
                    4
                } else {
                    0
                };
                if hov != st.hover_id {
                    st.hover_id = hov;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if !st.installed && pt_in(st.chk_sm_rect, x, y) {
                    st.start_menu = !st.start_menu;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                } else if !st.installed && pt_in(st.chk_dt_rect, x, y) {
                    st.desktop = !st.desktop;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                } else if pt_in(st.cancel_rect, x, y) {
                    let _ = DestroyWindow(hwnd);
                } else if pt_in(st.install_rect, x, y) {
                    if !st.installed {
                        st.perform_install();
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    } else {
                        let exe = st.install_dir.join("disk-space-analyzer.exe");
                        let verb = to_wide("open");
                        let file = to_wide(&exe.to_string_lossy());
                        ShellExecuteW(
                            None,
                            PCWSTR(verb.as_ptr()),
                            PCWSTR(file.as_ptr()),
                            PCWSTR::null(),
                            PCWSTR::null(),
                            SW_SHOW,
                        );
                        let _ = DestroyWindow(hwnd);
                    }
                }
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                if wparam.0 as u16 == 0x1B {
                    let _ = DestroyWindow(hwnd);
                }
                return LRESULT(0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);

                let bg = rgb(18, 22, 29);
                let card = rgb(26, 32, 42);
                let border = rgb(48, 54, 61);
                let text_main = rgb(230, 237, 243);
                let text_muted = rgb(148, 163, 184);
                let accent = rgb(59, 130, 246);
                let accent_hov = rgb(37, 99, 235);
                let good = rgb(34, 197, 94);

                let bg_b = CreateSolidBrush(bg);
                FillRect(hdc, &rc, bg_b);
                let _ = DeleteObject(bg_b.into());

                SetBkMode(hdc, TRANSPARENT);

                // Header banner
                let hdr_b = CreateSolidBrush(rgb(30, 58, 138));
                let hdr_rc = RECT { left: 0, top: 0, right: rc.right, bottom: 72 };
                FillRect(hdc, &hdr_rc, hdr_b);
                let _ = DeleteObject(hdr_b.into());

                let old_f = SelectObject(hdc, st.font_bold.into());
                SetTextColor(hdc, rgb(255, 255, 255));
                let mut t1 = to_wide(&format!("Disk Space Analyzer  v{}  Setup", APP_VERSION));
                let mut r1 = RECT { left: 20, top: 14, right: rc.right - 20, bottom: 38 };
                DrawTextW(hdc, &mut t1, &mut r1, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                SelectObject(hdc, st.font_small.into());
                SetTextColor(hdc, rgb(219, 234, 254));
                let mut t2 = to_wide("Lightweight Native Windows Storage Analyzer · By Mr. Dipendu Das");
                let mut r2 = RECT { left: 20, top: 38, right: rc.right - 20, bottom: 58 };
                DrawTextW(hdc, &mut t2, &mut r2, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                // Install destination card
                let c_rc = RECT { left: 20, top: 86, right: rc.right - 20, bottom: 144 };
                let cb = CreateSolidBrush(card);
                let cp = CreatePen(PS_SOLID, 1, border);
                let ocb = SelectObject(hdc, cb.into());
                let ocp = SelectObject(hdc, cp.into());
                let _ = RoundRect(hdc, c_rc.left, c_rc.top, c_rc.right, c_rc.bottom, 8, 8);
                SelectObject(hdc, ocb);
                SelectObject(hdc, ocp);
                let _ = DeleteObject(cb.into());
                let _ = DeleteObject(cp.into());

                SelectObject(hdc, st.font_small.into());
                SetTextColor(hdc, text_muted);
                let mut l1 = to_wide("Install Location:");
                let mut lr1 = RECT { left: 32, top: 92, right: rc.right - 32, bottom: 112 };
                DrawTextW(hdc, &mut l1, &mut lr1, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                SelectObject(hdc, st.font_regular.into());
                SetTextColor(hdc, text_main);
                let mut l2 = to_wide(&st.install_dir.to_string_lossy());
                let mut lr2 = RECT { left: 32, top: 114, right: rc.right - 32, bottom: 136 };
                DrawTextW(hdc, &mut l2, &mut lr2, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

                // Checkboxes
                for &(chk_rc, checked, label) in &[
                    (st.chk_sm_rect, st.start_menu, "Create Start Menu icon & shortcut"),
                    (st.chk_dt_rect, st.desktop, "Create Desktop icon & shortcut"),
                ] {
                    let box_rc = RECT {
                        left: chk_rc.left,
                        top: chk_rc.top + 3,
                        right: chk_rc.left + 16,
                        bottom: chk_rc.top + 19,
                    };
                    let bcol = if checked { accent } else { card };
                    let pcol = if checked { accent } else { border };
                    let bb = CreateSolidBrush(bcol);
                    let bp = CreatePen(PS_SOLID, 1, pcol);
                    let ob = SelectObject(hdc, bb.into());
                    let op = SelectObject(hdc, bp.into());
                    let _ = RoundRect(hdc, box_rc.left, box_rc.top, box_rc.right, box_rc.bottom, 4, 4);
                    SelectObject(hdc, ob);
                    SelectObject(hdc, op);
                    let _ = DeleteObject(bb.into());
                    let _ = DeleteObject(bp.into());

                    if checked {
                        SelectObject(hdc, st.font_small.into());
                        SetTextColor(hdc, rgb(255, 255, 255));
                        let mut cw = to_wide("✓");
                        let mut cr = box_rc;
                        DrawTextW(hdc, &mut cw, &mut cr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    }
                    SelectObject(hdc, st.font_regular.into());
                    SetTextColor(hdc, text_main);
                    let mut lw = to_wide(label);
                    let mut lr = RECT { left: box_rc.right + 10, top: chk_rc.top, right: chk_rc.right, bottom: chk_rc.bottom };
                    DrawTextW(hdc, &mut lw, &mut lr, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                }

                // Status message
                if !st.status_text.is_empty() {
                    SelectObject(hdc, st.font_small.into());
                    SetTextColor(hdc, if st.installed { good } else { rgb(248, 113, 113) });
                    let mut sw = to_wide(&st.status_text);
                    let mut sr = RECT { left: 20, top: 214, right: rc.right - 20, bottom: 234 };
                    DrawTextW(hdc, &mut sw, &mut sr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                }

                // Buttons
                let cbg = if st.hover_id == 3 { rgb(45, 55, 72) } else { card };
                let cbr = CreateSolidBrush(cbg);
                let cpn = CreatePen(PS_SOLID, 1, border);
                let oc1 = SelectObject(hdc, cbr.into());
                let op1 = SelectObject(hdc, cpn.into());
                let _ = RoundRect(hdc, st.cancel_rect.left, st.cancel_rect.top, st.cancel_rect.right, st.cancel_rect.bottom, 7, 7);
                SelectObject(hdc, oc1);
                SelectObject(hdc, op1);
                let _ = DeleteObject(cbr.into());
                let _ = DeleteObject(cpn.into());

                SelectObject(hdc, st.font_regular.into());
                SetTextColor(hdc, text_main);
                let mut ctxt = to_wide(if st.installed { "Close" } else { "Cancel" });
                let mut crc = st.cancel_rect;
                DrawTextW(hdc, &mut ctxt, &mut crc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                let ibg = if st.hover_id == 4 { accent_hov } else { accent };
                let ibr = CreateSolidBrush(ibg);
                let ipn = CreatePen(PS_SOLID, 1, ibg);
                let oi1 = SelectObject(hdc, ibr.into());
                let opi = SelectObject(hdc, ipn.into());
                let _ = RoundRect(hdc, st.install_rect.left, st.install_rect.top, st.install_rect.right, st.install_rect.bottom, 7, 7);
                SelectObject(hdc, oi1);
                SelectObject(hdc, opi);
                let _ = DeleteObject(ibr.into());
                let _ = DeleteObject(ipn.into());

                SetTextColor(hdc, rgb(255, 255, 255));
                let mut itxt = to_wide(if st.installed { "Launch App" } else { "Install" });
                let mut irc = st.install_rect;
                DrawTextW(hdc, &mut itxt, &mut irc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                SelectObject(hdc, old_f);
                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
            WM_DESTROY => {
                let _ = DeleteObject(st.font_bold.into());
                let _ = DeleteObject(st.font_regular.into());
                let _ = DeleteObject(st.font_small.into());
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

fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    if std::env::args().any(|a| a.eq_ignore_ascii_case("--uninstall")) {
        run_uninstall();
        unsafe { CoUninitialize(); }
        return;
    }

    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let cls = to_wide("DiskSpaceAnalyzerSetup");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(setup_wnd_proc),
            hInstance: hinst,
            hIcon: LoadIconW(Some(hinst), PCWSTR(1 as *const u16)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let w = 470;
        let h = 326;
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let x = ((sw - w) / 2).max(20);
        let y = ((sh - h) / 2).max(20);

        let st = Box::into_raw(Box::new(SetupState {
            font_bold: make_font(-16, true),
            font_regular: make_font(-14, false),
            font_small: make_font(-12, false),
            install_dir: install_dir_default(),
            start_menu: true,
            desktop: true,
            installed: false,
            status_text: String::new(),
            chk_sm_rect: RECT { left: 22, top: 158, right: 320, bottom: 180 },
            chk_dt_rect: RECT { left: 22, top: 186, right: 320, bottom: 208 },
            cancel_rect: RECT { left: w - 250, top: h - 76, right: w - 160, bottom: h - 44 },
            install_rect: RECT { left: w - 150, top: h - 76, right: w - 22, bottom: h - 44 },
            hover_id: 0,
        }));

        let title = to_wide("Disk Space Analyzer Setup");
        let Ok(hwnd) = CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinst),
            Some(st as *const _),
        ) else {
            CoUninitialize();
            return;
        };

        let dark_val: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = ShowWindow(hwnd, SW_SHOW);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        CoUninitialize();
    }
}
