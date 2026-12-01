use crate::{
    board,
    math::Vec2i,
    network::{ClientState, NetworkClient, ServerEvent, Side},
    pieces::{PieceTextures, load_pieces},
    renderer,
};

use fontdue::Font;

use std::{
    error::Error,
    ffi::c_void,
    fs::File,
    io,
    os::fd::{AsFd, AsRawFd, FromRawFd},
    ptr,
    time::{Duration, Instant},
};

use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, WEnum, delegate_noop,
    protocol::{
        wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm,
        wl_shm_pool, wl_surface,
    },
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const WIDTH: i32 = 800;
const HEIGHT: i32 = 600;
const RENDER_FRAMES_PER_SECOND: u32 = 144;
const BTN_LEFT: u32 = 0x110;

// Wayland state and chess UI state, all owned by the UI thread.
struct App {
    running: bool,
    configured: bool,

    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm_base: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    surface: Option<wl_surface::WlSurface>,
    cursor: Option<Cursor>,

    framebuffers: Vec<Option<Framebuffer>>,
    width: i32,
    height: i32,
    pending_size: Option<(i32, i32)>,
    resize_requested: Option<(i32, i32)>,
    generation: u64,

    state: ClientState,
    input: InputState,
    pending_moves: Vec<String>,
}

struct Window {
    surface: wl_surface::WlSurface,
    xdg_surface: xdg_surface::XdgSurface,
    toplevel: xdg_toplevel::XdgToplevel,
}

struct Framebuffer {
    mapped: *mut c_void,
    buffer: wl_buffer::WlBuffer,
    _file: File,
    busy: bool,
    width: i32,
    height: i32,
    buffer_size: usize,
    generation: u64,
}

// A small ARGB pointer cursor, so it remains visible on Wayland compositors.
struct Cursor {
    surface: wl_surface::WlSurface,
    buffer: wl_buffer::WlBuffer,
    _file: File,
    mapped: *mut c_void,
    buffer_size: usize,
}

fn init_wayland() -> Result<(Connection, EventQueue<App>, QueueHandle<App>, App), Box<dyn Error>> {
    let conn = Connection::connect_to_env()?;
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();

    let mut app = App {
        running: true,
        configured: false,
        compositor: None,
        shm: None,
        wm_base: None,
        seat: None,
        pointer: None,
        keyboard: None,
        surface: None,
        cursor: None,
        framebuffers: Vec::new(),
        width: WIDTH,
        height: HEIGHT,
        pending_size: None,
        resize_requested: None,
        generation: 0,
        state: ClientState::default(),
        input: InputState::default(),
        pending_moves: Vec::new(),
    };

    conn.display().get_registry(&qh, ());
    queue.roundtrip(&mut app)?;

    if app.compositor.is_none() {
        return Err(io::Error::other("No wl_compositor").into());
    }
    if app.shm.is_none() {
        return Err(io::Error::other("No wl_shm").into());
    }
    if app.wm_base.is_none() {
        return Err(io::Error::other("No xdg_wm_base").into());
    }
    if app.seat.is_none() {
        return Err(io::Error::other("No wl_seat (mouse/keyboard)").into());
    }

    Ok((conn, queue, qh, app))
}

fn create_window(app: &mut App, qh: &QueueHandle<App>) -> Window {
    let compositor = app.compositor.as_ref().unwrap();
    let wm_base = app.wm_base.as_ref().unwrap();

    let surface = compositor.create_surface(qh, ());
    let xdg = wm_base.get_xdg_surface(&surface, qh, ());
    let toplevel = xdg.get_toplevel(qh, ());
    toplevel.set_title("RustChess".to_string());

    app.surface = Some(surface.clone());

    Window {
        surface,
        xdg_surface: xdg,
        toplevel,
    }
}

// Create a minimal arrow cursor with a proper Wayland cursor surface.
fn create_cursor(app: &mut App, qh: &QueueHandle<App>) -> Result<(), Box<dyn Error>> {
    const SIDE: i32 = 20;
    const STRIDE: i32 = SIDE * 4;
    const BYTES: usize = (SIDE * STRIDE) as usize;

    let fd = unsafe { libc::memfd_create(c"rust-chess-cursor".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error().into());
    }
    let file = unsafe { File::from_raw_fd(fd) };
    file.set_len(BYTES as u64)?;
    let mapped = unsafe {
        libc::mmap(
            ptr::null_mut(),
            BYTES,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            file.as_raw_fd(),
            0,
        )
    };
    if mapped == libc::MAP_FAILED {
        return Err(io::Error::last_os_error().into());
    }

    let pixels = unsafe { std::slice::from_raw_parts_mut(mapped as *mut u8, BYTES) };
    pixels.fill(0);
    for y in 0..16_usize {
        for x in 0..=y / 2 {
            let index = (y * SIDE as usize + x) * 4;
            let edge = x == 0 || x == y / 2 || y == 15;
            let value = if edge { 0 } else { 255 };
            pixels[index..index + 4].copy_from_slice(&[value, value, value, 255]);
        }
    }

    let shm = app.shm.as_ref().unwrap();
    let compositor = app.compositor.as_ref().unwrap();
    let pool = shm.create_pool(file.as_fd(), BYTES as i32, qh, ());
    let buffer = pool.create_buffer(0, SIDE, SIDE, STRIDE, wl_shm::Format::Argb8888, qh, ());
    pool.destroy();
    let surface = compositor.create_surface(qh, ());

    app.cursor = Some(Cursor {
        surface,
        buffer,
        _file: file,
        mapped,
        buffer_size: BYTES,
    });
    Ok(())
}

fn destroy_cursor(app: &mut App) {
    if let Some(cursor) = app.cursor.take() {
        cursor.surface.destroy();
        cursor.buffer.destroy();
        unsafe {
            libc::munmap(cursor.mapped, cursor.buffer_size);
        }
    }
}

// 3. Create framebuffer
fn create_framebuffer(
    shm: &wl_shm::WlShm,
    qh: &QueueHandle<App>,
    index: usize,
    width: i32,
    height: i32,
    generation: u64,
) -> Result<Framebuffer, Box<dyn Error>> {
    if width <= 0 || height <= 0 {
        return Err(io::Error::other("Invalid framebuffer dimensions").into());
    }

    let stride = width
        .checked_mul(4)
        .ok_or_else(|| io::Error::other("Framebuffer stride overflow"))?;
    let byte_count = stride
        .checked_mul(height)
        .ok_or_else(|| io::Error::other("Framebuffer size overflow"))?;
    let buffer_size = byte_count as usize;

    // Create shared memory file
    let fd = unsafe { libc::memfd_create(c"rust-framebuffer".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error().into());
    }
    let file = unsafe { File::from_raw_fd(fd) };
    file.set_len(buffer_size as u64)?;

    // Map shared memory
    let mapped = unsafe {
        libc::mmap(
            ptr::null_mut(),
            buffer_size,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            file.as_raw_fd(),
            0,
        )
    };
    if mapped == libc::MAP_FAILED {
        return Err(io::Error::last_os_error().into());
    }

    // Create pool and buffer
    let pool = shm.create_pool(file.as_fd(), byte_count, qh, ());
    let buffer = pool.create_buffer(
        0,
        width,
        height,
        stride,
        wl_shm::Format::Xrgb8888,
        qh,
        index,
    );
    pool.destroy();

    Ok(Framebuffer {
        mapped,
        buffer,
        _file: file,
        busy: false,
        width,
        height,
        buffer_size,
        generation,
    })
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
            16 => 'q', // KEY_Q (Linux evdev)
            19 => 'r', // KEY_R
            48 => 'b', // KEY_B
            49 => 'n', // KEY_N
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
    framebuffer: &mut Framebuffer,
    font: &Font,
    pieces: &PieceTextures,
    state: &ClientState,
    input: &InputState,
) -> Result<(), String> {
    unsafe {
        let buffer =
            std::slice::from_raw_parts_mut(framebuffer.mapped as *mut u8, framebuffer.buffer_size);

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

// 5. Present framebuffer (called by our own timer, not wl_surface.frame)
fn present_frame(app: &mut App, index: usize) {
    let surface = app.surface.as_ref().unwrap();
    let framebuffer = app.framebuffers[index].as_mut().unwrap();

    surface.attach(Some(&framebuffer.buffer), 0, 0);
    surface.damage(0, 0, framebuffer.width, framebuffer.height);
    surface.commit();

    // Do not write to this buffer until wl_buffer::Release.
    framebuffer.busy = true;
}

// 6. Destroy one framebuffer
fn destroy_framebuffer(app: &mut App, index: usize) {
    if let Some(slot) = app.framebuffers.get_mut(index) {
        if let Some(framebuffer) = slot.take() {
            framebuffer.buffer.destroy();
            unsafe {
                libc::munmap(framebuffer.mapped, framebuffer.buffer_size);
            }
        }
    }
}

// 7. Recreate buffers after a resize
fn resize_framebuffers(
    app: &mut App,
    qh: &QueueHandle<App>,
    width: i32,
    height: i32,
) -> Result<(), Box<dyn Error>> {
    if width <= 0 || height <= 0 {
        return Ok(());
    }
    if app.width == width && app.height == height && !app.framebuffers.is_empty() {
        return Ok(());
    }

    let shm = app.shm.as_ref().unwrap().clone();
    let new_generation = app.generation + 1;
    let first_index = app.framebuffers.len();

    // Allocate both first, then replace the current generation.
    let first = create_framebuffer(&shm, qh, first_index, width, height, new_generation)?;
    let second = match create_framebuffer(&shm, qh, first_index + 1, width, height, new_generation)
    {
        Ok(fb) => fb,
        Err(err) => {
            first.buffer.destroy();
            unsafe {
                libc::munmap(first.mapped, first.buffer_size);
            }
            return Err(err);
        }
    };

    app.framebuffers.push(Some(first));
    app.framebuffers.push(Some(second));
    app.width = width;
    app.height = height;
    app.generation = new_generation;

    for index in 0..first_index {
        let obsolete = app.framebuffers[index]
            .as_ref()
            .is_some_and(|fb| fb.generation != app.generation && !fb.busy);
        if obsolete {
            destroy_framebuffer(app, index);
        }
    }

    println!("Window resized: {}x{}", width, height);
    Ok(())
}

// 8. Try drawing at the engine's render deadline
fn try_render_frame(app: &mut App, font: &Font, pieces: &PieceTextures) -> Result<(), String> {
    if !app.configured {
        return Ok(());
    }

    let Some(index) = app.framebuffers.iter().position(|slot| {
        slot.as_ref()
            .is_some_and(|fb| !fb.busy && fb.generation == app.generation)
    }) else {
        // Both buffers are still owned by the compositor: skip this render.
        return Ok(());
    };

    draw_frame(
        app.framebuffers[index].as_mut().unwrap(),
        font,
        pieces,
        &app.state,
        &app.input,
    )?;
    present_frame(app, index);
    Ok(())
}

// Wayland callbacks record moves here; main_loop sends them over TCP.
impl App {
    fn mouse_button(&mut self, pressed: bool) {
        let x = self.input.mouse_x;
        let y = self.input.mouse_y;
        let size = Vec2i {
            x: self.width,
            y: self.height,
        };
        let square = board::mouse_to_square(size, x, y, self.state.black_view());

        if pressed {
            if self.state.can_move() && self.input.pending_promotion.is_none() {
                if let Some(player) = self.state.player {
                    self.input
                        .mouse_down(&self.state.board, player, square, x, y);
                }
            }
        } else if self.state.can_move() && self.input.pending_promotion.is_none() {
            if let Some(player) = self.state.player {
                if let Some(uci) = self.input.mouse_up(&self.state.board, player, square, x, y) {
                    self.pending_moves.push(uci);
                }
            }
        } else {
            self.input.pressed = None;
            self.input.dragging = false;
        }
    }
}

fn main_loop(
    queue: &mut EventQueue<App>,
    app: &mut App,
    window: &Window,
    qh: &QueueHandle<App>,
    font: &Font,
    network: &mut NetworkClient,
) -> Result<(), Box<dyn Error>> {
    // Initial empty commit: required for xdg_surface configure.
    window.surface.commit();

    let render_step = Duration::from_secs_f64(1.0 / RENDER_FRAMES_PER_SECOND as f64);
    let mut next_render = Instant::now();
    let mut pieces: Option<PieceTextures> = None;

    while app.running {
        // NetworkClient's reader thread blocks on TCP; the UI only drains mpsc.
        for event in network.drain_events() {
            let reset_input = matches!(
                &event,
                ServerEvent::Render { .. }
                    | ServerEvent::Result(_)
                    | ServerEvent::Closed
                    | ServerEvent::Error(_)
            );
            app.state.handle_event(event);
            if reset_input {
                app.input = InputState::default();
                app.pending_moves.clear();
            }
        }

        queue.dispatch_pending(app)?;
        if !app.running {
            break;
        }

        // Pointer and keyboard callbacks run on the Wayland event thread.
        for uci in std::mem::take(&mut app.pending_moves) {
            if app.state.can_move() {
                send_uci_move(network, &mut app.state, uci);
            }
        }

        // Handle resizing outside callbacks.
        if let Some((width, height)) = app.resize_requested.take() {
            resize_framebuffers(app, qh, width, height)?;
        }

        let now = Instant::now();
        if now >= next_render {
            let size = Vec2i {
                x: app.width,
                y: app.height,
            };
            let square = board::square_size(size);

            // Rasterize SVG textures only if the actual square size changes.
            if square > 0 && pieces.as_ref().map(|p| p.square_size) != Some(square as u32) {
                pieces = Some(load_pieces(square as u32).map_err(io::Error::other)?);
            }

            if let Some(ref textures) = pieces {
                try_render_frame(app, font, textures).map_err(io::Error::other)?;
            }

            next_render += render_step;
            if next_render <= now {
                next_render = now + render_step;
            }
        }

        queue.flush()?;

        // Same ppoll event loop as the original Wayland renderer.
        let wait = next_render.saturating_duration_since(Instant::now());
        let timeout = libc::timespec {
            tv_sec: wait.as_secs() as libc::time_t,
            tv_nsec: wait.subsec_nanos() as libc::c_long,
        };

        let Some(read_guard) = queue.prepare_read() else {
            continue;
        };
        let mut fd = libc::pollfd {
            fd: read_guard.connection_fd().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let result = unsafe { libc::ppoll(&mut fd, 1, &timeout, ptr::null()) };

        if result > 0 {
            read_guard.read()?;
            queue.dispatch_pending(app)?;
        } else {
            drop(read_guard);
            if result < 0 {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::Interrupted {
                    return Err(error.into());
                }
            }
        }
    }
    Ok(())
}

// 10. Cleanup framebuffers
fn destroy_framebuffers(app: &mut App) {
    for index in 0..app.framebuffers.len() {
        destroy_framebuffer(app, index);
    }
}

// 11. Cleanup window
fn destroy_window(window: Window) {
    window.toplevel.destroy();
    window.xdg_surface.destroy();
    window.surface.destroy();
}

// Registry
impl Dispatch<wl_registry::WlRegistry, ()> for App {
    fn event(
        app: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => app.compositor = Some(registry.bind(name, 1, qh, ())),
                "wl_shm" => app.shm = Some(registry.bind(name, 1, qh, ())),
                "wl_seat" => app.seat = Some(registry.bind(name, 1, qh, ())),
                "xdg_wm_base" => app.wm_base = Some(registry.bind(name, 1, qh, ())),
                _ => {}
            }
        }
    }
}

// Ping / Pong
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for App {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm.pong(serial);
        }
    }
}

// Window configuration
impl Dispatch<xdg_surface::XdgSurface, ()> for App {
    fn event(
        app: &mut Self,
        xdg: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial, .. } = event {
            xdg.ack_configure(serial);

            let (proposed_width, proposed_height) = app.pending_size.take().unwrap_or((0, 0));
            let width = if proposed_width > 0 {
                proposed_width
            } else {
                app.width
            };
            let height = if proposed_height > 0 {
                proposed_height
            } else {
                app.height
            };

            if !app.configured || width != app.width || height != app.height {
                app.resize_requested = Some((width, height));
            }
            app.configured = true;
        }
    }
}

// Buffer release
impl Dispatch<wl_buffer::WlBuffer, usize> for App {
    fn event(
        app: &mut Self,
        _: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            let mut obsolete = false;
            if let Some(Some(framebuffer)) = app.framebuffers.get_mut(*index) {
                framebuffer.busy = false;
                obsolete = framebuffer.generation != app.generation;
            }
            if obsolete {
                destroy_framebuffer(app, *index);
            }
        }
    }
}

// Close + resize events
impl Dispatch<xdg_toplevel::XdgToplevel, ()> for App {
    fn event(
        app: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => {
                app.pending_size = Some((width, height));
            }
            xdg_toplevel::Event::Close => app.running = false,
            _ => {}
        }
    }
}

// Unused events
delegate_noop!(App: ignore wl_compositor::WlCompositor);
delegate_noop!(App: ignore wl_surface::WlSurface);
delegate_noop!(App: ignore wl_shm::WlShm);
delegate_noop!(App: ignore wl_shm_pool::WlShmPool);

// Enable input devices advertised by the compositor.
impl Dispatch<wl_seat::WlSeat, ()> for App {
    fn event(
        app: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        {
            if capabilities.contains(wl_seat::Capability::Pointer) {
                if app.pointer.is_none() {
                    app.pointer = Some(seat.get_pointer(qh, ()));
                }
            } else {
                app.pointer = None;
                app.input.pressed = None;
                app.input.dragging = false;
            }

            if capabilities.contains(wl_seat::Capability::Keyboard) {
                if app.keyboard.is_none() {
                    app.keyboard = Some(seat.get_keyboard(qh, ()));
                }
            } else {
                app.keyboard = None;
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for App {
    fn event(
        app: &mut Self,
        pointer: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface_x,
                surface_y,
                ..
            } => {
                if let Some(ref cursor) = app.cursor {
                    pointer.set_cursor(serial, Some(&cursor.surface), 0, 0);
                    cursor.surface.attach(Some(&cursor.buffer), 0, 0);
                    cursor.surface.damage(0, 0, 20, 20);
                    cursor.surface.commit();
                }
                app.input
                    .mouse_move(surface_x.round() as i32, surface_y.round() as i32);
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                app.input
                    .mouse_move(surface_x.round() as i32, surface_y.round() as i32);
            }
            wl_pointer::Event::Button {
                button: BTN_LEFT,
                state: WEnum::Value(wl_pointer::ButtonState::Pressed),
                ..
            } => app.mouse_button(true),
            wl_pointer::Event::Button {
                button: BTN_LEFT,
                state: WEnum::Value(wl_pointer::ButtonState::Released),
                ..
            } => app.mouse_button(false),
            wl_pointer::Event::Leave { .. } => {
                app.input.pressed = None;
                app.input.dragging = false;
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for App {
    fn event(
        app: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key {
            key,
            state: WEnum::Value(wl_keyboard::KeyState::Pressed),
            ..
        } = event
        {
            if key == 1 {
                // KEY_ESC (Linux evdev)
                app.running = false;
            } else if app.state.can_move() {
                if let Some(uci) = app.input.choose_promotion(key) {
                    app.pending_moves.push(uci);
                }
            }
        }
    }
}

// Cursor buffer has no game-related release logic.
delegate_noop!(App: ignore wl_buffer::WlBuffer);

fn run_impl() -> Result<(), Box<dyn Error>> {
    let address = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:50555".to_string());

    let mut network = NetworkClient::connect(&address)?;
    let font = renderer::text::load_font().map_err(io::Error::other)?;

    let (_conn, mut queue, qh, mut app) = init_wayland()?;
    let window = create_window(&mut app, &qh);
    create_cursor(&mut app, &qh)?;

    let result = main_loop(&mut queue, &mut app, &window, &qh, &font, &mut network);

    network.close();
    app.surface = None;
    destroy_window(window);
    destroy_framebuffers(&mut app);
    destroy_cursor(&mut app);

    result
}

pub fn run() {
    if let Err(error) = run_impl() {
        eprintln!("Wayland RustChess failed: {error}");
    }
}
