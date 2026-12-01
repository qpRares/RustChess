use crate::{
    board,
    math::Vec2i,
    network::{ClientState, NetworkClient, ServerEvent, Side},
    pieces::{PieceTextures, load_pieces},
    renderer,
};

use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};

use fontdue::Font;

use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
        WindowsAndMessaging::*,
    },
};

const WIDTH: i32 = 800;
const HEIGHT: i32 = 600;

// Framebuffer resources
struct Framebuffer {
    memory_dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    pixels: *mut c_void,

    width: i32,
    height: i32,
}

// 1. Create window
fn create_window() -> HWND {
    unsafe {
        let instance = GetModuleHandleW(null());

        let class_name: Vec<u16> = "RustRendererWindow\0".encode_utf16().collect();

        let window_title: Vec<u16> = "RustChess\0".encode_utf16().collect();

        let window_class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };

        if RegisterClassW(&window_class) == 0 {
            panic!("Failed to register window class");
        }

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            WIDTH,
            HEIGHT,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );

        if hwnd.is_null() {
            panic!("Failed to create window");
        }

        ShowWindow(hwnd, SW_SHOW);

        hwnd
    }
}

// 2. Get client dimensions
fn get_client_size(hwnd: HWND) -> (i32, i32) {
    unsafe {
        let mut rect: RECT = std::mem::zeroed();

        if GetClientRect(hwnd, &mut rect) == 0 {
            panic!("Failed to get client size");
        }

        (rect.right - rect.left, rect.bottom - rect.top)
    }
}

// 3. Create framebuffer
fn create_framebuffer(hwnd: HWND, width: i32, height: i32) -> Framebuffer {
    assert!(width > 0 && height > 0);

    unsafe {
        // Get window device context
        let window_dc = GetDC(hwnd);

        if window_dc.is_null() {
            panic!("Failed to get window DC");
        }

        // Create memory device context
        let memory_dc = CreateCompatibleDC(window_dc);

        if memory_dc.is_null() {
            ReleaseDC(hwnd, window_dc);
            panic!("Failed to create memory DC");
        }

        // Define bitmap information
        let mut bitmap_info: BITMAPINFO = std::mem::zeroed();

        bitmap_info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };

        // Create framebuffer
        let mut pixels: *mut c_void = null_mut();

        let bitmap = CreateDIBSection(
            window_dc,
            &bitmap_info,
            DIB_RGB_COLORS,
            &mut pixels,
            null_mut(),
            0,
        );

        if bitmap.is_null() || pixels.is_null() {
            DeleteDC(memory_dc);
            ReleaseDC(hwnd, window_dc);
            panic!("Failed to create framebuffer");
        }

        // Select bitmap into memory DC
        let old_bitmap = SelectObject(memory_dc, bitmap);

        if old_bitmap.is_null() {
            DeleteObject(bitmap);
            DeleteDC(memory_dc);
            ReleaseDC(hwnd, window_dc);
            panic!("Failed to select bitmap");
        }

        ReleaseDC(hwnd, window_dc);

        Framebuffer {
            memory_dc,
            bitmap,
            old_bitmap,
            pixels,
            width,
            height,
        }
    }
}

type Square = (usize, usize);

#[derive(Default)]
struct InputState {
    selected: Option<Square>,
    pressed: Option<Square>,
    dragging: bool,

    mouse_x: i32,
    mouse_y: i32,
    press_x: i32,
    press_y: i32,

    pending_promotion: Option<String>,
}

// Extract signed mouse coordinates from Win32 LPARAM.
fn mouse_position(lparam: LPARAM) -> (i32, i32) {
    let x = (lparam as u32 & 0xFFFF) as u16 as i16 as i32;
    let y = ((lparam as u32 >> 16) & 0xFFFF) as u16 as i16 as i32;

    (x, y)
}

// Temporary local move handling.
// The chess server will validate moves later.
fn build_move(board: &[[u8; 8]; 8], player: Side, from: Square, to: Square) -> Option<String> {
    if from == to {
        return None;
    }

    let piece = board[from.0][from.1];
    let target = board[to.0][to.1];

    // Only move your own pieces.
    if !player.owns(piece) {
        return None;
    }

    // Cannot capture your own pieces.
    if player.owns(target) {
        return None;
    }

    Some(format!(
        "{}{}{}{}",
        (b'a' + from.1 as u8) as char,
        8 - from.0,
        (b'a' + to.1 as u8) as char,
        8 - to.0,
    ))
}

impl InputState {
    fn mouse_down(
        &mut self,
        board: &[[u8; 8]; 8],
        player: Side,
        square: Option<Square>,
        x: i32,
        y: i32,
    ) {
        self.mouse_x = x;
        self.mouse_y = y;
        self.press_x = x;
        self.press_y = y;
        self.dragging = false;

        self.pressed = square.filter(|&(row, col)| player.owns(board[row][col]));
    }

    fn mouse_move(&mut self, x: i32, y: i32) {
        self.mouse_x = x;
        self.mouse_y = y;

        if self.pressed.is_some() && ((x - self.press_x).abs() > 5 || (y - self.press_y).abs() > 5)
        {
            self.dragging = true;
        }
    }

    fn mouse_up(
        &mut self,
        board: &[[u8; 8]; 8],
        player: Side,
        destination: Option<Square>,
        x: i32,
        y: i32,
    ) -> Option<String> {
        self.mouse_x = x;
        self.mouse_y = y;

        let attempted = if self.dragging {
            match (self.pressed, destination) {
                (Some(from), Some(to)) => match build_move(board, player, from, to) {
                    Some(uci) => {
                        self.selected = None;
                        Some((uci, from, to))
                    }
                    None => {
                        self.selected = Some(from);
                        None
                    }
                },

                _ => {
                    self.selected = None;
                    None
                }
            }
        } else {
            match (self.selected, destination) {
                (None, Some(to)) if player.owns(board[to.0][to.1]) => {
                    self.selected = Some(to);
                    None
                }

                (Some(from), Some(to)) if from == to => {
                    self.selected = None;
                    None
                }

                (Some(from), Some(to)) => match build_move(board, player, from, to) {
                    Some(uci) => {
                        self.selected = None;
                        Some((uci, from, to))
                    }
                    None => {
                        if player.owns(board[to.0][to.1]) {
                            self.selected = Some(to);
                        }
                        None
                    }
                },

                _ => {
                    self.selected = None;
                    None
                }
            }
        };

        self.pressed = None;
        self.dragging = false;

        if let Some((uci, from, to)) = attempted {
            let piece = board[from.0][from.1];

            // Promotion requires an additional UCI character.
            let promotion = (piece == 1 && to.0 == 0) || (piece == 2 && to.0 == 7);

            if promotion {
                self.pending_promotion = Some(uci);
                println!("Promotion: press Q, R, B or N");
                return None;
            }

            return Some(uci);
        }

        None
    }

    fn choose_promotion(&mut self, key: u32) -> Option<String> {
        let promotion = match key {
            0x51 => 'q', // Q
            0x52 => 'r', // R
            0x42 => 'b', // B
            0x4E => 'n', // N
            _ => return None,
        };

        self.pending_promotion
            .take()
            .map(|uci| format!("{uci}{promotion}"))
    }
}

fn send_uci_move(network: &mut NetworkClient, state: &mut ClientState, uci: String) {
    match network.send_move(&uci) {
        Ok(()) => {
            println!("Sent move: {uci}");
            state.awaiting_move = true;
            state.message = format!("Sent {uci} - waiting for server");
        }

        Err(error) => {
            eprintln!("Failed to send {uci}: {error}");
            state.finished = true;
            state.message = format!("Network error: {error}");
        }
    }
}

// 4. Draw into framebuffer
fn draw_frame(
    framebuffer: &Framebuffer,
    font: &Font,
    pieces: &PieceTextures,
    state: &ClientState,
    input: &InputState,
) -> Result<(), String> {
    unsafe {
        let buffer = std::slice::from_raw_parts_mut(
            framebuffer.pixels as *mut u8,
            framebuffer.width as usize * framebuffer.height as usize * 4,
        );

        buffer.fill(0);

        let size = Vec2i {
            x: framebuffer.width,
            y: framebuffer.height,
        };

        let mut display_board = state.board;

        let dragged_piece = if input.dragging {
            input.pressed.and_then(|(row, col)| {
                let piece = state.board[row][col];

                if piece != 0 {
                    display_board[row][col] = 0;
                    Some(piece)
                } else {
                    None
                }
            })
        } else {
            None
        };

        let selected = if input.dragging {
            input.pressed
        } else {
            input.selected
        };

        board::draw_board(
            buffer,
            size,
            font,
            &display_board,
            pieces,
            selected,
            state.black_view(),
        )?;

        crate::ui::draw_hud(buffer, size, font, state);

        if let Some(piece) = dragged_piece {
            let square = board::square_size(size);

            crate::pieces::draw_piece(
                buffer,
                size,
                pieces,
                piece,
                input.mouse_x - square / 2,
                input.mouse_y - square / 2,
            )?;
        }
    }

    Ok(())
}

// 5. Present framebuffer to window
fn present_frame(hwnd: HWND, framebuffer: &Framebuffer) {
    unsafe {
        let window_dc = GetDC(hwnd);

        if window_dc.is_null() {
            return;
        }

        BitBlt(
            window_dc,
            0,
            0,
            framebuffer.width,
            framebuffer.height,
            framebuffer.memory_dc,
            0,
            0,
            SRCCOPY,
        );

        ReleaseDC(hwnd, window_dc);
    }
}

// 6. Main loop

fn main_loop(hwnd: HWND, mut framebuffer: Framebuffer, font: &Font, mut network: NetworkClient) {
    let mut state = ClientState::default();
    let mut input = InputState::default();
    let mut pieces: Option<PieceTextures> = None;
    let mut last_clock_refresh = Instant::now();

    unsafe {
        let mut running = true;
        let mut msg: MSG = std::mem::zeroed();

        while running {
            // Receive all pending TCP events without blocking rendering.
            for event in network.drain_events() {
                let reset_input = matches!(
                    &event,
                    ServerEvent::Render { .. }
                        | ServerEvent::Result(_)
                        | ServerEvent::Closed
                        | ServerEvent::Error(_)
                );

                state.handle_event(event);

                if reset_input {
                    input = InputState::default();
                }
            }

            // Process Windows events.
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    running = false;
                    break;
                }

                match msg.message {
                    WM_LBUTTONDOWN => {
                        if state.can_move()
                            && input.pending_promotion.is_none()
                            && let Some(player) = state.player
                        {
                            let (x, y) = mouse_position(msg.lParam);
                            let (width, height) = get_client_size(hwnd);

                            let size = Vec2i {
                                x: width,
                                y: height,
                            };

                            let square = board::mouse_to_square(size, x, y, state.black_view());

                            input.mouse_down(&state.board, player, square, x, y);

                            if input.pressed.is_some() {
                                SetCapture(hwnd);
                            }
                        }
                    }

                    WM_MOUSEMOVE => {
                        let (x, y) = mouse_position(msg.lParam);
                        input.mouse_move(x, y);
                    }

                    WM_LBUTTONUP => {
                        if input.pressed.is_some() && ReleaseCapture() == 0 {
                            eprintln!("Failed to release mouse capture");
                        }

                        if state.can_move() && input.pending_promotion.is_none() {
                            if let Some(player) = state.player {
                                let (x, y) = mouse_position(msg.lParam);
                                let (width, height) = get_client_size(hwnd);

                                let size = Vec2i {
                                    x: width,
                                    y: height,
                                };

                                let square = board::mouse_to_square(size, x, y, state.black_view());

                                if let Some(uci) =
                                    input.mouse_up(&state.board, player, square, x, y)
                                {
                                    send_uci_move(&mut network, &mut state, uci);
                                }
                            }
                        } else {
                            input.pressed = None;
                            input.dragging = false;
                        }
                    }

                    WM_KEYDOWN => {
                        if state.can_move()
                            && let Some(uci) = input.choose_promotion(msg.wParam as u32)
                        {
                            send_uci_move(&mut network, &mut state, uci);
                        }
                    }

                    _ => {}
                }

                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if last_clock_refresh.elapsed() >= Duration::from_millis(200) {
                last_clock_refresh = Instant::now();
            }

            if !running {
                break;
            }

            let (width, height) = get_client_size(hwnd);

            if width <= 0 || height <= 0 {
                std::thread::sleep(std::time::Duration::from_millis(16));
                continue;
            }

            // Recreate framebuffer after resize.
            if width != framebuffer.width || height != framebuffer.height {
                let new_framebuffer = create_framebuffer(hwnd, width, height);

                let old_framebuffer = std::mem::replace(&mut framebuffer, new_framebuffer);

                destroy_framebuffer(old_framebuffer);
            }

            let size = Vec2i {
                x: framebuffer.width,
                y: framebuffer.height,
            };

            let square = board::square_size(size);

            // Rasterize SVG textures only when square size changes.
            if square > 0 && pieces.as_ref().map(|p| p.square_size) != Some(square as u32) {
                match load_pieces(square as u32) {
                    Ok(textures) => {
                        pieces = Some(textures);
                    }

                    Err(error) => {
                        eprintln!("Failed to load pieces: {error}");
                        break;
                    }
                }
            }

            if let Some(textures) = &pieces
                && let Err(error) = draw_frame(&framebuffer, font, textures, &state, &input)
            {
                eprintln!("Rendering error: {error}");
                break;
            }

            present_frame(hwnd, &framebuffer);

            std::thread::sleep(std::time::Duration::from_millis(16));
        }
    }

    network.close();
    destroy_framebuffer(framebuffer);
}

// 7. Cleanup framebuffer
fn destroy_framebuffer(framebuffer: Framebuffer) {
    unsafe {
        SelectObject(framebuffer.memory_dc, framebuffer.old_bitmap);

        DeleteObject(framebuffer.bitmap);
        DeleteDC(framebuffer.memory_dc);
    }
}

// Windows event handler
unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }

            WM_KEYDOWN => {
                if wparam as u32 == 0x1B {
                    println!("Escape");
                    DestroyWindow(hwnd);
                }
                0
            }

            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

// 8. Run
pub fn run() {
    let address = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:50555".to_string());

    let network = match NetworkClient::connect(&address) {
        Ok(network) => network,
        Err(error) => {
            eprintln!("Failed to connect to {address}: {error}");
            return;
        }
    };

    let font = match renderer::text::load_font() {
        Ok(font) => font,
        Err(error) => {
            eprintln!("Failed to load font: {error}");
            return;
        }
    };

    let hwnd = create_window();

    let (width, height) = get_client_size(hwnd);

    assert!(width > 0 && height > 0);

    let framebuffer = create_framebuffer(hwnd, width, height);

    main_loop(hwnd, framebuffer, &font, network);
}
