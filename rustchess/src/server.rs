use std::{
    env,
    io::{self, BufRead, BufReader, Write},
    net::{Shutdown, TcpListener, TcpStream},
    sync::{Arc, Mutex, MutexGuard},
    thread::{self, JoinHandle},
};

use std::time::{Duration, Instant};

use rustchess::game::board::{
    state::Game,
    types::{Color, GameStatus},
};

fn color_name(color: Color) -> &'static str {
    match color {
        Color::White => "WHITE",
        Color::Black => "BLACK",
    }
}

// One match. Only the server modifies the Game.
struct MatchServer {
    game: Game,
    white: TcpStream,
    black: TcpStream,
    finished: bool,

    white_remaining: Duration,
    black_remaining: Duration,
    last_clock_update: Instant,
}

impl MatchServer {
    fn stream(&mut self, color: Color) -> &mut TcpStream {
        match color {
            Color::White => &mut self.white,
            Color::Black => &mut self.black,
        }
    }

    fn send_line(&mut self, color: Color, message: &str) -> io::Result<()> {
        writeln!(self.stream(color), "{message}")
    }

    // Flatten the 8x8 board into 64 bytes.
    fn board_bytes(&self) -> [u8; 64] {
        let mut bytes = [0u8; 64];

        for (row_index, row) in self.game.board.iter().enumerate() {
            bytes[row_index * 8..(row_index + 1) * 8].copy_from_slice(row);
        }

        bytes
    }

    // Send the render header followed by 64 raw bytes.
    fn send_render(&mut self, color: Color) -> io::Result<()> {
        let header = format!(
            "RENDER {} {} {} {} {} {} {} {}\n",
            color_name(color),
            color_name(self.game.turn),
            self.white_remaining.as_millis(),
            self.black_remaining.as_millis(),
            self.game.white_kingside_castling,
            self.game.white_queenside_castling,
            self.game.black_kingside_castling,
            self.game.black_queenside_castling,
        );

        let board = self.board_bytes();
        let stream = self.stream(color);

        stream.write_all(header.as_bytes())?;
        stream.write_all(&board)?;

        Ok(())
    }

    // Return the color of the client whose render failed.
    fn render_both(&mut self) -> Result<(), (Color, io::Error)> {
        for color in [Color::White, Color::Black] {
            if let Err(error) = self.send_render(color) {
                return Err((color, error));
            }
        }

        Ok(())
    }

    // Best-effort notification to both clients.
    fn send_both(&mut self, message: &str) {
        for color in [Color::White, Color::Black] {
            if let Err(error) = self.send_line(color, message) {
                eprintln!("Failed to send to {}: {error}", color_name(color));
            }
        }
    }

    // Close both connections, reporting unexpected errors.
    fn stop_connections(&self) {
        for (name, stream) in [("WHITE", &self.white), ("BLACK", &self.black)] {
            match stream.shutdown(Shutdown::Both) {
                Ok(()) => {}

                // The socket may already be disconnected.
                Err(error) if error.kind() == io::ErrorKind::NotConnected => {}

                Err(error) => {
                    eprintln!("Failed to shutdown {name}: {error}");
                }
            }
        }
    }

    // End the match because a client disconnected.
    fn finish_disconnect(&mut self, loser: Color) {
        if self.finished {
            return;
        }

        self.finished = true;

        let winner = loser.opposite();

        if !self.game.resign(loser) {
            eprintln!("Failed to register {} resignation", color_name(loser));
        }

        let result = format!("RESULT {} DISCONNECT", color_name(winner));

        println!("{} disconnected. {result}", color_name(loser));

        if let Err(error) = self.send_line(winner, &result) {
            eprintln!("Failed to notify {}: {error}", color_name(winner));
        }

        self.stop_connections();
    }

    // End the match because of a chess result.
    fn finish_game(&mut self, result: &str) {
        if self.finished {
            return;
        }

        self.finished = true;

        println!("{result}");
        self.send_both(result);
        self.stop_connections();
    }

    fn advance_clock(&mut self) -> Option<Color> {
        if self.finished {
            return None;
        }

        let now = Instant::now();
        let elapsed = now.duration_since(self.last_clock_update);

        self.last_clock_update = now;

        let color = self.game.turn;

        let remaining = match color {
            Color::White => &mut self.white_remaining,
            Color::Black => &mut self.black_remaining,
        };

        *remaining = remaining.saturating_sub(elapsed);

        if remaining.is_zero() {
            Some(color)
        } else {
            None
        }
    }

    fn finish_timeout(&mut self, loser: Color) {
        if self.finished {
            return;
        }

        let winner = loser.opposite();
        let result = format!("RESULT {} TIMEOUT", color_name(winner));

        self.finish_game(&result);
    }
}

// Acquire the mutex without panicking.
// If poisoned, close connections instead of trusting the game state.
fn lock_match(shared: &Arc<Mutex<MatchServer>>) -> io::Result<MutexGuard<'_, MatchServer>> {
    match shared.lock() {
        Ok(guard) => Ok(guard),

        Err(poisoned) => {
            let server = poisoned.into_inner();
            server.stop_connections();

            Err(io::Error::other("Match mutex poisoned"))
        }
    }
}

fn result_for_status(status: GameStatus) -> Option<String> {
    match status {
        GameStatus::Ongoing | GameStatus::Check(_) => None,

        GameStatus::Checkmate { winner } => {
            Some(format!("RESULT {} CHECKMATE", color_name(winner)))
        }

        GameStatus::Stalemate => Some("RESULT DRAW STALEMATE".to_string()),

        GameStatus::DrawDeadPosition => Some("RESULT DRAW DEAD_POSITION".to_string()),

        GameStatus::DrawFivefoldRepetition => Some("RESULT DRAW FIVEFOLD_REPETITION".to_string()),

        GameStatus::DrawSeventyFiveMoves => Some("RESULT DRAW SEVENTY_FIVE_MOVES".to_string()),

        GameStatus::DrawClaimedThreefoldRepetition => {
            Some("RESULT DRAW THREEFOLD_REPETITION".to_string())
        }

        GameStatus::DrawClaimedFiftyMoves => Some("RESULT DRAW FIFTY_MOVES".to_string()),

        GameStatus::DrawByAgreement => Some("RESULT DRAW AGREEMENT".to_string()),

        GameStatus::Resignation { winner } => {
            Some(format!("RESULT {} RESIGNATION", color_name(winner)))
        }
    }
}

fn handle_client(
    stream: TcpStream,
    color: Color,
    shared: Arc<Mutex<MatchServer>>,
) -> io::Result<()> {
    let mut reader = BufReader::new(stream);

    loop {
        let mut message = String::new();

        match reader.read_line(&mut message) {
            Ok(0) => {
                // EOF: the client closed its sending side.
                let mut server = lock_match(&shared)?;
                server.finish_disconnect(color);
                return Ok(());
            }

            Ok(_) => {}

            Err(error) => {
                let mut server = lock_match(&shared)?;

                if !server.finished {
                    eprintln!("{} read error: {error}", color_name(color));

                    server.finish_disconnect(color);
                }

                return Ok(());
            }
        }

        let message = message.trim();

        let mut server = lock_match(&shared)?;

        if server.finished {
            return Ok(());
        }

        // Update the clock before processing the move.
        if let Some(loser) = server.advance_clock() {
            server.finish_timeout(loser);
            return Ok(());
        }

        // Reject moves from the wrong player.
        if color != server.game.turn {
            if let Err(error) = server.send_line(color, "NOT_YOUR_TURN") {
                eprintln!("Failed to notify {}: {error}", color_name(color));

                server.finish_disconnect(color);
                return Ok(());
            }

            continue;
        }

        // Validate and execute the move.
        if !server.game.make_uci_move(message) {
            if let Err(error) = server.send_line(color, "INVALID_MOVE") {
                eprintln!("Failed to notify {}: {error}", color_name(color));

                server.finish_disconnect(color);
                return Ok(());
            }

            continue;
        }

        println!("{} played {message}", color_name(color));

        // Start measuring the opponent's turn.
        server.last_clock_update = Instant::now();

        // Determine the result before attempting network writes.
        let result = result_for_status(server.game.status());

        // Send the updated board to both players.
        if let Err((failed_color, error)) = server.render_both() {
            eprintln!("RENDER to {} failed: {error}", color_name(failed_color));

            if let Some(result) = result {
                // The chess match already has a final result.
                server.finish_game(&result);
            } else {
                // The client whose write failed forfeits.
                server.finish_disconnect(failed_color);
            }

            return Ok(());
        }

        // Notify both clients about the accepted move.
        server.send_both(&format!("MOVE {message}"));

        // Check for checkmate, stalemate, resignation, etc.
        if let Some(result) = result {
            server.finish_game(&result);
            return Ok(());
        }
    }
}

// Join a thread without using expect().
fn join_client(handle: JoinHandle<io::Result<()>>, name: &str) -> io::Result<()> {
    match handle.join() {
        Ok(result) => result.map_err(|error| {
            io::Error::new(error.kind(), format!("{name} thread failed: {error}"))
        }),

        Err(panic) => {
            let detail = if let Some(message) = panic.downcast_ref::<String>() {
                message.as_str()
            } else if let Some(message) = panic.downcast_ref::<&str>() {
                message
            } else {
                "unknown panic"
            };

            Err(io::Error::other(format!(
                "{name} thread panicked: {detail}"
            )))
        }
    }
}

fn run_server() -> io::Result<()> {
    let address = env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:50555".to_string());

    let listener = TcpListener::bind(&address)?;

    println!("Chess server listening on {address}");

    // First connection: WHITE.
    let (mut white, white_address) = listener.accept()?;

    white.set_nodelay(true)?;

    println!("WHITE connected: {white_address}");

    white.write_all(b"ROLE WHITE\nWAITING_FOR_OPPONENT\n")?;

    // Second connection: BLACK.
    let (mut black, black_address) = listener.accept()?;

    black.set_nodelay(true)?;

    println!("BLACK connected: {black_address}");

    black.write_all(b"ROLE BLACK\n")?;

    // Start the match.
    white.write_all(b"START\n")?;
    black.write_all(b"START\n")?;

    // One server process handles only one match.
    drop(listener);

    let shared = Arc::new(Mutex::new(MatchServer {
        game: Game::new(),
        white: white.try_clone()?,
        black: black.try_clone()?,
        finished: false,

        white_remaining: Duration::from_secs(300),
        black_remaining: Duration::from_secs(300),
        last_clock_update: Instant::now(),
    }));

    // Send the initial board.
    {
        let mut server = lock_match(&shared)?;

        if let Err((color, error)) = server.render_both() {
            eprintln!("Initial RENDER to {} failed: {error}", color_name(color));

            server.finish_disconnect(color);
            return Ok(());
        }
    }

    // Each client gets its own reader thread.
    let white_server = Arc::clone(&shared);
    let black_server = Arc::clone(&shared);

    let white_thread = thread::Builder::new()
        .name("white-client".to_string())
        .spawn(move || handle_client(white, Color::White, white_server))?;

    let black_thread = match thread::Builder::new()
        .name("black-client".to_string())
        .spawn(move || handle_client(black, Color::Black, black_server))
    {
        Ok(handle) => handle,

        Err(error) => {
            eprintln!("Failed to spawn BLACK thread: {error}");

            // Wake the already running WHITE reader.
            match lock_match(&shared) {
                Ok(server) => server.stop_connections(),
                Err(lock_error) => {
                    eprintln!("Cleanup lock error: {lock_error}");
                }
            }

            if let Err(join_error) = join_client(white_thread, "WHITE") {
                eprintln!("WHITE thread cleanup error: {join_error}");
            }

            return Err(error);
        }
    };

    // Monitor the clock independently of incoming moves.
    let clock_result: io::Result<()> = loop {
        thread::sleep(Duration::from_millis(100));

        let mut server = match lock_match(&shared) {
            Ok(guard) => guard,
            Err(error) => break Err(error),
        };

        if server.finished {
            break Ok(());
        }

        if let Some(loser) = server.advance_clock() {
            server.finish_timeout(loser);
            break Ok(());
        }
    };

    // Wait for both client threads.
    let white_result = join_client(white_thread, "WHITE");
    let black_result = join_client(black_thread, "BLACK");

    clock_result?;
    white_result?;
    black_result?;

    println!("Match ended. Start another server process for a new match.");

    Ok(())
}

fn main() {
    if let Err(error) = run_server() {
        eprintln!("Server error: {error}");
        std::process::exit(1);
    }
}
