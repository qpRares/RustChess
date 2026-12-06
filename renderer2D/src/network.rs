use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Shutdown, TcpStream},
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
};

use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    White,
    Black,
}

impl Side {
    fn parse(value: &str) -> Result<Self, io::Error> {
        match value {
            "WHITE" => Ok(Self::White),
            "BLACK" => Ok(Self::Black),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Invalid player color: {value}"),
            )),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::White => "WHITE",
            Self::Black => "BLACK",
        }
    }

    pub fn owns(self, piece: u8) -> bool {
        if piece == 0 {
            return false;
        }

        match self {
            Self::White => piece % 2 == 1,
            Self::Black => piece.is_multiple_of(2),
        }
    }
}

pub enum ServerEvent {
    Role(Side),
    Waiting,
    Start,
    Render {
        player: Side,
        turn: Side,
        white_ms: u64,
        black_ms: u64,
        board: [[u8; 8]; 8],
        castling: [bool; 4],
    },
    Notice(String),
    Result(String),
    Closed,
    Error(String),
    Move(String),
}

pub struct ClientState {
    pub board: [[u8; 8]; 8],
    pub player: Option<Side>,
    pub turn: Option<Side>,
    pub castling: [bool; 4],
    pub started: bool,
    pub finished: bool,
    pub awaiting_move: bool,
    pub message: String,
    pub white_ms: u64,
    pub black_ms: u64,
    pub clock_sync: Option<Instant>,
    pub history: Vec<String>,
}

impl Default for ClientState {
    fn default() -> Self {
        Self {
            board: [[0; 8]; 8],
            player: None,
            turn: None,
            castling: [false; 4],
            started: false,
            finished: false,
            awaiting_move: false,
            message: "Connecting...".to_string(),
            white_ms: 300_000,
            black_ms: 300_000,
            clock_sync: None,
            history: Vec::new(),
        }
    }
}

impl ClientState {
    pub fn can_move(&self) -> bool {
        self.started
            && !self.finished
            && !self.awaiting_move
            && self.player.is_some()
            && self.player == self.turn
    }

    pub fn black_view(&self) -> bool {
        self.player == Some(Side::Black)
    }

    pub fn handle_event(&mut self, event: ServerEvent) {
        match event {
            ServerEvent::Role(player) => {
                self.player = Some(player);
                self.message = format!("Playing as {}", player.name());
            }

            ServerEvent::Waiting => {
                self.message = "Waiting for opponent".to_string();
            }

            ServerEvent::Start => {
                self.started = true;
                self.message = "Match started".to_string();
            }

            ServerEvent::Move(uci) => {
                self.history.push(uci);
            }

            ServerEvent::Render {
                player,
                turn,
                white_ms,
                black_ms,
                board,
                castling,
            } => {
                self.player = Some(player);
                self.turn = Some(turn);
                self.board = board;
                self.castling = castling;

                self.white_ms = white_ms;
                self.black_ms = black_ms;
                self.clock_sync = Some(Instant::now());

                self.awaiting_move = false;
                self.message = format!("{} to move", turn.name());
            }

            ServerEvent::Notice(message) => {
                if message == "INVALID_MOVE" || message == "NOT_YOUR_TURN" {
                    self.awaiting_move = false;
                }

                self.message = message;
            }

            ServerEvent::Result(result) => {
                self.freeze_clock();

                if result.ends_with(" TIMEOUT") {
                    match result.split_whitespace().nth(1) {
                        Some("WHITE") => self.black_ms = 0,
                        Some("BLACK") => self.white_ms = 0,
                        _ => {}
                    }
                }

                self.finished = true;
                self.awaiting_move = false;
                self.message = result;
            }

            ServerEvent::Closed => {
                if !self.finished {
                    self.finished = true;
                    self.message = "Server disconnected".to_string();
                }
            }

            ServerEvent::Error(error) => {
                self.finished = true;
                self.message = format!("Network error: {error}");
            }
        }

        println!("{}", self.message);
    }
    pub fn displayed_times(&self) -> (u64, u64) {
        let elapsed = if self.started && !self.finished {
            self.clock_sync
                .map(|sync| sync.elapsed().as_millis().min(u64::MAX as u128) as u64)
                .unwrap_or(0)
        } else {
            0
        };

        match self.turn {
            Some(Side::White) => (self.white_ms.saturating_sub(elapsed), self.black_ms),

            Some(Side::Black) => (self.white_ms, self.black_ms.saturating_sub(elapsed)),

            None => (self.white_ms, self.black_ms),
        }
    }

    fn freeze_clock(&mut self) {
        let (white_ms, black_ms) = self.displayed_times();

        self.white_ms = white_ms;
        self.black_ms = black_ms;
        self.clock_sync = None;
    }
}

fn parse_bool(value: &str) -> Result<bool, io::Error> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid castling flag",
        )),
    }
}

fn receive_messages(stream: TcpStream, sender: Sender<ServerEvent>) -> Result<(), io::Error> {
    let mut reader = BufReader::new(stream);

    loop {
        let mut line = String::new();

        if reader.read_line(&mut line)? == 0 {
            sender
                .send(ServerEvent::Closed)
                .map_err(|_| io::Error::other("UI event receiver disconnected"))?;

            return Ok(());
        }

        let line = line.trim_end_matches(['\r', '\n']);
        let fields: Vec<&str> = line.split_whitespace().collect();

        let event = match fields.as_slice() {
            ["ROLE", color] => ServerEvent::Role(Side::parse(color)?),

            ["WAITING_FOR_OPPONENT"] => ServerEvent::Waiting,

            ["START"] => ServerEvent::Start,

            ["RENDER", player, turn, white_ms, black_ms, wk, wq, bk, bq] => {
                let player = Side::parse(player)?;
                let turn = Side::parse(turn)?;

                let white_ms = white_ms.parse::<u64>().map_err(|error| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("Invalid WHITE clock: {error}"),
                    )
                })?;

                let black_ms = black_ms.parse::<u64>().map_err(|error| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("Invalid BLACK clock: {error}"),
                    )
                })?;

                let castling = [
                    parse_bool(wk)?,
                    parse_bool(wq)?,
                    parse_bool(bk)?,
                    parse_bool(bq)?,
                ];

                let mut bytes = [0u8; 64];
                reader.read_exact(&mut bytes)?;

                let mut board = [[0u8; 8]; 8];

                for row in 0..8 {
                    board[row].copy_from_slice(&bytes[row * 8..(row + 1) * 8]);
                }

                if bytes.iter().any(|&piece| piece > 12) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Invalid piece ID in board",
                    ));
                }

                ServerEvent::Render {
                    player,
                    turn,
                    white_ms,
                    black_ms,
                    board,
                    castling,
                }
            }

            ["RESULT", ..] => ServerEvent::Result(line.to_string()),

            ["MOVE", uci] => ServerEvent::Move(uci.to_string()),

            _ => ServerEvent::Notice(line.to_string()),
        };

        let finished = matches!(&event, ServerEvent::Result(_));

        sender
            .send(event)
            .map_err(|_| io::Error::other("UI event receiver disconnected"))?;

        if finished {
            return Ok(());
        }
    }
}

pub struct NetworkClient {
    writer: TcpStream,
    receiver: Receiver<ServerEvent>,
    reader_thread: Option<JoinHandle<()>>,
}

impl NetworkClient {
    pub fn connect(address: &str) -> Result<Self, io::Error> {
        let stream = TcpStream::connect(address)?;
        stream.set_nodelay(true)?;

        let reader_stream = stream.try_clone()?;
        let (sender, receiver) = mpsc::channel();

        let reader_thread = thread::Builder::new()
            .name("tcp-reader".to_string())
            .spawn(move || {
                if let Err(error) = receive_messages(reader_stream, sender.clone()) {
                    eprintln!("TCP reader error: {error}");

                    if sender.send(ServerEvent::Error(error.to_string())).is_err() {
                        eprintln!("UI event receiver disconnected");
                    }
                }
            })?;

        Ok(Self {
            writer: stream,
            receiver,
            reader_thread: Some(reader_thread),
        })
    }

    pub fn drain_events(&mut self) -> Vec<ServerEvent> {
        self.receiver.try_iter().collect()
    }

    pub fn send_move(&mut self, uci: &str) -> Result<(), io::Error> {
        self.writer.write_all(uci.as_bytes())?;
        self.writer.write_all(b"\n")?;

        Ok(())
    }

    pub fn close(&mut self) {
        match self.writer.shutdown(Shutdown::Both) {
            Ok(()) => {}

            Err(error) if error.kind() == io::ErrorKind::NotConnected => {}

            Err(error) => {
                eprintln!("Failed to shutdown TCP: {error}");
            }
        }

        if let Some(handle) = self.reader_thread.take()
            && handle.join().is_err()
        {
            eprintln!("TCP reader thread panicked");
        }
    }
}
