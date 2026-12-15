use std::ffi::c_void;
use std::io;
use std::mem::zeroed;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BeginPaint,
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DT_LEFT,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, EndPaint, FillRect,
    GetTextExtentPoint32W, HBITMAP, HDC, HFONT, HGDIOBJ, IntersectClipRect, PAINTSTRUCT, RestoreDC,
    SRCCOPY, SaveDC, SelectObject, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
};
use windows_sys::Win32::UI::Controls::{
    DTT_COMPOSITED, DTT_TEXTCOLOR, DTTOPTS, DrawThemeTextEx, HTHEME,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowRect, ULW_ALPHA, UpdateLayeredWindow,
};

use crate::config::{Rgb, Rgba};

use super::{App, PAD};

pub(super) fn color(rgb: Rgb) -> COLORREF {
    rgb.red as COLORREF | ((rgb.green as COLORREF) << 8) | ((rgb.blue as COLORREF) << 16)
}

pub(super) struct CandidateSurface {
    dc: HDC,
    bitmap: HBITMAP,
    previous_bitmap: HGDIOBJ,
    previous_font: HGDIOBJ,
    bits: *mut c_void,
}

impl CandidateSurface {
    pub(super) unsafe fn new(width: i32, height: i32, font: HFONT) -> io::Result<Self> {
        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        if dc.is_null() {
            return Err(io::Error::last_os_error());
        }

        let bitmap_info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = null_mut();
        let bitmap =
            unsafe { CreateDIBSection(dc, &bitmap_info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
        if bitmap.is_null() || bits.is_null() {
            let error = io::Error::last_os_error();
            unsafe {
                if !bitmap.is_null() {
                    DeleteObject(bitmap as HGDIOBJ);
                }
                DeleteDC(dc);
            }
            return Err(error);
        }

        let previous_bitmap = unsafe { SelectObject(dc, bitmap as HGDIOBJ) };
        if previous_bitmap.is_null() {
            let error = io::Error::last_os_error();
            unsafe {
                DeleteObject(bitmap as HGDIOBJ);
                DeleteDC(dc);
            }
            return Err(error);
        }

        let previous_font = unsafe { SelectObject(dc, font as HGDIOBJ) };
        if previous_font.is_null() {
            let error = io::Error::last_os_error();
            unsafe {
                SelectObject(dc, previous_bitmap);
                DeleteObject(bitmap as HGDIOBJ);
                DeleteDC(dc);
            }
            return Err(error);
        }
        unsafe { SetBkMode(dc, TRANSPARENT as i32) };

        Ok(Self {
            dc,
            bitmap,
            previous_bitmap,
            previous_font,
            bits,
        })
    }
}

impl Drop for CandidateSurface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous_font);
            SelectObject(self.dc, self.previous_bitmap);
            DeleteObject(self.bitmap as HGDIOBJ);
            DeleteDC(self.dc);
        }
    }
}

pub(super) unsafe fn fill_input_background(dc: HDC, client: &RECT, app: &App) {
    unsafe { FillRect(dc, client, app.window_border_brush) };

    let border_weight = app.layout.border_weight;
    let window = RECT {
        left: client.left + border_weight,
        top: client.top + border_weight,
        right: client.right - border_weight,
        bottom: client.bottom,
    };
    unsafe { FillRect(dc, &window, app.background_brush) };

    let input = RECT {
        left: border_weight + PAD,
        top: border_weight + app.layout.input_vertical_padding,
        right: client.right - border_weight - PAD,
        bottom: border_weight + app.layout.input_vertical_padding + app.layout.edit_height,
    };
    unsafe { FillRect(dc, &input, app.input_border_brush) };

    let input_background = RECT {
        left: input.left + border_weight,
        top: input.top + border_weight,
        right: input.right - border_weight,
        bottom: input.bottom - border_weight,
    };
    unsafe { FillRect(dc, &input_background, app.input_brush) };
}

pub(super) unsafe fn paint_input(hwnd: HWND, app: &App) {
    let mut paint: PAINTSTRUCT = unsafe { zeroed() };
    let target_dc = unsafe { BeginPaint(hwnd, &mut paint) };
    let mut client: RECT = unsafe { zeroed() };
    unsafe { GetClientRect(hwnd, &mut client) };
    let width = client.right.max(1);
    let height = client.bottom.max(1);

    let dc = unsafe { CreateCompatibleDC(target_dc) };
    let bitmap = unsafe { CreateCompatibleBitmap(target_dc, width, height) };
    let old_bitmap = unsafe { SelectObject(dc, bitmap as HGDIOBJ) };
    let old_font = unsafe { SelectObject(dc, app.font as HGDIOBJ) };
    unsafe {
        fill_input_background(dc, &client, app);
        SetBkMode(dc, TRANSPARENT as i32);
    }

    let border_weight = app.layout.border_weight;

    if !app.prompt.is_empty() {
        let prompt_left = PAD + border_weight * 2 + app.config.prompt_padding.left as i32;
        let prompt_top = app.layout.input_vertical_padding
            + border_weight * 2
            + app.config.prompt_padding.top as i32;
        let edit_content_height = app.layout.edit_control_height;
        let saved = unsafe { SaveDC(dc) };
        unsafe {
            IntersectClipRect(
                dc,
                prompt_left,
                prompt_top,
                prompt_left + app.prompt_width,
                prompt_top + edit_content_height,
            );
        }
        draw_plain(
            dc,
            &app.prompt,
            prompt_left,
            prompt_top + (edit_content_height - app.font_height) / 2,
            color(app.config.prompt.foreground),
        );
        unsafe { RestoreDC(dc, saved) };
    }

    unsafe {
        BitBlt(target_dc, 0, 0, width, height, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        DeleteObject(bitmap as HGDIOBJ);
        DeleteDC(dc);
        EndPaint(hwnd, &paint);
    }
}

pub(super) unsafe fn redraw_candidates(app: &App) {
    if !app.candidate_window.is_null() && app.theme != 0 {
        let _ = unsafe { render_candidates(app) };
    }
}

pub(super) unsafe fn render_candidates(app: &App) -> io::Result<()> {
    let width = app.config.window_width as i32;
    let height = app.layout.candidate_height;
    let visible_candidates = app.visible_candidates();
    let surface = app
        .candidate_surface
        .as_ref()
        .expect("candidate surface must be initialized before rendering");
    let dc = surface.dc;

    {
        let pixels = unsafe {
            std::slice::from_raw_parts_mut(surface.bits.cast::<u8>(), (width * height * 4) as usize)
        };
        let full = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        fill_pixels(
            pixels,
            width,
            height,
            &full,
            Rgba::opaque(app.config.border),
        );
        let background = RECT {
            left: app.layout.border_weight,
            top: 0,
            right: width - app.layout.border_weight,
            bottom: height - app.layout.border_weight,
        };
        fill_pixels(pixels, width, height, &background, app.config.background);

        for row_geometry in &visible_candidates {
            let row = RECT {
                left: app.layout.border_weight,
                top: row_geometry.top,
                right: width - app.layout.border_weight,
                bottom: row_geometry.top + row_geometry.height,
            };
            fill_pixels(
                pixels,
                width,
                height,
                &row,
                app.candidate_colors(row_geometry.result_index).background,
            );
        }
    }

    let content_left = app.layout.border_weight + app.config.candidate_padding.left as i32;
    let content_width = (width
        - app.layout.border_weight * 2
        - app.config.candidate_padding.left as i32
        - app.config.candidate_padding.right as i32)
        .max(0);
    let selected_foreground = color(app.config.selected.foreground);
    let mut text_ok = true;
    if app.matches.is_empty() && !app.input_pending {
        text_ok = unsafe {
            draw_theme_plain(
                app.theme,
                dc,
                "No matches",
                content_left,
                app.config.candidate_padding.top as i32,
                content_width,
                app.layout.candidate_content_height,
                color(app.config.foreground),
            )
        };
    } else {
        for row_geometry in &visible_candidates {
            let found = &app.matches[row_geometry.result_index];
            let text_top = row_geometry.top + app.config.candidate_padding.top as i32;
            let candidate_colors = app.candidate_colors(row_geometry.result_index);
            let item = &app.candidates[found.candidate].text;
            text_ok &= unsafe {
                draw_theme_highlighted(
                    app.theme,
                    dc,
                    item,
                    &found.indices,
                    content_left,
                    text_top,
                    content_width,
                    row_geometry.text_span_height,
                    app.layout.candidate_line_height,
                    app.layout.candidate_content_height,
                    color(candidate_colors.foreground),
                    selected_foreground,
                )
            };
        }
    }

    let mut destination_rect: RECT = unsafe { zeroed() };
    let positioned = unsafe { GetWindowRect(app.candidate_window, &mut destination_rect) } != 0;
    let destination = POINT {
        x: destination_rect.left,
        y: destination_rect.top,
    };
    let source = POINT { x: 0, y: 0 };
    let size = SIZE {
        cx: width,
        cy: height,
    };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let updated = positioned
        && unsafe {
            UpdateLayeredWindow(
                app.candidate_window,
                null_mut(),
                &destination,
                &size,
                dc,
                &source,
                0,
                &blend,
                ULW_ALPHA,
            )
        } != 0;
    let update_error = if updated {
        None
    } else {
        Some(io::Error::last_os_error())
    };

    if !text_ok {
        Err(io::Error::other("DrawThemeTextEx failed"))
    } else if let Some(error) = update_error {
        Err(error)
    } else {
        Ok(())
    }
}

fn fill_pixels(pixels: &mut [u8], width: i32, height: i32, rect: &RECT, rgba: Rgba) {
    let left = rect.left.clamp(0, width);
    let right = rect.right.clamp(left, width);
    let top = rect.top.clamp(0, height);
    let bottom = rect.bottom.clamp(top, height);
    let alpha = rgba.alpha as u16;
    let pixel = [
        (rgba.blue as u16 * alpha / 255) as u8,
        (rgba.green as u16 * alpha / 255) as u8,
        (rgba.red as u16 * alpha / 255) as u8,
        rgba.alpha,
    ];
    for y in top..bottom {
        let start = ((y * width + left) * 4) as usize;
        let end = ((y * width + right) * 4) as usize;
        for output in pixels[start..end].chunks_exact_mut(4) {
            output.copy_from_slice(&pixel);
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_theme_highlighted(
    theme: HTHEME,
    dc: HDC,
    text: &str,
    indices: &[usize],
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    line_stride: i32,
    text_height: i32,
    base_color: COLORREF,
    matched_color: COLORREF,
) -> bool {
    let saved = unsafe { SaveDC(dc) };
    unsafe { IntersectClipRect(dc, x, y, x + width, y + height) };
    let mut cursor = x;
    let mut line_y = y;
    let mut run = String::new();
    let mut run_is_match = false;
    let mut succeeded = true;
    let draw_run = |text: &str, cursor: i32, line_y: i32, matched: bool| unsafe {
        draw_theme_run(
            theme,
            dc,
            text,
            cursor,
            line_y,
            x + width,
            text_height,
            matched,
            base_color,
            matched_color,
        )
    };

    for (char_index, character) in text.chars().enumerate() {
        if character == '\r' {
            continue;
        }
        if character == '\n' {
            if !run.is_empty() {
                let (_, ok) = draw_run(&run, cursor, line_y, run_is_match);
                succeeded &= ok;
                run.clear();
            }
            cursor = x;
            line_y += line_stride;
            run_is_match = false;
            if line_y >= y + height {
                break;
            }
            continue;
        }

        let is_match = indices.binary_search(&char_index).is_ok();
        if !run.is_empty() && is_match != run_is_match {
            let (run_width, ok) = draw_run(&run, cursor, line_y, run_is_match);
            cursor += run_width;
            succeeded &= ok;
            run.clear();
        }
        run_is_match = is_match;
        run.push(character);
    }
    if !run.is_empty() {
        let (_, ok) = draw_run(&run, cursor, line_y, run_is_match);
        succeeded &= ok;
    }
    unsafe { RestoreDC(dc, saved) };
    succeeded
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_theme_run(
    theme: HTHEME,
    dc: HDC,
    text: &str,
    x: i32,
    y: i32,
    right: i32,
    row_height: i32,
    matched: bool,
    base_color: COLORREF,
    matched_color: COLORREF,
) -> (i32, bool) {
    let encoded: Vec<u16> = text.encode_utf16().collect();
    let options = DTTOPTS {
        dwSize: std::mem::size_of::<DTTOPTS>() as u32,
        dwFlags: DTT_COMPOSITED | DTT_TEXTCOLOR,
        crText: if matched { matched_color } else { base_color },
        ..Default::default()
    };
    let mut rect = RECT {
        left: x,
        top: y,
        right,
        bottom: y + row_height,
    };
    let result = unsafe {
        DrawThemeTextEx(
            theme,
            dc,
            0,
            0,
            encoded.as_ptr(),
            encoded.len() as i32,
            DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            &mut rect,
            &options,
        )
    };
    let mut size: SIZE = unsafe { zeroed() };
    unsafe { GetTextExtentPoint32W(dc, encoded.as_ptr(), encoded.len() as i32, &mut size) };
    (size.cx, result >= 0)
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_theme_plain(
    theme: HTHEME,
    dc: HDC,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    text_color: COLORREF,
) -> bool {
    let (_, succeeded) = unsafe {
        draw_theme_run(
            theme,
            dc,
            text,
            x,
            y,
            x + width,
            height,
            false,
            text_color,
            text_color,
        )
    };
    succeeded
}

pub(super) unsafe fn measure_text_width(font: HFONT, text: &str) -> i32 {
    unsafe { measure_text(font, text) }.map_or(0, |size| size.cx)
}

pub(super) unsafe fn measure_font_height(font: HFONT) -> Option<i32> {
    unsafe { measure_text(font, "M") }.map(|size| size.cy)
}

unsafe fn measure_text(font: HFONT, text: &str) -> Option<SIZE> {
    if font.is_null() || text.is_empty() {
        return None;
    }
    let dc = unsafe { CreateCompatibleDC(null_mut()) };
    if dc.is_null() {
        return None;
    }
    let old_font = unsafe { SelectObject(dc, font as HGDIOBJ) };
    let encoded: Vec<u16> = text.encode_utf16().collect();
    let mut size: SIZE = unsafe { zeroed() };
    let measured = unsafe {
        GetTextExtentPoint32W(dc, encoded.as_ptr(), encoded.len() as i32, &mut size) != 0
    };
    unsafe {
        SelectObject(dc, old_font);
        DeleteDC(dc);
    }
    measured.then_some(size)
}

fn draw_plain(dc: HDC, text: &str, x: i32, y: i32, color: COLORREF) {
    let encoded: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        SetTextColor(dc, color);
        TextOutW(dc, x, y, encoded.as_ptr(), encoded.len() as i32);
    }
}
