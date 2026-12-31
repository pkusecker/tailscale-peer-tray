use crate::menu::MenuItemSpec;
use crate::model::{PeerKind, TrayState};
use std::collections::HashMap;
use std::result::Result::Ok;
use std::path::Path;
use windows_sys::core::GUID;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct GdiPlusSession {
    token: usize,
}

impl GdiPlusSession {
    pub fn start() -> Result<Self, String> {
        unsafe {
            let mut token = 0usize;
            let input = GdiplusStartupInput {
                GdiplusVersion: 1,
                DebugEventCallback: 0,
                SuppressBackgroundThread: 0,
                SuppressExternalCodecs: 0,
            };
            let status = GdiplusStartup(&mut token, &input, std::ptr::null_mut());
            if status != 0 {
                return Err(format!("GDI+ 初始化失败（状态码 {}）", status));
            }
            Ok(Self { token })
        }
    }
}

impl Drop for GdiPlusSession {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.token) };
    }
}

const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E200B;
const FONT_STYLE_REGULAR: i32 = 0;
const FONT_STYLE_BOLD: i32 = 1;

const DIRECT_LIGHT: u32 = 0xFF22C55E;
const DIRECT_DARK: u32 = 0xFF15803D;
const RELAY_LIGHT: u32 = 0xFFF59E0B;
const RELAY_DARK: u32 = 0xFFB45309;
const BLUE_LIGHT: u32 = 0xFF3B82F6;
const BLUE_DARK: u32 = 0xFF1D4ED8;
const INACTIVE_LIGHT: u32 = 0xFF64748B;
const INACTIVE_DARK: u32 = 0xFF334155;
const ERROR_LIGHT: u32 = 0xFFEF4444;
const ERROR_DARK: u32 = 0xFFB91C1C;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn brush(color: u32) -> Result<*mut GpBrush, String> {
    unsafe {
        let mut b: *mut GpSolidFill = std::ptr::null_mut();
        if GdipCreateSolidFill(color, &mut b) != 0 || b.is_null() {
            return Err("创建画刷失败".into());
        }
        Ok(b as *mut GpBrush)
    }
}

unsafe fn delete_brush(b: *mut GpBrush) {
    if !b.is_null() {
        GdipDeleteBrush(b);
    }
}

unsafe fn gradient_brush(
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    c1: u32,
    c2: u32,
) -> Result<*mut GpBrush, String> {
    let p1 = PointF { X: x1, Y: y1 };
    let p2 = PointF { X: x2, Y: y2 };
    let mut b: *mut GpLineGradient = std::ptr::null_mut();
    if GdipCreateLineBrush(&p1, &p2, c1, c2, 0, &mut b) != 0 || b.is_null() {
        return Err("创建渐变画刷失败".into());
    }
    Ok(b as *mut GpBrush)
}

unsafe fn rounded_rect_path(size: f32) -> Result<*mut GpPath, String> {
    let mut path: *mut GpPath = std::ptr::null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
        return Err("创建路径失败".into());
    }
    let r = (size * 0.22).max(2.2);
    let d = r * 2.0;
    let x = 0.5f32;
    let y = 0.5f32;
    let w = size - 1.0;
    let h = size - 1.0;
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    Ok(path)
}

unsafe fn draw_glyph(
    g: *mut GpGraphics,
    text: &str,
    font_size: f32,
    center_x: f32,
    center_y: f32,
    size: f32,
    y_offset: f32,
) {
    let family_name = wide("Segoe UI");
    let mut family: *mut GpFontFamily = std::ptr::null_mut();
    if GdipCreateFontFamilyFromName(family_name.as_ptr(), std::ptr::null_mut(), &mut family) != 0 {
        return;
    }
    let mut font: *mut GpFont = std::ptr::null_mut();
    if GdipCreateFont(family, font_size, FONT_STYLE_BOLD, UnitPixel, &mut font) != 0 {
        GdipDeleteFontFamily(family);
        return;
    }
    let mut fmt: *mut GpStringFormat = std::ptr::null_mut();
    GdipCreateStringFormat(0, 0, &mut fmt);
    GdipSetStringFormatAlign(fmt, StringAlignmentCenter);
    GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
    GdipSetStringFormatFlags(fmt, StringFormatFlagsNoClip | StringFormatFlagsNoWrap);
    let white = brush(0xFFFFFFFF).unwrap_or(std::ptr::null_mut());
    let wtext = wide(text);
    let rect = RectF {
        X: center_x - size,
        Y: center_y - size + y_offset,
        Width: size * 2.0,
        Height: size * 2.0,
    };
    if !white.is_null() {
        GdipDrawString(
            g,
            wtext.as_ptr(),
            (wtext.len() - 1) as i32,
            font,
            &rect,
            fmt,
            white,
        );
    }
    delete_brush(white);
    GdipDeleteStringFormat(fmt);
    GdipDeleteFont(font);
    GdipDeleteFontFamily(family);
}

pub struct RenderedBitmap {
    pub bmp: *mut GpBitmap,
    _pixels: Vec<u8>,
}

impl RenderedBitmap {
    pub fn new(size: i32) -> Result<Self, String> {
        Self::with_size(size, size)
    }

    pub fn with_size(w: i32, h: i32) -> Result<Self, String> {
        let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
        unsafe {
            let mut bmp: *mut GpBitmap = std::ptr::null_mut();
            let st = GdipCreateBitmapFromScan0(
                w,
                h,
                w * 4,
                PIXEL_FORMAT_32BPP_PARGB,
                pixels.as_mut_ptr() as *const u8,
                &mut bmp,
            );
            if st != 0 || bmp.is_null() {
                return Err(format!("创建位图失败（{}）", st));
            }
            Ok(Self { bmp, _pixels: pixels })
        }
    }
}

impl Drop for RenderedBitmap {
    fn drop(&mut self) {
        unsafe {
            if !self.bmp.is_null() {
                GdipDisposeImage(self.bmp as *mut GpImage);
            }
        }
    }
}

pub fn render_state_bitmap(state: TrayState, size: i32) -> Result<RenderedBitmap, String> {
    let rb = RenderedBitmap::new(size)?;
    unsafe {
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipGetImageGraphicsContext(rb.bmp as *mut GpImage, &mut g) != 0 || g.is_null() {
            return Err("创建绘图上下文失败".into());
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
        GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
        GdipGraphicsClear(g, 0x00000000);

        let size_f = size as f32;
        let path = rounded_rect_path(size_f)?;

        match state {
            TrayState::Direct => {
                let b = gradient_brush(0.0, 0.0, size_f, size_f, DIRECT_LIGHT, DIRECT_DARK)?;
                GdipFillPath(g, b, path);
                delete_brush(b);
                draw_glyph(g, "P", size_f * 0.68, size_f * 0.5, size_f * 0.5, size_f, -size_f * 0.015);
            }
            TrayState::Relay => {
                let b = gradient_brush(0.0, 0.0, size_f, size_f, RELAY_LIGHT, RELAY_DARK)?;
                GdipFillPath(g, b, path);
                delete_brush(b);
                draw_glyph(g, "R", size_f * 0.68, size_f * 0.5, size_f * 0.5, size_f, -size_f * 0.015);
            }
            TrayState::Mixed => {
                let mut state_id = 0u32;
                GdipSaveGraphics(g, &mut state_id);
                GdipSetClipPath(g, path, CombineModeIntersect);
                let half = size_f * 0.5;
                let left = gradient_brush(0.0, 0.0, half, size_f, DIRECT_LIGHT, DIRECT_DARK)?;
                GdipFillRectangle(g, left, 0.0, 0.0, half + 0.6, size_f);
                delete_brush(left);
                let right = gradient_brush(half, 0.0, size_f, size_f, RELAY_LIGHT, RELAY_DARK)?;
                GdipFillRectangle(g, right, half - 0.3, 0.0, half + 0.3, size_f);
                delete_brush(right);
                GdipRestoreGraphics(g, state_id);

                let mut pen: *mut GpPen = std::ptr::null_mut();
                GdipCreatePen1(
                    0x5FFFFFFF,
                    (size_f * 0.028).max(0.75),
                    UnitPixel,
                    &mut pen,
                );
                let inset = 0.5 + (size_f * 0.22).max(2.2) * 0.75;
                if !pen.is_null() {
                    GdipDrawLine(g, pen, half, inset, half, size_f - inset);
                    GdipDeletePen(pen);
                }
                draw_glyph(g, "P", size_f * 0.44, size_f * 0.26, size_f * 0.5, size_f, -size_f * 0.015);
                draw_glyph(g, "R", size_f * 0.44, size_f * 0.74, size_f * 0.5, size_f, -size_f * 0.015);
            }
            TrayState::NoOnlinePeers => {
                let b = gradient_brush(0.0, 0.0, size_f, size_f, BLUE_LIGHT, BLUE_DARK)?;
                GdipFillPath(g, b, path);
                delete_brush(b);
                draw_glyph(g, "T", size_f * 0.43, size_f * 0.35, size_f * 0.5, size_f, -size_f * 0.015);
                draw_glyph(g, "S", size_f * 0.43, size_f * 0.65, size_f * 0.5, size_f, -size_f * 0.015);
            }
            TrayState::Pending => {
                let b = gradient_brush(0.0, 0.0, size_f, size_f, BLUE_LIGHT, BLUE_DARK)?;
                GdipFillPath(g, b, path);
                delete_brush(b);
                draw_glyph(g, "…", size_f * 0.64, size_f * 0.5, size_f * 0.5, size_f, -size_f * 0.16);
            }
            TrayState::Inactive => {
                let b = gradient_brush(0.0, 0.0, size_f, size_f, INACTIVE_LIGHT, INACTIVE_DARK)?;
                GdipFillPath(g, b, path);
                delete_brush(b);
                draw_glyph(g, "–", size_f * 0.68, size_f * 0.5, size_f * 0.5, size_f, 0.0);
            }
            TrayState::Error => {
                let b = gradient_brush(0.0, 0.0, size_f, size_f, ERROR_LIGHT, ERROR_DARK)?;
                GdipFillPath(g, b, path);
                delete_brush(b);
                draw_glyph(g, "!", size_f * 0.70, size_f * 0.5, size_f * 0.5, size_f, -size_f * 0.01);
            }
        }

        GdipDeletePath(path);
        GdipDeleteGraphics(g);
    }
    Ok(rb)
}

pub fn render_state_hicon(state: TrayState, size: i32) -> Result<HICON, String> {
    let rb = render_state_bitmap(state, size)?;
    unsafe {
        let mut hbm: HBITMAP = std::ptr::null_mut();
        if GdipCreateHBITMAPFromBitmap(rb.bmp, &mut hbm, 0x00000000) != 0 || hbm.is_null() {
            return Err("创建图标位图失败".into());
        }
        let mask: HBITMAP = CreateBitmap(size, size, 1, 1, std::ptr::null());
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: hbm,
        };
        let hicon = CreateIconIndirect(&info);
        if !hbm.is_null() {
            DeleteObject(hbm);
        }
        if !mask.is_null() {
            DeleteObject(mask);
        }
        if hicon.is_null() {
            Err("CreateIconIndirect 失败".into())
        } else {
            Ok(hicon)
        }
    }
}

pub fn dot_color(kind: PeerKind) -> u32 {
    match kind {
        PeerKind::Direct => 0xFF16A34A,
        PeerKind::RelayDerp | PeerKind::RelayPeer => 0xFFD97706,
        PeerKind::Pending => 0xFF2563EB,
        PeerKind::Offline => 0xFF94A3B8,
    }
}

pub fn create_dot_hbitmap(kind: PeerKind) -> HBITMAP {
    let rb = match RenderedBitmap::new(16) {
        Ok(rb) => rb,
        Err(_) => return std::ptr::null_mut(),
    };
    unsafe {
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipGetImageGraphicsContext(rb.bmp as *mut GpImage, &mut g) == 0 && !g.is_null() {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
            GdipGraphicsClear(g, 0x00000000);
            if let Ok(b) = brush(dot_color(kind)) {
                GdipFillEllipse(g, b, 3.5, 3.5, 9.0, 9.0);
                delete_brush(b);
            }
            GdipDeleteGraphics(g);
        }
        let mut hbm: HBITMAP = std::ptr::null_mut();
        GdipCreateHBITMAPFromBitmap(rb.bmp, &mut hbm, 0x00000000);
        hbm
    }
}

pub struct TrayIcons {
    pub state_icons: HashMap<TrayState, HICON>,
    pub dot_bitmaps: HashMap<PeerKind, HBITMAP>,
}

impl TrayIcons {
    pub fn create(size: i32) -> Result<Self, String> {
        let states = [
            TrayState::Direct,
            TrayState::Relay,
            TrayState::Mixed,
            TrayState::NoOnlinePeers,
            TrayState::Pending,
            TrayState::Inactive,
            TrayState::Error,
        ];
        let mut state_icons = HashMap::new();
        for s in states {
            state_icons.insert(s, render_state_hicon(s, size)?);
        }
        let kinds = [
            PeerKind::Direct,
            PeerKind::RelayDerp,
            PeerKind::RelayPeer,
            PeerKind::Pending,
            PeerKind::Offline,
        ];
        let mut dot_bitmaps = HashMap::new();
        for k in kinds {
            dot_bitmaps.insert(k, create_dot_hbitmap(k));
        }
        Ok(Self {
            state_icons,
            dot_bitmaps,
        })
    }
}

impl Drop for TrayIcons {
    fn drop(&mut self) {
        unsafe {
            for (_, h) in self.state_icons.drain() {
                if !h.is_null() {
                    DestroyIcon(h);
                }
            }
            for (_, h) in self.dot_bitmaps.drain() {
                if !h.is_null() {
                    DeleteObject(h);
                }
            }
        }
    }
}

fn measure_text_width(g: *mut GpGraphics, text: &str, font: *const GpFont, fmt: *const GpStringFormat) -> f32 {
    unsafe {
        let w = wide(text);
        let layout = RectF {
            X: 0.0,
            Y: 0.0,
            Width: 4000.0,
            Height: 200.0,
        };
        let mut bbox = RectF {
            X: 0.0,
            Y: 0.0,
            Width: 0.0,
            Height: 0.0,
        };
        GdipMeasureString(
            g,
            w.as_ptr(),
            (w.len() - 1) as i32,
            font,
            &layout,
            fmt,
            &mut bbox,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        bbox.Width
    }
}

pub fn dump_menu_png(items: &[MenuItemSpec], path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{}", e))?;
        }
    }

    unsafe {
        let family_name = wide("Microsoft YaHei UI");
        let mut family: *mut GpFontFamily = std::ptr::null_mut();
        if GdipCreateFontFamilyFromName(family_name.as_ptr(), std::ptr::null_mut(), &mut family) != 0 {
            let fallback = wide("Segoe UI");
            GdipCreateFontFamilyFromName(fallback.as_ptr(), std::ptr::null_mut(), &mut family);
        }
        let mut font_regular: *mut GpFont = std::ptr::null_mut();
        let mut font_bold: *mut GpFont = std::ptr::null_mut();
        GdipCreateFont(family, 15.0, FONT_STYLE_REGULAR, UnitPixel, &mut font_regular);
        GdipCreateFont(family, 15.0, FONT_STYLE_BOLD, UnitPixel, &mut font_bold);

        let mut fmt: *mut GpStringFormat = std::ptr::null_mut();
        GdipCreateStringFormat(0, 0, &mut fmt);
        GdipSetStringFormatAlign(fmt, StringAlignmentNear);
        GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
        GdipSetStringFormatFlags(fmt, StringFormatFlagsNoWrap);

        let measure_rb = RenderedBitmap::new(8)?;
        let mut mg: *mut GpGraphics = std::ptr::null_mut();
        GdipGetImageGraphicsContext(measure_rb.bmp as *mut GpImage, &mut mg);

        let mut max_w: f32 = 220.0;
        let mut total_h: f32 = 10.0;
        for item in items {
            if item.separator {
                total_h += 10.0;
                continue;
            }
            let f = if item.bold { font_bold } else { font_regular };
            let w = measure_text_width(mg, &item.label, f, fmt);
            let item_w = w + 64.0;
            if item_w > max_w {
                max_w = item_w;
            }
            total_h += 28.0;
        }
        GdipDeleteGraphics(mg);

        let width = (max_w.ceil() as i32).max(220);
        let height = total_h.ceil() as i32;
        let rb = RenderedBitmap::with_size(width, height)?;
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipGetImageGraphicsContext(rb.bmp as *mut GpImage, &mut g) != 0 || g.is_null() {
            return Err("创建菜单预览绘图上下文失败".into());
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
        GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);

        let bg = brush(0xFFFFFFFF)?;
        GdipGraphicsClear(g, 0xFFFFFFFF);

        let mut y = 5.0f32;
        let mut text_rect = RectF {
            X: 36.0,
            Y: 0.0,
            Width: width as f32 - 44.0,
            Height: 28.0,
        };
        for item in items {
            if item.separator {
                let sep_b = brush(0xFFE5E7EB)?;
                GdipFillRectangle(g, sep_b, 10.0, y + 4.0, width as f32 - 20.0, 1.0);
                delete_brush(sep_b);
                y += 10.0;
                continue;
            }

            if let Some(dot_kind) = item.dot {
                let b = brush(dot_color(dot_kind))?;
                GdipFillEllipse(g, b, 13.0, y + 9.0, 10.0, 10.0);
                delete_brush(b);
            }
            if item.checked {
                let mut pen: *mut GpPen = std::ptr::null_mut();
                GdipCreatePen1(0xFF111827, 1.6, UnitPixel, &mut pen);
                if !pen.is_null() {
                    GdipDrawLine(g, pen, 14.0, y + 14.0, 17.0, y + 17.0);
                    GdipDrawLine(g, pen, 17.0, y + 17.0, 22.0, y + 11.0);
                    GdipDeletePen(pen);
                }
            }

            let text_color = if item.enabled {
                0xFF111827
            } else if item.label.starts_with("Tailscale ·") {
                0xFF1F2937
            } else {
                0xFF6B7280
            };

            let fg = brush(text_color)?;
            text_rect.Y = y;
            let wtext = wide(&item.label);
            GdipDrawString(
                g,
                wtext.as_ptr(),
                (wtext.len() - 1) as i32,
                if item.bold { font_bold } else { font_regular },
                &text_rect,
                fmt,
                fg,
            );
            delete_brush(fg);

            if !item.children.is_empty() {
                let mut arrow_pen: *mut GpPen = std::ptr::null_mut();
                GdipCreatePen1(0xFF6B7280, 1.5, UnitPixel, &mut arrow_pen);
                if !arrow_pen.is_null() {
                    let ax = width as f32 - 18.0;
                    let ay = y + 14.0;
                    GdipDrawLine(g, arrow_pen, ax, ay - 4.0, ax + 3.0, ay);
                    GdipDrawLine(g, arrow_pen, ax + 3.0, ay, ax, ay + 4.0);
                    GdipDeletePen(arrow_pen);
                }
            }
            y += 28.0;
        }

        GdipDeleteGraphics(g);
        delete_brush(bg);
        GdipDeleteStringFormat(fmt);
        GdipDeleteFont(font_regular);
        GdipDeleteFont(font_bold);
        GdipDeleteFontFamily(family);

        let png_clsid = GUID {
            data1: 0x557CF406,
            data2: 0x1A04,
            data3: 0x11D3,
            data4: [0x9A, 0x73, 0x00, 0x00, 0xF8, 0x1E, 0xF3, 0x2E],
        };
        let wpath = wide(&path.to_string_lossy());
        let st = GdipSaveImageToFile(
            rb.bmp as *mut GpImage,
            wpath.as_ptr(),
            &png_clsid,
            std::ptr::null(),
        );
        if st != 0 {
            return Err(format!("保存 PNG 失败（GDI+ 状态码 {}）", st));
        }
        Ok(())
    }
}

pub fn save_bitmap_png(rb: &RenderedBitmap, path: &Path) -> Result<(), String> {
    unsafe {
        let png_clsid = GUID {
            data1: 0x557CF406,
            data2: 0x1A04,
            data3: 0x11D3,
            data4: [0x9A, 0x73, 0x00, 0x00, 0xF8, 0x1E, 0xF3, 0x2E],
        };
        let wpath = wide(&path.to_string_lossy());
        let st = GdipSaveImageToFile(
            rb.bmp as *mut GpImage,
            wpath.as_ptr(),
            &png_clsid,
            std::ptr::null(),
        );
        if st != 0 {
            return Err(format!("保存 PNG 失败（GDI+ 状态码 {}）", st));
        }
        Ok(())
    }
}

pub fn draw_simple_label(g: *mut GpGraphics, text: &str, x: f32, y: f32, w: f32, color: u32) {
    unsafe {
        let family_name = wide("Microsoft YaHei UI");
        let mut family: *mut GpFontFamily = std::ptr::null_mut();
        if GdipCreateFontFamilyFromName(family_name.as_ptr(), std::ptr::null_mut(), &mut family) != 0 {
            return;
        }
        let mut font: *mut GpFont = std::ptr::null_mut();
        if GdipCreateFont(family, 13.0, FONT_STYLE_REGULAR, UnitPixel, &mut font) == 0 {
            if let Ok(fg) = brush(color) {
                let mut fmt: *mut GpStringFormat = std::ptr::null_mut();
                GdipCreateStringFormat(0, 0, &mut fmt);
                GdipSetStringFormatAlign(fmt, StringAlignmentCenter);
                let wtext = wide(text);
                let rect = RectF { X: x, Y: y, Width: w, Height: 24.0 };
                GdipDrawString(
                    g,
                    wtext.as_ptr(),
                    (wtext.len() - 1) as i32,
                    font,
                    &rect,
                    fmt,
                    fg,
                );
                GdipDeleteStringFormat(fmt);
                delete_brush(fg);
            }
            GdipDeleteFont(font);
        }
        GdipDeleteFontFamily(family);
    }
}

pub fn draw_image_on(rb: &RenderedBitmap, bmp: &RenderedBitmap, x: i32, y: i32, size: i32) {
    unsafe {
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipGetImageGraphicsContext(rb.bmp as *mut GpImage, &mut g) == 0 && !g.is_null() {
            GdipDrawImageRectI(
                g,
                bmp.bmp as *mut GpImage,
                x,
                y,
                size,
                size,
            );
            GdipDeleteGraphics(g);
        }
    }
}

pub fn clear_canvas(rb: &RenderedBitmap, color: u32) {
    unsafe {
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipGetImageGraphicsContext(rb.bmp as *mut GpImage, &mut g) == 0 && !g.is_null() {
            GdipGraphicsClear(g, color);
            GdipDeleteGraphics(g);
        }
    }
}

pub fn draw_label_on(rb: &RenderedBitmap, text: &str, x: f32, y: f32, w: f32, color: u32) {
    unsafe {
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipGetImageGraphicsContext(rb.bmp as *mut GpImage, &mut g) == 0 && !g.is_null() {
            draw_simple_label(g, text, x, y, w, color);
            GdipDeleteGraphics(g);
        }
    }
}
