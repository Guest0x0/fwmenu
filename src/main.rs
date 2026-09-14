#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::{self, IsTerminal, Read};

#[cfg(windows)]
use std::io::Write;

use skim::fuzzy_matcher::{FuzzyMatcher, skim::SkimMatcherV2};

mod config;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Candidate {
    text: String,
    input_order: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Match {
    candidate: usize,
    score: i64,
    indices: Vec<usize>,
}

fn parse_candidates(input: &str, separator: char) -> Vec<Candidate> {
    input
        .split_terminator(separator)
        .enumerate()
        .map(|(input_order, line)| Candidate {
            text: if separator == '\n' {
                line.strip_suffix('\r').unwrap_or(line)
            } else {
                line
            }
            .to_owned(),
            input_order,
        })
        .collect()
}

fn fuzzy_matches(candidates: &[Candidate], query: &str) -> Vec<Match> {
    let patterns: Vec<_> = query.split_whitespace().collect();
    if patterns.is_empty() {
        return candidates
            .iter()
            .enumerate()
            .map(|(candidate, _)| Match {
                candidate,
                score: 0,
                indices: Vec::new(),
            })
            .collect();
    }

    let matcher = SkimMatcherV2::default().smart_case();
    let mut matches: Vec<_> = candidates
        .iter()
        .enumerate()
        .filter_map(|(candidate, item)| {
            let mut total_score = 0i64;
            let mut all_indices = Vec::new();

            for pattern in &patterns {
                let (score, mut indices) = matcher.fuzzy_indices(&item.text, pattern)?;
                total_score = total_score.saturating_add(score);
                all_indices.append(&mut indices);
            }

            all_indices.sort_unstable();
            all_indices.dedup();
            Some(Match {
                candidate,
                score: total_score,
                indices: all_indices,
            })
        })
        .collect();

    matches.sort_by(|a, b| {
        b.score.cmp(&a.score).then_with(|| {
            candidates[a.candidate]
                .input_order
                .cmp(&candidates[b.candidate].input_order)
        })
    });
    matches
}

fn read_stdin(separator: char) -> io::Result<Vec<Candidate>> {
    let mut stdin = io::stdin();
    if stdin.is_terminal() {
        return Ok(Vec::new());
    }

    let mut input = String::new();
    if let Err(error) = stdin.read_to_string(&mut input) {
        if stdin_is_unavailable(&error) {
            return Ok(Vec::new());
        }
        return Err(error);
    }
    Ok(parse_candidates(&input, separator))
}

#[cfg(windows)]
fn stdin_is_unavailable(error: &io::Error) -> bool {
    error.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_INVALID_HANDLE as i32)
}

#[cfg(not(windows))]
fn stdin_is_unavailable(_error: &io::Error) -> bool {
    false
}

#[cfg(windows)]
fn main() {
    let (config, prompt, input_separator) = match config::Config::load_from_command_line() {
        Ok(options) => options,
        Err(error) => {
            eprintln!("fwmenu: {error}");
            std::process::exit(2);
        }
    };

    match platform::run(config, prompt, input_separator) {
        Ok(Some(selection)) => {
            let mut stdout = io::stdout().lock();
            if writeln!(stdout, "{selection}")
                .and_then(|()| stdout.flush())
                .is_err()
            {
                std::process::exit(1);
            }
        }
        Ok(None) => std::process::exit(1),
        Err(error) => {
            eprintln!("fwmenu: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(windows))]
fn main() {
    let _ = read_stdin;
    eprintln!("fwmenu: this program must be built for Windows");
    std::process::exit(1);
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::io;
    use std::mem::zeroed;
    use std::ptr::{null, null_mut};
    use std::sync::mpsc::{self, Receiver, TryRecvError};
    use std::thread;

    use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap, CreateCompatibleDC,
        CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DeleteDC, DeleteObject,
        EndPaint, FF_DONTCARE, FW_NORMAL, FillRect, GetTextExtentPoint32W, HBRUSH, HDC, HFONT,
        HGDIOBJ, IntersectClipRect, InvalidateRect, OUT_DEFAULT_PRECIS, PAINTSTRUCT, RestoreDC,
        SRCCOPY, SaveDC, SelectObject, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
        UpdateWindow,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, SetFocus, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_NEXT, VK_PRIOR, VK_RETURN,
        VK_SHIFT, VK_TAB, VK_UP,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW,
        DestroyWindow, DispatchMessageW, EN_CHANGE, ES_AUTOHSCROLL, GWLP_USERDATA, GetClientRect,
        GetMessageW, GetSystemMetrics, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
        IDC_ARROW, LoadCursorW, MSG, MoveWindow, PostMessageW, PostQuitMessage, RegisterClassW,
        SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW,
        ShowWindow, TranslateMessage, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CHAR, WM_COMMAND,
        WM_CREATE, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
        WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT,
        WM_SETFONT, WM_SIZE, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_EX_TOPMOST, WS_POPUP,
        WS_TABSTOP,
    };

    use super::{Candidate, Match, fuzzy_matches};
    use crate::config::{Config, Rgb};

    const CLASS_NAME: &str = "fwmenu.window";
    const EDIT_ID: usize = 100;
    const PAD: i32 = 14;
    const INPUT_HORIZONTAL_PADDING: i32 = 10;
    const INPUT_BOTTOM_PADDING: i32 = 10;

    const MSG_MOVE_UP: u32 = WM_APP + 1;
    const MSG_MOVE_DOWN: u32 = WM_APP + 2;
    const MSG_PAGE_UP: u32 = WM_APP + 3;
    const MSG_PAGE_DOWN: u32 = WM_APP + 4;
    const MSG_ACCEPT: u32 = WM_APP + 5;
    const MSG_CANCEL: u32 = WM_APP + 6;
    const MSG_INPUT_READY: u32 = WM_APP + 7;
    const MSG_CYCLE_UP: u32 = WM_APP + 8;
    const MSG_CYCLE_DOWN: u32 = WM_APP + 9;

    fn color(rgb: Rgb) -> COLORREF {
        rgb.red as COLORREF | ((rgb.green as COLORREF) << 8) | ((rgb.blue as COLORREF) << 16)
    }

    #[derive(Clone, Copy)]
    struct Layout {
        border_weight: i32,
        edit_height: i32,
        input_vertical_padding: i32,
        search_height: i32,
        row_height: i32,
        candidate_bottom_padding: i32,
        client_height: i32,
    }

    impl Layout {
        fn new(config: &Config) -> Self {
            let font_size = config.font_size as i32;
            let border_weight = config.border_weight as i32;
            let original_edit_height = (font_size + 11).max(26) + border_weight * 2;
            let input_vertical_padding = original_edit_height / 3;
            let edit_height = original_edit_height + INPUT_BOTTOM_PADDING;
            let search_height = edit_height + input_vertical_padding * 2;
            let candidate_bottom_padding = font_size / 3;
            let row_height = (font_size + 12).max(28) + candidate_bottom_padding;
            let client_height =
                border_weight * 2 + search_height + row_height * config.candidate_count as i32;
            Self {
                border_weight,
                edit_height,
                input_vertical_padding,
                search_height,
                row_height,
                candidate_bottom_padding,
                client_height,
            }
        }
    }

    struct App {
        candidates: Vec<Candidate>,
        matches: Vec<Match>,
        query: String,
        selected: usize,
        first_visible: usize,
        chosen: Option<String>,
        input_pending: bool,
        input_receiver: Receiver<io::Result<Vec<Candidate>>>,
        input_error: Option<io::Error>,
        config: Config,
        prompt: String,
        prompt_width: i32,
        layout: Layout,
        edit: HWND,
        font: HFONT,
        input_brush: HBRUSH,
        input_border_brush: HBRUSH,
        background_brush: HBRUSH,
        non_selected_brush: HBRUSH,
        secondary_brush: HBRUSH,
        selected_brush: HBRUSH,
        window_border_brush: HBRUSH,
    }

    impl App {
        fn new(
            config: Config,
            prompt: String,
            input_receiver: Receiver<io::Result<Vec<Candidate>>>,
        ) -> Self {
            let layout = Layout::new(&config);
            let prompt = if prompt.is_empty() {
                prompt
            } else {
                format!("{prompt}: ")
            };
            Self {
                candidates: Vec::new(),
                matches: Vec::new(),
                query: String::new(),
                selected: 0,
                first_visible: 0,
                chosen: None,
                input_pending: true,
                input_receiver,
                input_error: None,
                config,
                prompt,
                prompt_width: 0,
                layout,
                edit: null_mut(),
                font: null_mut(),
                input_brush: null_mut(),
                input_border_brush: null_mut(),
                background_brush: null_mut(),
                non_selected_brush: null_mut(),
                secondary_brush: null_mut(),
                selected_brush: null_mut(),
                window_border_brush: null_mut(),
            }
        }

        fn refresh(&mut self) {
            self.matches = fuzzy_matches(&self.candidates, &self.query);
            self.selected = 0;
            self.first_visible = 0;
        }

        fn visible_rows(&self) -> usize {
            self.config.candidate_count
        }

        fn keep_selection_visible(&mut self) {
            let rows = self.visible_rows();
            if self.selected < self.first_visible {
                self.first_visible = self.selected;
            } else if self.selected >= self.first_visible + rows {
                self.first_visible = self.selected + 1 - rows;
            }
        }

        fn move_selection(&mut self, hwnd: HWND, amount: isize) {
            if self.matches.is_empty() {
                return;
            }
            self.selected = self
                .selected
                .saturating_add_signed(amount)
                .min(self.matches.len() - 1);
            self.keep_selection_visible();
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }

        fn cycle_selection(&mut self, hwnd: HWND, backwards: bool) {
            if self.matches.is_empty() {
                return;
            }
            self.selected = if backwards {
                self.selected
                    .checked_sub(1)
                    .unwrap_or(self.matches.len() - 1)
            } else {
                (self.selected + 1) % self.matches.len()
            };
            self.keep_selection_visible();
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }

        fn accept(&mut self, hwnd: HWND) {
            if let Some(found) = self.matches.get(self.selected) {
                self.chosen = Some(self.candidates[found.candidate].text.clone());
                unsafe { DestroyWindow(hwnd) };
            }
        }
    }

    impl Drop for App {
        fn drop(&mut self) {
            unsafe {
                if !self.font.is_null() {
                    DeleteObject(self.font as HGDIOBJ);
                }
                if !self.input_brush.is_null() {
                    DeleteObject(self.input_brush as HGDIOBJ);
                }
                if !self.input_border_brush.is_null() {
                    DeleteObject(self.input_border_brush as HGDIOBJ);
                }
                if !self.background_brush.is_null() {
                    DeleteObject(self.background_brush as HGDIOBJ);
                }
                if !self.non_selected_brush.is_null() {
                    DeleteObject(self.non_selected_brush as HGDIOBJ);
                }
                if !self.secondary_brush.is_null() {
                    DeleteObject(self.secondary_brush as HGDIOBJ);
                }
                if !self.selected_brush.is_null() {
                    DeleteObject(self.selected_brush as HGDIOBJ);
                }
                if !self.window_border_brush.is_null() {
                    DeleteObject(self.window_border_brush as HGDIOBJ);
                }
            }
        }
    }

    pub(super) fn run(
        config: Config,
        prompt: String,
        input_separator: char,
    ) -> io::Result<Option<String>> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance = GetModuleHandleW(null());
            if instance.is_null() {
                return Err(io::Error::last_os_error());
            }

            let class_name = wide(CLASS_NAME);
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: class_name.as_ptr(),
                ..zeroed()
            };
            if RegisterClassW(&wc) == 0 {
                return Err(io::Error::last_os_error());
            }

            let (input_sender, input_receiver) = mpsc::channel();
            let mut app = Box::new(App::new(config, prompt, input_receiver));
            let style = WS_POPUP | WS_CLIPCHILDREN;
            let extended_style = WS_EX_TOPMOST;
            let mut window_rect = RECT {
                left: 0,
                top: 0,
                right: app.config.window_width as i32,
                bottom: app.layout.client_height,
            };
            if AdjustWindowRectEx(&mut window_rect, style, 0, extended_style) == 0 {
                return Err(io::Error::last_os_error());
            }
            let window_width = window_rect.right - window_rect.left;
            let window_height = window_rect.bottom - window_rect.top;
            let x = (GetSystemMetrics(SM_CXSCREEN) - window_width) / 2;
            let y = (GetSystemMetrics(SM_CYSCREEN) - window_height) / 3;
            let title = wide("fwmenu");
            let hwnd = CreateWindowExW(
                extended_style,
                class_name.as_ptr(),
                title.as_ptr(),
                style,
                x,
                y,
                window_width,
                window_height,
                null_mut(),
                null_mut(),
                instance,
                (&mut *app as *mut App).cast::<c_void>(),
            );
            if hwnd.is_null() {
                return Err(io::Error::last_os_error());
            }

            UpdateWindow(hwnd);
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            ShowWindow(app.edit, SW_SHOW);
            UpdateWindow(app.edit);
            SetForegroundWindow(hwnd);
            SetFocus(app.edit);

            let window_handle = hwnd as usize;
            let _input_thread = thread::Builder::new()
                .name("fwmenu-stdin".to_owned())
                .spawn(move || {
                    if input_sender
                        .send(super::read_stdin(input_separator))
                        .is_ok()
                    {
                        PostMessageW(window_handle as HWND, MSG_INPUT_READY, 0, 0);
                    }
                })?;

            let mut message: MSG = zeroed();
            loop {
                let status = GetMessageW(&mut message, null_mut(), 0, 0);
                if status == -1 {
                    return Err(io::Error::last_os_error());
                }
                if status == 0 {
                    break;
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            if let Some(error) = app.input_error.take() {
                Err(error)
            } else {
                Ok(app.chosen.take())
            }
        }
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == WM_NCCREATE {
            let create =
                lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW;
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
                app.prompt_width = measure_text_width(app.font, &app.prompt).min(
                    (app.config.window_width as i32
                        - PAD * 2
                        - app.layout.border_weight * 4
                        - INPUT_HORIZONTAL_PADDING * 2
                        - 40)
                        .max(0),
                );
                app.input_brush = CreateSolidBrush(color(app.config.prompt.background));
                app.input_border_brush = CreateSolidBrush(color(app.config.prompt_border));
                app.background_brush = CreateSolidBrush(color(app.config.background));
                app.non_selected_brush =
                    CreateSolidBrush(color(app.config.non_selected.background));
                app.secondary_brush = CreateSolidBrush(color(
                    app.config
                        .non_selected_secondary
                        .unwrap_or(app.config.non_selected)
                        .background,
                ));
                app.selected_brush = CreateSolidBrush(color(app.config.selected.background));
                app.window_border_brush = CreateSolidBrush(color(app.config.border));

                let edit_class = wide("EDIT");
                let border_weight = app.layout.border_weight;
                let input_vertical_padding = app.layout.input_vertical_padding;
                app.edit = CreateWindowExW(
                    0,
                    edit_class.as_ptr(),
                    null(),
                    WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                    PAD + border_weight * 2 + INPUT_HORIZONTAL_PADDING + app.prompt_width,
                    input_vertical_padding + border_weight * 2,
                    app.config.window_width as i32
                        - PAD * 2
                        - border_weight * 4
                        - INPUT_HORIZONTAL_PADDING * 2
                        - app.prompt_width,
                    app.layout.edit_height - border_weight * 2 - INPUT_BOTTOM_PADDING,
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
                0
            },
            WM_SIZE => unsafe {
                let width = loword(lparam as usize) as i32;
                let border_weight = app.layout.border_weight;
                let input_vertical_padding = app.layout.input_vertical_padding;
                MoveWindow(
                    app.edit,
                    PAD + border_weight * 2 + INPUT_HORIZONTAL_PADDING + app.prompt_width,
                    input_vertical_padding + border_weight * 2,
                    (width
                        - PAD * 2
                        - border_weight * 4
                        - INPUT_HORIZONTAL_PADDING * 2
                        - app.prompt_width)
                        .max(1),
                    app.layout.edit_height - border_weight * 2 - INPUT_BOTTOM_PADDING,
                    1,
                );
                app.keep_selection_visible();
                InvalidateRect(hwnd, null(), 0);
                0
            },
            WM_COMMAND
                if loword(wparam) == EDIT_ID as u16 && hiword(wparam) == EN_CHANGE as u16 =>
            unsafe {
                let length = GetWindowTextLengthW(app.edit);
                let mut buffer = vec![0u16; length as usize + 1];
                GetWindowTextW(app.edit, buffer.as_mut_ptr(), buffer.len() as i32);
                app.query = String::from_utf16_lossy(&buffer[..length as usize]);
                app.refresh();
                InvalidateRect(hwnd, null(), 0);
                0
            },
            MSG_INPUT_READY => {
                match app.input_receiver.try_recv() {
                    Ok(Ok(candidates)) => {
                        app.input_pending = false;
                        app.candidates = candidates;
                        app.refresh();
                        unsafe { InvalidateRect(hwnd, null(), 0) };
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
            MSG_MOVE_UP => {
                app.move_selection(hwnd, -1);
                0
            }
            MSG_MOVE_DOWN => {
                app.move_selection(hwnd, 1);
                0
            }
            MSG_PAGE_UP => {
                app.move_selection(hwnd, -(app.visible_rows() as isize));
                0
            }
            MSG_PAGE_DOWN => {
                app.move_selection(hwnd, app.visible_rows() as isize);
                0
            }
            MSG_CYCLE_UP => {
                app.cycle_selection(hwnd, true);
                0
            }
            MSG_CYCLE_DOWN => {
                app.cycle_selection(hwnd, false);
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
            WM_MOUSEWHEEL => {
                let delta = hiword(wparam) as i16;
                app.move_selection(hwnd, if delta > 0 { -3 } else { 3 });
                0
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let y = hiword(lparam as usize) as i16 as i32;
                let list_top = app.layout.border_weight + app.layout.search_height;
                let mut client: RECT = unsafe { zeroed() };
                unsafe { GetClientRect(hwnd, &mut client) };
                if y >= list_top && y < client.bottom - app.layout.border_weight {
                    let row = ((y - list_top) / app.layout.row_height) as usize + app.first_visible;
                    if row < app.matches.len() {
                        app.selected = row;
                        unsafe { InvalidateRect(hwnd, null(), 0) };
                        if message == WM_LBUTTONDBLCLK {
                            app.accept(hwnd);
                        }
                    }
                }
                0
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => unsafe {
                let dc = wparam as HDC;
                SetTextColor(dc, color(app.config.prompt.foreground));
                SetBkColor(dc, color(app.config.prompt.background));
                app.input_brush as LRESULT
            },
            WM_ERASEBKGND => unsafe {
                let dc = wparam as HDC;
                let mut client: RECT = zeroed();
                GetClientRect(hwnd, &mut client);
                fill_background(dc, &client, app);
                1
            },
            WM_PAINT => unsafe {
                paint(hwnd, app);
                0
            },
            WM_DESTROY => unsafe {
                PostQuitMessage(0);
                0
            },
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
                VK_UP => Some(MSG_MOVE_UP),
                VK_DOWN => Some(MSG_MOVE_DOWN),
                VK_PRIOR => Some(MSG_PAGE_UP),
                VK_NEXT => Some(MSG_PAGE_DOWN),
                VK_TAB if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 => Some(MSG_CYCLE_UP),
                VK_TAB => Some(MSG_CYCLE_DOWN),
                VK_RETURN => Some(MSG_ACCEPT),
                VK_ESCAPE => Some(MSG_CANCEL),
                key if unsafe { GetKeyState(VK_CONTROL as i32) } < 0 && key == b'P' as u16 => {
                    Some(MSG_MOVE_UP)
                }
                key if unsafe { GetKeyState(VK_CONTROL as i32) } < 0 && key == b'N' as u16 => {
                    Some(MSG_MOVE_DOWN)
                }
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

    unsafe fn fill_background(dc: HDC, client: &RECT, app: &App) {
        unsafe { FillRect(dc, client, app.window_border_brush) };

        let border_weight = app.layout.border_weight;
        let window = RECT {
            left: client.left + border_weight,
            top: client.top + border_weight,
            right: client.right - border_weight,
            bottom: client.bottom - border_weight,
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

    unsafe fn paint(hwnd: HWND, app: &App) {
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
            fill_background(dc, &client, app);
            SetBkMode(dc, TRANSPARENT as i32);
        }

        let normal_foreground = color(app.config.foreground);
        let selected_foreground = color(app.config.selected.foreground);
        let border_weight = app.layout.border_weight;
        let content_left = border_weight + PAD;

        if !app.prompt.is_empty() {
            let prompt_left = PAD + border_weight * 2 + INPUT_HORIZONTAL_PADDING;
            let prompt_top = app.layout.input_vertical_padding + border_weight * 2;
            let edit_content_height =
                app.layout.edit_height - border_weight * 2 - INPUT_BOTTOM_PADDING;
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
                prompt_top + (edit_content_height - app.config.font_size as i32) / 2,
                color(app.config.prompt.foreground),
            );
            unsafe { RestoreDC(dc, saved) };
        }

        let list_top = border_weight + app.layout.search_height;
        let rows = app.visible_rows();
        if app.matches.is_empty() && !app.input_pending {
            draw_plain(
                dc,
                "No matches",
                content_left,
                list_top + 8,
                normal_foreground,
            );
        } else {
            for (visual_row, found) in app
                .matches
                .iter()
                .skip(app.first_visible)
                .take(rows)
                .enumerate()
            {
                let result_index = app.first_visible + visual_row;
                let top = list_top + visual_row as i32 * app.layout.row_height;
                let candidate_height = app.layout.row_height - app.layout.candidate_bottom_padding;
                let selected = result_index == app.selected;
                let secondary = result_index % 2 == 1;
                let unselected_colors = if secondary {
                    app.config
                        .non_selected_secondary
                        .unwrap_or(app.config.non_selected)
                } else {
                    app.config.non_selected
                };
                if selected {
                    let row_rect = RECT {
                        left: border_weight + 7,
                        top,
                        right: width - border_weight - 7,
                        bottom: top + app.layout.row_height,
                    };
                    unsafe { FillRect(dc, &row_rect, app.selected_brush) };
                    let accent_rect = RECT {
                        left: border_weight + 7,
                        top,
                        right: border_weight + 10,
                        bottom: top + app.layout.row_height,
                    };
                    unsafe { FillRect(dc, &accent_rect, app.input_brush) };
                } else {
                    let row_rect = RECT {
                        left: border_weight + 7,
                        top,
                        right: width - border_weight - 7,
                        bottom: top + app.layout.row_height,
                    };
                    unsafe {
                        FillRect(
                            dc,
                            &row_rect,
                            if secondary {
                                app.secondary_brush
                            } else {
                                app.non_selected_brush
                            },
                        )
                    };
                }
                let item = &app.candidates[found.candidate].text;
                unsafe {
                    draw_highlighted(
                        dc,
                        item,
                        &found.indices,
                        content_left,
                        top + (candidate_height - app.config.font_size as i32) / 2,
                        width - content_left * 2,
                        candidate_height,
                        if selected {
                            selected_foreground
                        } else {
                            color(unselected_colors.foreground)
                        },
                        selected_foreground,
                    )
                };
            }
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

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_highlighted(
        dc: HDC,
        text: &str,
        indices: &[usize],
        x: i32,
        y: i32,
        width: i32,
        row_height: i32,
        base_color: COLORREF,
        matched_color: COLORREF,
    ) {
        let saved = unsafe { SaveDC(dc) };
        unsafe { IntersectClipRect(dc, x, y, x + width, y + row_height) };
        let mut cursor = x;
        let mut run = String::new();
        let mut run_is_match = false;

        for (char_index, character) in text.chars().enumerate() {
            let is_match = indices.binary_search(&char_index).is_ok();
            if !run.is_empty() && is_match != run_is_match {
                cursor += unsafe {
                    draw_run(dc, &run, cursor, y, run_is_match, base_color, matched_color)
                };
                run.clear();
            }
            run_is_match = is_match;
            run.push(character);
        }
        if !run.is_empty() {
            unsafe { draw_run(dc, &run, cursor, y, run_is_match, base_color, matched_color) };
        }
        unsafe { RestoreDC(dc, saved) };
    }

    unsafe fn draw_run(
        dc: HDC,
        text: &str,
        x: i32,
        y: i32,
        matched: bool,
        base_color: COLORREF,
        matched_color: COLORREF,
    ) -> i32 {
        let encoded: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            SetTextColor(dc, if matched { matched_color } else { base_color });
            TextOutW(dc, x, y, encoded.as_ptr(), encoded.len() as i32);
        }
        let mut size: SIZE = unsafe { zeroed() };
        unsafe { GetTextExtentPoint32W(dc, encoded.as_ptr(), encoded.len() as i32, &mut size) };
        size.cx
    }

    unsafe fn measure_text_width(font: HFONT, text: &str) -> i32 {
        if text.is_empty() {
            return 0;
        }

        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        if dc.is_null() {
            return 0;
        }
        let old_font = unsafe { SelectObject(dc, font as HGDIOBJ) };
        let encoded: Vec<u16> = text.encode_utf16().collect();
        let mut size: SIZE = unsafe { zeroed() };
        unsafe {
            GetTextExtentPoint32W(dc, encoded.as_ptr(), encoded.len() as i32, &mut size);
            SelectObject(dc, old_font);
            DeleteDC(dc);
        }
        size.cx
    }

    fn draw_plain(dc: HDC, text: &str, x: i32, y: i32, color: COLORREF) {
        let encoded: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            SetTextColor(dc, color);
            TextOutW(dc, x, y, encoded.as_ptr(), encoded.len() as i32);
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn loword(value: usize) -> u16 {
        value as u16
    }

    fn hiword(value: usize) -> u16 {
        (value >> 16) as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lf_and_crlf_without_inventing_a_final_candidate() {
        assert_eq!(
            parse_candidates("alpha\r\nbeta\n", '\n'),
            vec![
                Candidate {
                    text: "alpha".into(),
                    input_order: 0
                },
                Candidate {
                    text: "beta".into(),
                    input_order: 1
                },
            ]
        );
    }

    #[test]
    fn parses_candidates_with_a_custom_separator() {
        let candidates = parse_candidates("alpha|beta\nline|gamma", '|');
        let texts: Vec<_> = candidates
            .iter()
            .map(|candidate| candidate.text.as_str())
            .collect();
        assert_eq!(texts, ["alpha", "beta\nline", "gamma"]);
    }

    #[test]
    fn empty_input_has_no_candidates() {
        assert!(parse_candidates("", '\n').is_empty());
    }

    #[test]
    fn empty_query_preserves_input_order() {
        let candidates = parse_candidates("zeta\nalpha\nbeta\n", '\n');
        let matches = fuzzy_matches(&candidates, "");
        let texts: Vec<_> = matches
            .iter()
            .map(|item| &candidates[item.candidate].text)
            .collect();
        assert_eq!(texts, ["zeta", "alpha", "beta"]);
    }

    #[test]
    fn fuzzy_query_filters_and_returns_highlights() {
        let candidates = parse_candidates("Firefox\nFile Explorer\nTerminal\n", '\n');
        let matches = fuzzy_matches(&candidates, "fx");
        assert!(!matches.is_empty());
        assert!(matches.iter().all(|item| !item.indices.is_empty()));
        assert!(
            matches
                .iter()
                .all(|item| candidates[item.candidate].text.to_lowercase().contains('f'))
        );
    }

    #[test]
    fn space_separated_patterns_match_independently() {
        let candidates = parse_candidates("alphabet\nalpha\nbeta\n", '\n');
        let matches = fuzzy_matches(&candidates, "alp   bet");

        assert_eq!(matches.len(), 1);
        assert_eq!(candidates[matches[0].candidate].text, "alphabet");
        assert_eq!(matches[0].indices, [0, 1, 2, 5, 6, 7]);
    }

    #[test]
    fn every_space_separated_pattern_must_match() {
        let candidates = parse_candidates("red green blue\nred green\ngreen blue\n", '\n');
        let matches = fuzzy_matches(&candidates, "red blue");

        assert_eq!(matches.len(), 1);
        assert_eq!(candidates[matches[0].candidate].text, "red green blue");
    }
}
