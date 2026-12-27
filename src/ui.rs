mod dashboard;
use dashboard::{Action, PAGE};
use windows_sys::Win32::{Graphics::Dwm::*, UI::Input::KeyboardAndMouse::*};
const MOUSE_LEAVE: u32 = 0x02a3;
mod demo;
mod draw;
use crate::{
    history::{Cause, History, Sample},
    monitor::{self, wide},
    update,
};
use std::{
    cell::RefCell,
    fs,
    mem::{size_of, zeroed},
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{Controls::Dialogs::*, HiDpi::*, Shell::*, WindowsAndMessaging::*},
};

struct App {
    history: History,
    rx: Receiver<Sample>,
    hover: Action,
    down: Action,
    sort: Cause,
    selected: Option<u64>,
    minutes: u64,
    page: usize,
    scale: f64,
    settings: bool,
    auto: bool,
    demo: bool,
    status: String,
    notice: String,
    update_rx: Option<Receiver<Result<Option<String>, String>>>,
    installed: bool,
    checked: Instant,
}
fn opt_out() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("WhyLag")
        .join("no-auto-update")
}

impl App {
    fn new(scale: f64, demo: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut history = History::default();
        if demo {
            demo::fill(&mut history)
        } else {
            monitor::start(tx)
        }
        let mut a = Self {
            history,
            rx,
            hover: Action::None,
            down: Action::None,
            sort: Cause::Cpu,
            selected: None,
            minutes: 5,
            page: 0,
            scale,
            settings: false,
            auto: !opt_out().exists() && !demo,
            demo,
            status: "Проверка отключена".into(),
            notice: String::new(),
            update_rx: None,
            installed: false,
            checked: Instant::now(),
        };
        if a.auto {
            a.check()
        }
        a
    }
    fn check(&mut self) {
        if self.update_rx.is_some() || self.installed || self.demo {
            return;
        }
        self.status = "Проверка релизов…".into();
        self.checked = Instant::now();
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(update::check());
        });
    }
    fn tick(&mut self) {
        for s in self.rx.try_iter() {
            self.history.push(s);
        }
        if self
            .selected
            .is_some_and(|t| self.history.find(t).is_none())
        {
            self.selected = None
        }
        self.fit();
        self.page = self
            .page
            .min(self.history.events.len().saturating_sub(1) / PAGE);
        if let Some(rx) = &self.update_rx
            && let Ok(result) = rx.try_recv()
        {
            self.update_rx = None;
            self.status = match result {
                Ok(Some(v)) => {
                    self.installed = true;
                    self.notice = format!("{v} установлена. Перезапустите WhyLag.");
                    self.notice.clone()
                }
                Ok(None) => "Установлена последняя версия".into(),
                Err(e) => e,
            };
        }
        if self.auto && self.checked.elapsed() >= Duration::from_secs(6 * 3600) {
            self.check()
        }
    }
    fn point(&self, l: LPARAM) -> (i32, i32) {
        (
            (l as i16 as f64 / self.scale).floor() as i32,
            ((l >> 16) as i16 as f64 / self.scale).floor() as i32,
        )
    }
    fn step(&mut self, delta: isize) {
        let s = &self.history.samples;
        if s.is_empty() || self.settings {
            return;
        }
        let current = self
            .selected
            .and_then(|t| s.iter().position(|p| p.timestamp_ms == t))
            .unwrap_or(s.len() - 1);
        let next = current.saturating_add_signed(delta).min(s.len() - 1);
        self.selected = if delta > 0 && next == s.len() - 1 {
            None
        } else {
            Some(s[next].timestamp_ms)
        };
        self.fit();
    }
    fn fit(&mut self) {
        if let (Some(t), Some(last)) = (self.selected, self.history.samples.back()) {
            let age = last.timestamp_ms.saturating_sub(t);
            if age > self.minutes * 60000 {
                self.minutes = if age <= 300000 { 5 } else { 30 };
            }
        }
    }
    fn apply(&mut self, action: Action) {
        match action {
            Action::Settings => self.settings = !self.settings,
            Action::Back => self.settings = false,
            Action::Auto => {
                let file = opt_out();
                let result = if self.auto {
                    fs::create_dir_all(file.parent().unwrap()).and_then(|_| fs::write(file, b"off"))
                } else {
                    fs::remove_file(file)
                };
                if result.is_ok() {
                    self.auto = !self.auto;
                    if self.auto {
                        self.check()
                    } else if !self.installed {
                        self.status = "Автоматическая проверка отключена".into()
                    }
                } else {
                    self.status = "Не удалось сохранить настройку".into();
                }
            }
            Action::Check => self.check(),
            Action::Span(m) => {
                self.minutes = m;
                self.selected = None;
            }
            Action::Live => {
                self.selected = None;
                self.page = 0;
            }
            Action::Chart(x) => self.chart_click(x),
            Action::Sort(key) => self.sort = key,
            Action::Prev => self.page = self.page.saturating_sub(1),
            Action::Next => self.page += 1,
            Action::Event(i) => {
                if let Some(e) = self.history.events.iter().rev().nth(i) {
                    self.selected = Some(e.peak);
                    self.sort = if e.cause == Cause::Delay {
                        Cause::Cpu
                    } else {
                        e.cause
                    };
                    self.fit();
                }
            }
            _ => (),
        }
        if !self.installed {
            self.notice.clear();
        }
    }
}

thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> R {
    APP.with_borrow_mut(|a| f(a.as_mut().unwrap()))
}
const TRAY: u32 = WM_APP + 10;

fn icon() -> HICON {
    unsafe {
        let icon = LoadIconW(GetModuleHandleW(null()), 1usize as _);
        if icon.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            icon
        }
    }
}
fn tray(hwnd: HWND, op: u32) -> bool {
    unsafe {
        let mut n: NOTIFYICONDATAW = zeroed();
        n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        n.hWnd = hwnd;
        n.uID = 1;
        n.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        n.uCallbackMessage = TRAY;
        n.hIcon = icon();
        let name = wide("WhyLag");
        n.szTip[..name.len()].copy_from_slice(&name);
        Shell_NotifyIconW(op, &n) != 0
    }
}
fn save(hwnd: HWND) {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    let mut path = [0u16; 1024];
    let name = wide("WhyLag.json");
    path[..name.len()].copy_from_slice(&name);
    let ext = wide("json");
    let filter = wide("JSON (*.json)\0*.json\0");
    let mut dialog: OPENFILENAMEW = unsafe { zeroed() };
    dialog.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = hwnd;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = path.as_mut_ptr();
    dialog.nMaxFile = path.len() as u32;
    dialog.lpstrDefExt = ext.as_ptr();
    dialog.Flags = OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST;
    if unsafe { GetSaveFileNameW(&mut dialog) } == 0 {
        return;
    }
    let path =
        OsString::from_wide(&path[..path.iter().position(|v| *v == 0).unwrap_or(path.len())]);
    with_app(|a| {
        let result = serde_json::to_vec(&a.history)
            .map_err(std::io::Error::other)
            .and_then(|data| fs::write(path, data));
        a.notice = if result.is_ok() {
            "Отчёт сохранён".into()
        } else {
            "Не удалось сохранить отчёт".into()
        };
    });
}
fn hide(hwnd: HWND) {
    unsafe {
        if tray(hwnd, NIM_ADD) || tray(hwnd, NIM_MODIFY) {
            ShowWindow(hwnd, SW_HIDE);
        } else {
            ShowWindow(hwnd, SW_MINIMIZE);
        }
    }
}
fn restore(hwnd: HWND) {
    tray(hwnd, NIM_DELETE);
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
    }
}
extern "system" fn wnd(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => with_app(|a| draw::Canvas::paint(hwnd, a.scale, |c| a.draw(c))),
            WM_ERASEBKGND => return 1,
            WM_TIMER => {
                with_app(App::tick);
                if IsWindowVisible(hwnd) != 0 {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            WM_SYSCOMMAND if w & 0xfff0 == SC_MINIMIZE as usize => hide(hwnd),
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
                let (x, y, hit, down) = with_app(|a| {
                    let (x, y) = a.point(l);
                    (x, y, a.hit(x, y), a.down)
                });
                let dragging = matches!(down, Action::Chart(_));
                if msg == WM_MOUSEMOVE {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                    let cursor = match hit {
                        Action::Chart(_) => IDC_CROSS,
                        Action::None => IDC_ARROW,
                        _ => IDC_HAND,
                    };
                    SetCursor(LoadCursorW(null_mut(), cursor));
                    let changed = with_app(|a| {
                        let old = a.hover;
                        a.hover = hit;
                        if dragging {
                            let selected = a.selected;
                            a.chart_click(x);
                            return selected != a.selected;
                        }
                        old != hit && !matches!((old, hit), (Action::Chart(_), Action::Chart(_)))
                    });
                    if changed {
                        InvalidateRect(hwnd, null(), 0);
                    }
                } else if msg == WM_LBUTTONDOWN {
                    SetCapture(hwnd);
                    with_app(|a| {
                        a.down = hit;
                        if matches!(hit, Action::Chart(_)) {
                            a.apply(hit)
                        }
                    });
                    InvalidateRect(hwnd, null(), 0);
                } else {
                    ReleaseCapture();
                    if dragging {
                        with_app(|a| a.chart_click(x))
                    } else if down == hit {
                        match hit {
                            Action::Tray => hide(hwnd),
                            Action::Save => save(hwnd),
                            _ => with_app(|a| a.apply(hit)),
                        }
                    }
                    with_app(|a| a.hover = a.hit(x, y));
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            WM_CAPTURECHANGED => with_app(|a| a.down = Action::None),
            MOUSE_LEAVE => {
                with_app(|a| a.hover = Action::None);
                InvalidateRect(hwnd, null(), 0);
            }
            WM_KEYDOWN if w == 27 || w == 37 || w == 39 => {
                with_app(|a| match w {
                    37 => a.step(-1),
                    39 => a.step(1),
                    _ if a.settings => a.apply(Action::Back),
                    _ => a.apply(Action::Live),
                });
                InvalidateRect(hwnd, null(), 0);
            }
            TRAY if l as u32 == WM_LBUTTONUP || l as u32 == WM_RBUTTONUP => restore(hwnd),
            WM_CLOSE => {
                if let Ok(_lock) = update::INSTALL.try_lock() {
                    DestroyWindow(hwnd);
                } else {
                    with_app(|a| a.notice = "Идёт установка. Закройте окно через секунду.".into());
                }
            }
            WM_DESTROY => {
                tray(hwnd, NIM_DELETE);
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
    }
    0
}

pub fn run() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let demo = std::env::args_os().any(|a| a == "--demo");
        let class = wide(if demo { "WhyLag.Demo" } else { "WhyLag.Main" });
        let guard = CreateMutexW(null(), 0, class.as_ptr());
        if !guard.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let other = FindWindowW(class.as_ptr(), null());
            if !other.is_null() {
                restore(other)
            }
            return;
        }
        let _graphics = draw::Graphics::start();
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hIcon: icon(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..zeroed()
        };
        RegisterClassW(&wc);
        let mut area = zeroed::<RECT>();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
        let (aw, ah) = (area.right - area.left, area.bottom - area.top);
        let scale = (GetDpiForSystem() as f64 / 96.)
            .min((aw - 22) as f64 / 1080.)
            .min((ah - 54) as f64 / 748.)
            .max(0.55);
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: (1080. * scale).round() as i32,
            bottom: (748. * scale).round() as i32,
        };
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        AdjustWindowRect(&mut rc, style, 0);
        let (width, height) = (rc.right - rc.left, rc.bottom - rc.top);
        APP.with_borrow_mut(|a| *a = Some(App::new(scale, demo)));
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("WhyLag").as_ptr(),
            style,
            area.left + (aw - width) / 2,
            area.top + (ah - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&1i32 as *const i32).cast(),
            4,
        );
        SetTimer(hwnd, 1, 1000, None);
        ShowWindow(hwnd, SW_SHOW);
        let mut msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !guard.is_null() {
            CloseHandle(guard);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn event_opens_the_corresponding_track_and_keyboard_steps() {
        let mut a = App::new(1.0, true);
        a.apply(Action::Span(1));
        a.apply(a.hit(801, 535));
        assert_eq!(a.sort, Cause::Disk);
        assert_eq!(a.minutes, 5);
        let peak = a.selected.unwrap();
        assert_eq!(a.history.find(peak).unwrap().disk, Some(99.));
        a.step(-1);
        assert_eq!(a.selected, Some(peak - 1000));
        a.step(1);
        assert_eq!(a.selected, Some(peak));
        a.apply(a.hit(412, 22));
        assert_eq!(a.selected, None);
    }
    #[test]
    fn chart_clamps_drag_and_settings_hide_the_plot() {
        let mut a = App::new(1.0, true);
        a.chart_click(-10);
        assert_eq!(
            a.selected,
            Some(a.history.samples.front().unwrap().timestamp_ms)
        );
        a.chart_click(2000);
        assert_eq!(
            a.selected,
            Some(a.history.samples.back().unwrap().timestamp_ms)
        );
        a.apply(a.hit(906, 23));
        assert!(a.settings);
        assert_eq!(a.hit(640, 170), Action::None);
        a.apply(a.hit(100, 86));
        assert!(!a.settings);
        assert!(matches!(a.hit(640, 170), Action::Chart(_)));
    }
}
