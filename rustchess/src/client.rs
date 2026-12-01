use std::{
    env,
    io::{self, BufRead, BufReader, Read, Write},
    net::{Shutdown, TcpStream},
    thread,
};

fn piece_symbol(piece: u8) -> char {
    match piece {
        0 => '.',
        1 => 'P',
        2 => 'p',
        3 => 'N',
        4 => 'n',
        5 => 'B',
        6 => 'b',
        7 => 'R',
        8 => 'r',
        9 => 'Q',
        10 => 'q',
        11 => 'K',
        12 => 'k',
        _ => '?',
    }
}

fn show_board(
    board: &[u8; 64],
    player: &str,
    turn: &str,
    castling: &[bool; 4],
    white_ms: u64,
    black_ms: u64,
) {
    println!("\nYou: {player} | Turn: {turn} | Castling (WK WQ BK BQ): {castling:?}");
    println!(
        "WHITE {:02}:{:02} | BLACK {:02}:{:02}",
        white_ms / 60_000,
        (white_ms / 1_000) % 60,
        black_ms / 60_000,
        (black_ms / 1_000) % 60,
    );

    for display_row in 0..8 {
        let row = if player == "BLACK" {
            7 - display_row
        } else {
            display_row
        };

        let rank = 8 - row;
        print!("{rank}  ");

        for display_col in 0..8 {
            let col = if player == "BLACK" {
                7 - display_col
            } else {
                display_col
            };

            print!("{} ", piece_symbol(board[row * 8 + col]));
        }

        println!();
    }

    println!(
        "   {}",
        if player == "BLACK" {
            "h g f e d c b a"
        } else {
            "a b c d e f g h"
        }
    );

    println!("Enter a UCI move (e2e4, e7e8q), or /quit:");
}

fn parse_castling(token: Option<&str>) -> io::Result<bool> {
    match token {
        Some("true") => Ok(true),
        Some("false") => Ok(false),

        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid castling flag",
        )),
    }
}

// Read messages and board updates from the server.
fn receive_messages(stream: TcpStream) -> io::Result<()> {
    let mut reader = BufReader::new(stream);

    loop {
        let mut line = String::new();

        match reader.read_line(&mut line) {
            Ok(0) => {
                println!("Connection closed.");
                return Ok(());
            }

            Ok(_) => {}

            Err(error) => {
                return Err(error);
            }
        }

        let line = line.trim_end_matches(['\r', '\n']);
        let mut fields = line.split_whitespace();

        if fields.next() != Some("RENDER") {
            println!("SERVER: {line}");

            if line.starts_with("RESULT ") {
                return Ok(());
            }

            continue;
        }

        let player = fields
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Missing player"))?;

        let turn = fields
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Missing turn"))?;

        if !["WHITE", "BLACK"].contains(&player) || !["WHITE", "BLACK"].contains(&turn) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Invalid color"));
        }

        let white_ms = fields
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Missing WHITE time"))?
            .parse::<u64>()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

        let black_ms = fields
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Missing BLACK time"))?
            .parse::<u64>()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

        let castling = [
            parse_castling(fields.next())?,
            parse_castling(fields.next())?,
            parse_castling(fields.next())?,
            parse_castling(fields.next())?,
        ];

        if fields.next().is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Extra header fields",
            ));
        }

        let mut board = [0u8; 64];

        reader.read_exact(&mut board)?;

        show_board(&board, player, turn, &castling, white_ms, black_ms);
    }
}

// Read keyboard input and send moves to the server.
fn send_moves(mut writer: TcpStream) {
    for input in io::stdin().lock().lines() {
        let message = match input {
            Ok(message) => message,

            Err(error) => {
                eprintln!("Keyboard input error: {error}");
                break;
            }
        };

        if message.trim() == "/quit" {
            println!("Disconnecting...");
            break;
        }

        if let Err(error) = writeln!(writer, "{message}") {
            eprintln!("Failed to send move: {error}");
            break;
        }
    }

    // Close the connection when input ends.
    match writer.shutdown(Shutdown::Both) {
        Ok(()) => {}

        Err(error) if error.kind() == io::ErrorKind::NotConnected => {
            // Connection is already closed.
        }

        Err(error) => {
            eprintln!("Failed to shutdown connection: {error}");
        }
    }
}

fn run_client() -> io::Result<()> {
    let address = env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:50555".to_string());

    let stream = TcpStream::connect(&address)?;

    stream.set_nodelay(true)?;

    let writer = stream.try_clone()?;

    println!("Connected to {address}");

    // Keyboard input runs independently of network reads.
    let input_thread = thread::Builder::new()
        .name("keyboard-input".to_string())
        .spawn(move || {
            send_moves(writer);
        })?;

    // Main thread receives server messages.
    let result = receive_messages(stream);

    // stdin may still be blocked waiting for keyboard input.
    // Detach instead of blocking the client with join().
    drop(input_thread);

    result
}

fn main() {
    if let Err(error) = run_client() {
        eprintln!("Client error: {error}");
        std::process::exit(1);
    }
}
