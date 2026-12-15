use std::ffi::c_void;
use std::io;
use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{DeleteObject, UpdateWindow, HBRUSH, HFONT, HGDIOBJ};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{CloseThemeData, OpenThemeData, HTHEME};
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, GetSystemMetrics, LoadCursorW,
    PostMessageW, RegisterClassW, SetForegroundWindow, ShowWindow, TranslateMessage, CS_DBLCLKS,
    IDC_ARROW, MSG, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, SW_SHOWNOACTIVATE, WM_APP, WNDCLASSW,
    WS_CLIPCHILDREN, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_POPUP,
};

use crate::config::{Colors, Config};
use crate::matching::{fuzzy_matches, Candidate, Match};

use render::{redraw_candidates, render_candidates, CandidateSurface};
use window::{candidate_window_proc, window_proc};

mod render;
mod window;

const CLASS_NAME: &str = "fwmenu.window";
const CANDIDATE_CLASS_NAME: &str = "fwmenu.candidates";
const EDIT_ID: usize = 100;
const PAD: i32 = 14;

const MSG_PAGE_UP: u32 = WM_APP + 1;
const MSG_PAGE_DOWN: u32 = WM_APP + 2;
const MSG_ACCEPT: u32 = WM_APP + 3;
const MSG_CANCEL: u32 = WM_APP + 4;
const MSG_INPUT_READY: u32 = WM_APP + 5;
const MSG_CYCLE_UP: u32 = WM_APP + 6;
const MSG_CYCLE_DOWN: u32 = WM_APP + 7;

#[derive(Clone, Copy)]
struct Layout {
    border_weight: i32,
    edit_height: i32,
    edit_control_height: i32,
    input_vertical_padding: i32,
    candidate_content_height: i32,
    candidate_line_height: i32,
    input_height: i32,
    candidate_height: i32,
    client_height: i32,
}

impl Layout {
    fn new(config: &Config) -> Self {
        let font_size = config.font_size as i32;
        let border_weight = config.border_weight as i32;
        let edit_control_height = (font_size + 11).max(26);
        let original_edit_height = edit_control_height + border_weight * 2;
        let input_vertical_padding = original_edit_height / 3;
        let edit_height = original_edit_height
            + config.prompt_padding.top as i32
            + config.prompt_padding.bottom as i32;
        let search_height = edit_height + input_vertical_padding * 2;
        let candidate_content_height = (font_size + 12).max(28);
        let candidate_line_height = candidate_content_height
            + config.candidate_padding.top as i32
            + config.candidate_padding.bottom as i32;
        let input_height = border_weight + search_height;
        let candidate_height =
            candidate_line_height * config.candidate_count as i32 + border_weight;
        let client_height = input_height + candidate_height;
        Self {
            border_weight,
            edit_height,
            edit_control_height,
            input_vertical_padding,
            candidate_content_height,
            candidate_line_height,
            input_height,
            candidate_height,
            client_height,
        }
    }
}

#[derive(Clone, Copy)]
struct VisibleCandidate {
    result_index: usize,
    top: i32,
    height: i32,
    text_span_height: i32,
    fully_visible: bool,
}

struct App {
    candidates: Vec<Candidate>,
    matches: Vec<Match>,
    query: String,
    reverse: bool,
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
    window: HWND,
    edit: HWND,
    candidate_window: HWND,
    candidate_surface: Option<CandidateSurface>,
    font: HFONT,
    font_height: i32,
    theme: HTHEME,
    input_brush: HBRUSH,
    input_border_brush: HBRUSH,
    background_brush: HBRUSH,
    window_border_brush: HBRUSH,
}

impl App {
    fn new(
        config: Config,
        prompt: String,
        initial_text: String,
        reverse: bool,
        input_receiver: Receiver<io::Result<Vec<Candidate>>>,
    ) -> Self {
        let layout = Layout::new(&config);
        let font_height = config.font_size as i32;
        let prompt = if prompt.is_empty() {
            prompt
        } else {
            format!("{prompt}: ")
        };
        Self {
            candidates: Vec::new(),
            matches: Vec::new(),
            query: initial_text,
            reverse,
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
            window: null_mut(),
            edit: null_mut(),
            candidate_window: null_mut(),
            candidate_surface: None,
            font: null_mut(),
            font_height,
            theme: 0,
            input_brush: null_mut(),
            input_border_brush: null_mut(),
            background_brush: null_mut(),
            window_border_brush: null_mut(),
        }
    }

    fn refresh(&mut self) {
        self.matches = fuzzy_matches(&self.candidates, &self.query, self.reverse);
        self.selected = 0;
        self.first_visible = 0;
    }

    fn candidate_line_count(&self, result_index: usize) -> usize {
        let candidate = self.matches[result_index].candidate;
        self.candidates[candidate]
            .text
            .bytes()
            .filter(|byte| *byte == b'\n')
            .count()
            + 1
    }

    fn visible_candidates_from(&self, first: usize) -> Vec<VisibleCandidate> {
        let mut remaining_lines = self.config.candidate_count;
        let mut top = 0;
        let mut visible = Vec::new();

        for result_index in first..self.matches.len() {
            if remaining_lines == 0 {
                break;
            }
            let line_count = self.candidate_line_count(result_index);
            let displayed_lines = line_count.min(remaining_lines);
            let height = self.layout.candidate_line_height * displayed_lines as i32;
            let text_span_height = height
                - self.config.candidate_padding.top as i32
                - self.config.candidate_padding.bottom as i32;
            visible.push(VisibleCandidate {
                result_index,
                top,
                height,
                text_span_height,
                fully_visible: displayed_lines == line_count,
            });
            top += height;
            remaining_lines -= displayed_lines;
        }
        visible
    }

    fn visible_candidates(&self) -> Vec<VisibleCandidate> {
        self.visible_candidates_from(self.first_visible)
    }

    fn page_size(&self) -> usize {
        self.visible_candidates().len().max(1)
    }

    fn keep_selection_visible(&mut self) {
        let line_budget = self.config.candidate_count;
        if self.candidate_line_count(self.selected) > line_budget {
            // Oversized candidates are clipped, never scrolled line by line. Anchoring the
            // selected candidate here ensures the next navigation step moves past it.
            self.first_visible = self.selected;
            return;
        }

        if self.selected < self.first_visible {
            self.first_visible = self.selected;
            return;
        }

        let selection_is_fully_visible = self
            .visible_candidates()
            .iter()
            .any(|row| row.result_index == self.selected && row.fully_visible);
        if selection_is_fully_visible {
            return;
        }

        let mut used_lines = self.candidate_line_count(self.selected).min(line_budget);
        let mut first = self.selected;
        while first > self.first_visible {
            let previous_lines = self.candidate_line_count(first - 1);
            if previous_lines > line_budget - used_lines {
                break;
            }
            used_lines += previous_lines;
            first -= 1;
        }
        self.first_visible = first;
    }

    fn move_selection(&mut self, amount: isize) {
        if self.matches.is_empty() {
            return;
        }
        self.selected = self
            .selected
            .saturating_add_signed(amount)
            .min(self.matches.len() - 1);
        self.keep_selection_visible();
        unsafe { redraw_candidates(self) };
    }

    fn cycle_selection(&mut self, backwards: bool) {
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
        unsafe { redraw_candidates(self) };
    }

    fn candidate_colors(&self, index: usize) -> Colors {
        if index == self.selected {
            self.config.selected
        } else if index % 2 == 1 {
            self.config
                .non_selected_secondary
                .unwrap_or(self.config.non_selected)
        } else {
            self.config.non_selected
        }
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
        drop(self.candidate_surface.take());
        unsafe {
            if !self.font.is_null() {
                DeleteObject(self.font as HGDIOBJ);
            }
            if self.theme != 0 {
                CloseThemeData(self.theme);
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
    escape_newlines: bool,
    initial_text: String,
    reverse: bool,
) -> io::Result<Option<String>> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        if instance.is_null() {
            return Err(io::Error::last_os_error());
        }

        let class_name = wide(CLASS_NAME);
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class_name.as_ptr(),
            ..zeroed()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(io::Error::last_os_error());
        }

        let candidate_class_name = wide(CANDIDATE_CLASS_NAME);
        let candidate_wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(candidate_window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: candidate_class_name.as_ptr(),
            ..zeroed()
        };
        if RegisterClassW(&candidate_wc) == 0 {
            return Err(io::Error::last_os_error());
        }

        let (input_sender, input_receiver) = mpsc::channel();
        let mut app = Box::new(App::new(
            config,
            prompt,
            initial_text,
            reverse,
            input_receiver,
        ));
        let style = WS_POPUP | WS_CLIPCHILDREN;
        let extended_style = WS_EX_TOPMOST;
        let window_width = app.config.window_width as i32;
        let window_height = app.layout.input_height;
        let x = (GetSystemMetrics(SM_CXSCREEN) - window_width) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - app.layout.client_height) / 3;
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
        app.window = hwnd;

        app.candidate_window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            candidate_class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            x,
            y + window_height,
            window_width,
            app.layout.candidate_height,
            hwnd,
            null_mut(),
            instance,
            (&mut *app as *mut App).cast::<c_void>(),
        );
        if app.candidate_window.is_null() {
            DestroyWindow(hwnd);
            return Err(io::Error::last_os_error());
        }

        app.candidate_surface = Some(CandidateSurface::new(
            app.config.window_width as i32,
            app.layout.candidate_height,
            app.font,
        )?);

        app.theme = OpenThemeData(
            app.candidate_window,
            wide("CompositedWindow::Window").as_ptr(),
        );
        if app.theme == 0 {
            DestroyWindow(hwnd);
            return Err(io::Error::other("OpenThemeData failed for candidate text"));
        }

        render_candidates(&app)?;

        UpdateWindow(hwnd);
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        ShowWindow(app.candidate_window, SW_SHOWNOACTIVATE);
        ShowWindow(app.edit, SW_SHOW);
        UpdateWindow(app.edit);
        SetForegroundWindow(hwnd);
        SetFocus(app.edit);

        let window_handle = hwnd as usize;
        let _input_thread = thread::Builder::new()
            .name("fwmenu-stdin".to_owned())
            .spawn(move || {
                if input_sender
                    .send(crate::stdin::read_candidates(
                        input_separator,
                        escape_newlines,
                    ))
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

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
