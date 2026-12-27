use super::GetClientRect;
use crate::monitor::wide;
use std::{collections::HashMap, mem::zeroed};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*};

use windows_sys::Win32::Graphics::GdiPlus::*;
pub const BG: u32 = 0x17181a;
pub const PANEL: u32 = 0x202124;
pub const EDGE: u32 = 0x36383c;
pub const TXT: u32 = 0xf0f0ef;
pub const SUB: u32 = 0xb3b6bc;
pub const MUTED: u32 = 0x92979e;
pub const ACCENT: u32 = 0xff994f;
pub const SELECT: u32 = 0x413125;
pub const TRACK: u32 = 0x141517;
pub const GRID: u32 = 0x292b2e;
pub const GREEN: u32 = 0x82c9a0;
pub const RED: u32 = 0xff786d;

pub struct Graphics(usize);
impl Graphics {
    pub fn start() -> Self {
        let mut token = 0;
        unsafe {
            let init = GdiplusStartupInput {
                GdiplusVersion: 1,
                SuppressExternalCodecs: 1,
                ..zeroed()
            };
            GdiplusStartup(&mut token, &init, std::ptr::null_mut());
        }
        Self(token)
    }
}
impl Drop for Graphics {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                GdiplusShutdown(self.0);
            }
        }
    }
}
fn rgb(c: u32) -> u32 {
    c.swap_bytes() >> 8
}

pub struct Canvas {
    dc: HDC,
    scale: f64,
    fonts: HashMap<(i32, bool, bool), HFONT>,
}

impl Canvas {
    pub fn paint(hwnd: HWND, scale: f64, draw: impl FnOnce(&mut Canvas)) {
        unsafe {
            let mut ps = zeroed();
            let screen = BeginPaint(hwnd, &mut ps);
            let mut rc = zeroed();
            GetClientRect(hwnd, &mut rc);
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, rc.right, rc.bottom);
            let old = SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT as i32);
            let mut c = Self {
                dc,
                scale,
                fonts: HashMap::new(),
            };
            c.rect(0, 0, 1100, 800, 0, BG);
            draw(&mut c);
            BitBlt(screen, 0, 0, rc.right, rc.bottom, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            for f in c.fonts.values() {
                DeleteObject(*f);
            }
            EndPaint(hwnd, &ps);
        }
    }
    fn px(&self, n: i32) -> i32 {
        (n as f64 * self.scale).round() as i32
    }
    pub fn rect(&self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        unsafe {
            let b = CreateSolidBrush(rgb(color));
            if r == 0 {
                let area = RECT {
                    left: self.px(x),
                    top: self.px(y),
                    right: self.px(x + w),
                    bottom: self.px(y + h),
                };
                FillRect(self.dc, &area, b);
                DeleteObject(b);
                return;
            }
            let old = SelectObject(self.dc, b);
            let p = SelectObject(self.dc, GetStockObject(NULL_PEN));
            RoundRect(
                self.dc,
                self.px(x),
                self.px(y),
                self.px(x + w),
                self.px(y + h),
                self.px(2 * r),
                self.px(2 * r),
            );
            SelectObject(self.dc, p);
            SelectObject(self.dc, old);
            DeleteObject(b);
        }
    }
    pub fn line(&self, points: &[(i32, i32)], width: i32, color: u32) {
        if points.is_empty() {
            return;
        }
        let mut pts: Vec<_> = points
            .iter()
            .map(|&(x, y)| POINT {
                x: self.px(x),
                y: self.px(y),
            })
            .collect();
        if pts.len() == 1 {
            pts.push(POINT {
                x: pts[0].x + 1,
                y: pts[0].y,
            });
        }
        unsafe {
            let p = CreatePen(PS_SOLID, self.px(width).max(1), rgb(color));
            let old = SelectObject(self.dc, p);
            Polyline(self.dc, pts.as_ptr(), pts.len() as i32);
            SelectObject(self.dc, old);
            DeleteObject(p);
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, x: i32, y: i32, w: i32, size: i32, color: u32, bold: bool, label: &str) {
        self.print(x, y, w, size, color, bold, label, DT_LEFT);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn print(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        size: i32,
        color: u32,
        bold: bool,
        label: &str,
        align: u32,
    ) {
        self.typeset(x, y, w, size, color, bold, label, align, false);
    }
    pub fn number(&mut self, x: i32, y: i32, w: i32, size: i32, color: u32, label: &str) {
        self.typeset(x, y, w, size, color, false, label, DT_RIGHT, true)
    }
    #[allow(clippy::too_many_arguments)]
    fn typeset(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        size: i32,
        color: u32,
        bold: bool,
        label: &str,
        align: u32,
        mono: bool,
    ) {
        unsafe {
            let height = self.px(size);
            let font = *self.fonts.entry((height, bold, mono)).or_insert_with(|| {
                CreateFontW(
                    -height,
                    0,
                    0,
                    0,
                    if bold { 600 } else { 400 },
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    wide(if mono { "Consolas" } else { "Segoe UI" }).as_ptr(),
                )
            });
            let old = SelectObject(self.dc, font);
            SetTextColor(self.dc, rgb(color));
            let mut r = RECT {
                left: self.px(x),
                top: self.px(y - 3),
                right: self.px(x + w),
                bottom: self.px(y + size + 3),
            };
            DrawTextW(
                self.dc,
                wide(label).as_ptr(),
                -1,
                &mut r,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align,
            );
            SelectObject(self.dc, old);
        }
    }

    pub fn rule(&self, x: i32, y: i32, w: i32, color: u32) {
        self.line(&[(x, y), (x + w, y)], 1, color)
    }
    pub fn divider(&self, x: i32, y: i32, h: i32, color: u32) {
        self.line(&[(x, y), (x, y + h)], 1, color)
    }
    pub fn trace(&self, points: &[(i32, i32)], bottom: i32, color: u32) {
        let Some(&(x, y)) = points.first() else {
            return;
        };
        if points.len() < 2 {
            self.rect(x - 2, y - 2, 5, 5, 2, color);
            return;
        }
        let mut pts: Vec<_> = points
            .iter()
            .map(|&(x, y)| Point {
                X: self.px(x),
                Y: self.px(y),
            })
            .collect();
        unsafe {
            let mut g = std::ptr::null_mut();
            if GdipCreateFromHDC(self.dc, &mut g) != 0 {
                self.line(points, 1, color);
                return;
            }
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let mut brush = std::ptr::null_mut();
            let n = pts.len();
            if GdipCreateSolidFill(0x38000000 | color, &mut brush) == 0 {
                pts.push(Point {
                    X: pts[n - 1].X,
                    Y: self.px(bottom),
                });
                pts.push(Point {
                    X: pts[0].X,
                    Y: self.px(bottom),
                });
                GdipFillPolygonI(
                    g,
                    brush.cast(),
                    pts.as_ptr(),
                    pts.len() as i32,
                    FillModeAlternate,
                );
                GdipDeleteBrush(brush.cast());
            }
            let mut pen = std::ptr::null_mut();
            if GdipCreatePen1(
                0xff000000 | color,
                1.45 * self.scale as f32,
                UnitPixel,
                &mut pen,
            ) == 0
            {
                GdipDrawLinesI(g, pen, pts.as_ptr(), n as i32);
                GdipDeletePen(pen);
            }
            GdipDeleteGraphics(g);
        }
    }
}
