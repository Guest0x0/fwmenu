use std::io::{self, IsTerminal, Read};

#[cfg(windows)]
use std::io::Write;

use skim::fuzzy_matcher::{FuzzyMatcher, skim::SkimMatcherV2};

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

fn parse_candidates(input: &str) -> Vec<Candidate> {
    input
        .split_terminator('\n')
        .enumerate()
        .map(|(input_order, line)| Candidate {
            text: line.strip_suffix('\r').unwrap_or(line).to_owned(),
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

fn read_stdin() -> io::Result<Vec<Candidate>> {
    let mut stdin = io::stdin();
    if stdin.is_terminal() {
        return Ok(Vec::new());
    }

    let mut input = String::new();
    stdin.read_to_string(&mut input)?;
    Ok(parse_candidates(&input))
}

#[cfg(windows)]
fn main() {
    match read_stdin().and_then(platform::run) {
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

    use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap, CreateCompatibleDC,
        CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DeleteDC, DeleteObject,
        DrawTextW, EndPaint, FF_DONTCARE, FW_NORMAL, FillRect, GetTextExtentPoint32W, HBRUSH, HDC,
        HFONT, HGDIOBJ, IntersectClipRect, InvalidateRect, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
        RestoreDC, SRCCOPY, SaveDC, SelectObject, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
        TextOutW,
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
        CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
        DispatchMessageW, EN_CHANGE, ES_AUTOHSCROLL, GWLP_USERDATA, GetClientRect, GetMessageW,
        GetSystemMetrics, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, IDC_ARROW,
        LoadCursorW, MSG, MoveWindow, PostQuitMessage, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN,
        SW_SHOW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
        TranslateMessage, WM_APP, WM_CHAR, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT,
        WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
        WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_SETFONT, WM_SIZE, WNDCLASSW,
        WS_BORDER, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE, WS_EX_TOPMOST, WS_POPUP,
        WS_TABSTOP, WS_VISIBLE,
    };

    use super::{Candidate, Match, fuzzy_matches};

    const CLASS_NAME: &str = "fwmenu.window";
    const EDIT_ID: usize = 100;
    const SEARCH_HEIGHT: i32 = 58;
    const STATUS_HEIGHT: i32 = 24;
    const FOOTER_HEIGHT: i32 = 28;
    const ROW_HEIGHT: i32 = 31;
    const PAD: i32 = 14;
    const WINDOW_WIDTH: i32 = 720;
    const WINDOW_HEIGHT: i32 = 430;

    const MSG_MOVE_UP: u32 = WM_APP + 1;
    const MSG_MOVE_DOWN: u32 = WM_APP + 2;
    const MSG_PAGE_UP: u32 = WM_APP + 3;
    const MSG_PAGE_DOWN: u32 = WM_APP + 4;
    const MSG_ACCEPT: u32 = WM_APP + 5;
    const MSG_CANCEL: u32 = WM_APP + 6;

    const BG: COLORREF = rgb(30, 30, 34);
    const INPUT_BG: COLORREF = rgb(42, 42, 48);
    const TEXT: COLORREF = rgb(238, 238, 242);
    const MUTED: COLORREF = rgb(150, 152, 162);
    const SELECTED_BG: COLORREF = rgb(53, 61, 79);
    const ACCENT: COLORREF = rgb(104, 151, 255);

    const fn rgb(red: u8, green: u8, blue: u8) -> COLORREF {
        red as COLORREF | ((green as COLORREF) << 8) | ((blue as COLORREF) << 16)
    }

    struct App {
        candidates: Vec<Candidate>,
        matches: Vec<Match>,
        query: String,
        selected: usize,
        first_visible: usize,
        chosen: Option<String>,
        edit: HWND,
        font: HFONT,
        input_brush: HBRUSH,
        background_brush: HBRUSH,
    }

    impl App {
        fn new(candidates: Vec<Candidate>) -> Self {
            let matches = fuzzy_matches(&candidates, "");
            Self {
                candidates,
                matches,
                query: String::new(),
                selected: 0,
                first_visible: 0,
                chosen: None,
                edit: null_mut(),
                font: null_mut(),
                input_brush: null_mut(),
                background_brush: null_mut(),
            }
        }

        fn refresh(&mut self) {
            self.matches = fuzzy_matches(&self.candidates, &self.query);
            self.selected = 0;
            self.first_visible = 0;
        }

        fn visible_rows(&self, hwnd: HWND) -> usize {
            let mut rect: RECT = unsafe { zeroed() };
            unsafe { GetClientRect(hwnd, &mut rect) };
            ((rect.bottom - SEARCH_HEIGHT - STATUS_HEIGHT - FOOTER_HEIGHT) / ROW_HEIGHT).max(1)
                as usize
        }

        fn keep_selection_visible(&mut self, hwnd: HWND) {
            let rows = self.visible_rows(hwnd);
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
            self.keep_selection_visible(hwnd);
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
                if !self.background_brush.is_null() {
                    DeleteObject(self.background_brush as HGDIOBJ);
                }
            }
        }
    }

    pub(super) fn run(candidates: Vec<Candidate>) -> io::Result<Option<String>> {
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

            let mut app = Box::new(App::new(candidates));
            let x = (GetSystemMetrics(SM_CXSCREEN) - WINDOW_WIDTH) / 2;
            let y = (GetSystemMetrics(SM_CYSCREEN) - WINDOW_HEIGHT) / 3;
            let title = wide("fwmenu");
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_BORDER | WS_CLIPCHILDREN,
                x,
                y,
                WINDOW_WIDTH,
                WINDOW_HEIGHT,
                null_mut(),
                null_mut(),
                instance,
                (&mut *app as *mut App).cast::<c_void>(),
            );
            if hwnd.is_null() {
                return Err(io::Error::last_os_error());
            }

            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            SetFocus(app.edit);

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
            Ok(app.chosen.take())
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
                    -19,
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
                    wide("Segoe UI").as_ptr(),
                );
                app.input_brush = CreateSolidBrush(INPUT_BG);
                app.background_brush = CreateSolidBrush(BG);

                let edit_class = wide("EDIT");
                app.edit = CreateWindowExW(
                    WS_EX_CLIENTEDGE,
                    edit_class.as_ptr(),
                    null(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                    PAD,
                    12,
                    WINDOW_WIDTH - PAD * 2,
                    32,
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
                MoveWindow(app.edit, PAD, 12, (width - PAD * 2).max(20), 32, 1);
                app.keep_selection_visible(hwnd);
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
            MSG_MOVE_UP => {
                app.move_selection(hwnd, -1);
                0
            }
            MSG_MOVE_DOWN => {
                app.move_selection(hwnd, 1);
                0
            }
            MSG_PAGE_UP => {
                app.move_selection(hwnd, -(app.visible_rows(hwnd) as isize));
                0
            }
            MSG_PAGE_DOWN => {
                app.move_selection(hwnd, app.visible_rows(hwnd) as isize);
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
            WM_MOUSEWHEEL => {
                let delta = hiword(wparam) as i16;
                app.move_selection(hwnd, if delta > 0 { -3 } else { 3 });
                0
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let y = hiword(lparam as usize) as i16 as i32;
                let list_top = SEARCH_HEIGHT + STATUS_HEIGHT;
                let mut client: RECT = unsafe { zeroed() };
                unsafe { GetClientRect(hwnd, &mut client) };
                if y >= list_top && y < client.bottom - FOOTER_HEIGHT {
                    let row = ((y - list_top) / ROW_HEIGHT) as usize + app.first_visible;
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
                SetTextColor(dc, TEXT);
                SetBkColor(dc, INPUT_BG);
                app.input_brush as LRESULT
            },
            WM_ERASEBKGND => 1,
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
                VK_TAB if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 => Some(MSG_MOVE_UP),
                VK_TAB => Some(MSG_MOVE_DOWN),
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
        } else if message == WM_NCDESTROY {
            unsafe { RemoveWindowSubclass(hwnd, Some(edit_proc), EDIT_ID) };
        }
        unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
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
            FillRect(dc, &client, app.background_brush);
            SetBkMode(dc, TRANSPARENT as i32);
        }

        let status = if app.matches.len() == 1 {
            "1 match".to_owned()
        } else {
            format!("{} matches", app.matches.len())
        };
        draw_plain(dc, &status, PAD, SEARCH_HEIGHT + 2, MUTED);

        let list_top = SEARCH_HEIGHT + STATUS_HEIGHT;
        let rows = app.visible_rows(hwnd);
        if app.matches.is_empty() {
            draw_plain(dc, "No matches", PAD, list_top + 8, MUTED);
        } else {
            for (visual_row, found) in app
                .matches
                .iter()
                .skip(app.first_visible)
                .take(rows)
                .enumerate()
            {
                let result_index = app.first_visible + visual_row;
                let top = list_top + visual_row as i32 * ROW_HEIGHT;
                let selected = result_index == app.selected;
                if selected {
                    let brush = unsafe { CreateSolidBrush(SELECTED_BG) };
                    let row_rect = RECT {
                        left: 7,
                        top,
                        right: width - 7,
                        bottom: top + ROW_HEIGHT,
                    };
                    unsafe {
                        FillRect(dc, &row_rect, brush);
                        DeleteObject(brush as HGDIOBJ);
                    }
                    let accent = unsafe { CreateSolidBrush(ACCENT) };
                    let accent_rect = RECT {
                        left: 7,
                        top,
                        right: 10,
                        bottom: top + ROW_HEIGHT,
                    };
                    unsafe {
                        FillRect(dc, &accent_rect, accent);
                        DeleteObject(accent as HGDIOBJ);
                    }
                }
                let item = &app.candidates[found.candidate].text;
                unsafe {
                    draw_highlighted(dc, item, &found.indices, PAD, top + 5, width - PAD * 2)
                };
            }
        }

        let hint = "Enter select   Esc cancel   ↑↓ / Tab navigate";
        let mut hint_rect = RECT {
            left: PAD,
            top: height - FOOTER_HEIGHT,
            right: width - PAD,
            bottom: height,
        };
        unsafe {
            SetTextColor(dc, MUTED);
            DrawTextW(
                dc,
                wide(hint).as_ptr(),
                -1,
                &mut hint_rect,
                0x0000_0004 | 0x0000_0020 | 0x0000_0001,
            );
            BitBlt(target_dc, 0, 0, width, height, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old_font);
            SelectObject(dc, old_bitmap);
            DeleteObject(bitmap as HGDIOBJ);
            DeleteDC(dc);
            EndPaint(hwnd, &paint);
        }
    }

    unsafe fn draw_highlighted(dc: HDC, text: &str, indices: &[usize], x: i32, y: i32, width: i32) {
        let saved = unsafe { SaveDC(dc) };
        unsafe { IntersectClipRect(dc, x, y, x + width, y + ROW_HEIGHT) };
        let mut cursor = x;
        let mut run = String::new();
        let mut run_is_match = false;

        for (char_index, character) in text.chars().enumerate() {
            let is_match = indices.binary_search(&char_index).is_ok();
            if !run.is_empty() && is_match != run_is_match {
                cursor += unsafe { draw_run(dc, &run, cursor, y, run_is_match) };
                run.clear();
            }
            run_is_match = is_match;
            run.push(character);
        }
        if !run.is_empty() {
            unsafe { draw_run(dc, &run, cursor, y, run_is_match) };
        }
        unsafe { RestoreDC(dc, saved) };
    }

    unsafe fn draw_run(dc: HDC, text: &str, x: i32, y: i32, matched: bool) -> i32 {
        let encoded: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            SetTextColor(dc, if matched { ACCENT } else { TEXT });
            TextOutW(dc, x, y, encoded.as_ptr(), encoded.len() as i32);
        }
        let mut size: SIZE = unsafe { zeroed() };
        unsafe { GetTextExtentPoint32W(dc, encoded.as_ptr(), encoded.len() as i32, &mut size) };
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
            parse_candidates("alpha\r\nbeta\n"),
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
    fn empty_input_has_no_candidates() {
        assert!(parse_candidates("").is_empty());
    }

    #[test]
    fn empty_query_preserves_input_order() {
        let candidates = parse_candidates("zeta\nalpha\nbeta\n");
        let matches = fuzzy_matches(&candidates, "");
        let texts: Vec<_> = matches
            .iter()
            .map(|item| &candidates[item.candidate].text)
            .collect();
        assert_eq!(texts, ["zeta", "alpha", "beta"]);
    }

    #[test]
    fn fuzzy_query_filters_and_returns_highlights() {
        let candidates = parse_candidates("Firefox\nFile Explorer\nTerminal\n");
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
        let candidates = parse_candidates("alphabet\nalpha\nbeta\n");
        let matches = fuzzy_matches(&candidates, "alp   bet");

        assert_eq!(matches.len(), 1);
        assert_eq!(candidates[matches[0].candidate].text, "alphabet");
        assert_eq!(matches[0].indices, [0, 1, 2, 5, 6, 7]);
    }

    #[test]
    fn every_space_separated_pattern_must_match() {
        let candidates = parse_candidates("red green blue\nred green\ngreen blue\n");
        let matches = fuzzy_matches(&candidates, "red blue");

        assert_eq!(matches.len(), 1);
        assert_eq!(candidates[matches[0].candidate].text, "red green blue");
    }
}
