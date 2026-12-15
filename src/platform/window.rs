use std::ffi::c_void;
use std::io;
use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::sync::mpsc::TryRecvError;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, EndPaint, FillRect, SetBkColor, SetTextColor,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FW_NORMAL, HDC,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::EM_SETSEL;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_DOWN, VK_ESCAPE, VK_NEXT, VK_PRIOR, VK_RETURN, VK_SHIFT, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, PostQuitMessage, SendMessageW, SetWindowLongPtrW,
    SetWindowTextW, EN_CHANGE, ES_AUTOHSCROLL, GWLP_USERDATA, WA_INACTIVE, WM_ACTIVATE, WM_CHAR,
    WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT,
    WM_SETFONT, WS_CHILD, WS_TABSTOP,
};

use super::render::{
    color, fill_input_background, measure_font_height, measure_text_width, paint_input,
    redraw_candidates,
};
use super::{
    wide, App, EDIT_ID, MSG_ACCEPT, MSG_CANCEL, MSG_CYCLE_DOWN, MSG_CYCLE_UP, MSG_INPUT_READY,
    MSG_PAGE_DOWN, MSG_PAGE_UP, PAD,
};

pub(super) unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        let create = lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW;
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*create).lpCreateParams as isize) };
    }

    let app_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App };
    if app_ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }
    let app = unsafe { &mut *app_ptr };

    match message {
        WM_CREATE => unsafe {
            app.font = CreateFontW(
                -(app.config.font_size as i32),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                OUT_DEFAULT_PRECIS.into(),
                CLIP_DEFAULT_PRECIS.into(),
                5,
                (DEFAULT_PITCH | FF_DONTCARE).into(),
                wide(&app.config.font).as_ptr(),
            );
            app.font_height = measure_font_height(app.font).unwrap_or(app.config.font_size as i32);
            app.prompt_width = measure_text_width(app.font, &app.prompt).min(
                (app.config.window_width as i32
                    - PAD * 2
                    - app.layout.border_weight * 4
                    - app.config.prompt_padding.left as i32
                    - app.config.prompt_padding.right as i32
                    - 40)
                    .max(0),
            );
            app.input_brush = CreateSolidBrush(color(app.config.prompt.background.rgb()));
            app.input_border_brush = CreateSolidBrush(color(app.config.prompt_border));
            app.background_brush = CreateSolidBrush(color(app.config.background.rgb()));
            app.window_border_brush = CreateSolidBrush(color(app.config.border));

            let edit_class = wide("EDIT");
            let border_weight = app.layout.border_weight;
            let input_vertical_padding = app.layout.input_vertical_padding;
            app.edit = CreateWindowExW(
                0,
                edit_class.as_ptr(),
                null(),
                WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                PAD + border_weight * 2 + app.config.prompt_padding.left as i32 + app.prompt_width,
                input_vertical_padding + border_weight * 2 + app.config.prompt_padding.top as i32,
                (app.config.window_width as i32
                    - PAD * 2
                    - border_weight * 4
                    - app.config.prompt_padding.left as i32
                    - app.config.prompt_padding.right as i32
                    - app.prompt_width)
                    .max(1),
                app.layout.edit_control_height,
                hwnd,
                EDIT_ID as *mut c_void,
                GetModuleHandleW(null()),
                null_mut(),
            );
            if app.edit.is_null() {
                return -1;
            }
            SendMessageW(app.edit, WM_SETFONT, app.font as WPARAM, 1);
            if SetWindowSubclass(app.edit, Some(edit_proc), EDIT_ID, hwnd as usize) == 0 {
                return -1;
            }
            if !app.query.is_empty() {
                let initial_text = wide(&app.query);
                if SetWindowTextW(app.edit, initial_text.as_ptr()) == 0 {
                    return -1;
                }
                let end = GetWindowTextLengthW(app.edit) as usize;
                SendMessageW(app.edit, EM_SETSEL, end, end as LPARAM);
            }
            0
        },
        WM_COMMAND if loword(wparam) == EDIT_ID as u16 && hiword(wparam) == EN_CHANGE as u16 => unsafe {
            let length = GetWindowTextLengthW(app.edit);
            let mut buffer = vec![0u16; length as usize + 1];
            GetWindowTextW(app.edit, buffer.as_mut_ptr(), buffer.len() as i32);
            app.query = String::from_utf16_lossy(&buffer[..length as usize]);
            app.refresh();
            redraw_candidates(app);
            0
        },
        MSG_INPUT_READY => {
            match app.input_receiver.try_recv() {
                Ok(Ok(candidates)) => {
                    app.input_pending = false;
                    app.candidates = candidates;
                    app.refresh();
                    unsafe { redraw_candidates(app) };
                }
                Ok(Err(error)) => {
                    app.input_error = Some(error);
                    unsafe { DestroyWindow(hwnd) };
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    app.input_error = Some(io::Error::other(
                        "stdin reader stopped before returning candidates",
                    ));
                    unsafe { DestroyWindow(hwnd) };
                }
            }
            0
        }
        MSG_PAGE_UP => {
            app.move_selection(-(app.page_size() as isize));
            0
        }
        MSG_PAGE_DOWN => {
            app.move_selection(app.page_size() as isize);
            0
        }
        MSG_CYCLE_UP => {
            app.cycle_selection(true);
            0
        }
        MSG_CYCLE_DOWN => {
            app.cycle_selection(false);
            0
        }
        MSG_ACCEPT => {
            app.accept(hwnd);
            0
        }
        MSG_CANCEL => unsafe {
            DestroyWindow(hwnd);
            0
        },
        WM_ACTIVATE if loword(wparam) == WA_INACTIVE as u16 => unsafe {
            DestroyWindow(hwnd);
            0
        },
        WM_CTLCOLOREDIT => unsafe {
            let dc = wparam as HDC;
            SetTextColor(dc, color(app.config.prompt.foreground));
            SetBkColor(dc, color(app.config.prompt.background.rgb()));
            app.input_brush as LRESULT
        },
        WM_ERASEBKGND => unsafe {
            let dc = wparam as HDC;
            let mut client: RECT = zeroed();
            GetClientRect(hwnd, &mut client);
            fill_input_background(dc, &client, app);
            1
        },
        WM_PAINT => unsafe {
            paint_input(hwnd, app);
            0
        },
        WM_DESTROY => unsafe {
            PostQuitMessage(0);
            0
        },
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

pub(super) unsafe extern "system" fn candidate_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        let create = lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW;
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*create).lpCreateParams as isize) };
    }

    let app_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App };
    if app_ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }
    let app = unsafe { &mut *app_ptr };

    match message {
        WM_MOUSEWHEEL => {
            let delta = hiword(wparam) as i16;
            app.move_selection(if delta > 0 { -3 } else { 3 });
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let y = hiword(lparam as usize) as i16 as i32;
            let clicked = app
                .visible_candidates()
                .into_iter()
                .find(|row| y >= row.top && y < row.top + row.height);
            if let Some(row) = clicked {
                app.selected = row.result_index;
                unsafe { redraw_candidates(app) };
                if message == WM_LBUTTONDBLCLK {
                    app.accept(app.window);
                }
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            // UpdateLayeredWindow owns the pixels; validate any incidental paint request.
            let mut paint: PAINTSTRUCT = unsafe { zeroed() };
            unsafe {
                BeginPaint(hwnd, &mut paint);
                EndPaint(hwnd, &paint);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    parent_data: usize,
) -> LRESULT {
    if message == WM_KEYDOWN {
        let parent = parent_data as HWND;
        let target = match wparam as u16 {
            VK_UP => Some(MSG_CYCLE_UP),
            VK_DOWN => Some(MSG_CYCLE_DOWN),
            VK_PRIOR => Some(MSG_PAGE_UP),
            VK_NEXT => Some(MSG_PAGE_DOWN),
            VK_TAB if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 => Some(MSG_CYCLE_UP),
            VK_TAB => Some(MSG_CYCLE_DOWN),
            VK_RETURN => Some(MSG_ACCEPT),
            VK_ESCAPE => Some(MSG_CANCEL),
            _ => None,
        };
        if let Some(target) = target {
            unsafe { SendMessageW(parent, target, 0, 0) };
            return 0;
        }
    } else if message == WM_CHAR && wparam as u16 == VK_TAB {
        return 0;
    } else if message == WM_ERASEBKGND {
        let parent = parent_data as HWND;
        let app_ptr = unsafe { GetWindowLongPtrW(parent, GWLP_USERDATA) as *mut App };
        if !app_ptr.is_null() {
            let mut client: RECT = unsafe { zeroed() };
            unsafe {
                GetClientRect(hwnd, &mut client);
                FillRect(wparam as HDC, &client, (*app_ptr).input_brush);
            }
            return 1;
        }
    } else if message == WM_NCDESTROY {
        unsafe { RemoveWindowSubclass(hwnd, Some(edit_proc), EDIT_ID) };
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

fn loword(value: usize) -> u16 {
    value as u16
}

fn hiword(value: usize) -> u16 {
    (value >> 16) as u16
}
