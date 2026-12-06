# RustChess

A multiplayer chess game written in Rust. It consists of a chess rules engine, a TCP server, and a graphical client built on top of a custom 2D software renderer.

The graphical client works on Windows (Win32/GDI) and Linux (Wayland). Rendering is done on the CPU, without a game engine.

## Screenshots

### Cross-Platform Multiplayer

![RustChess running on Windows and Ubuntu (Wayland)](screenshots/cross-platform.png)

Windows and Ubuntu (Wayland) clients connected to the same TCP server.

### Game Results

**Checkmate**

![RustChess checkmate result](screenshots/game_result_checkmate.png)

**Opponent Disconnect**

![RustChess disconnect result](screenshots/game_result_disconnect.png)


## Features

- Two-player chess over TCP, with the server validating every move.
- Standard chess rules: check, checkmate, stalemate, castling, en passant, and promotion.
- Automatic draw detection for threefold repetition, 50 moves without a pawn move or capture, stalemate, and dead positions.
- Game result overlay displaying the winner and reason for match termination.
- Five-minute chess clocks and a move-history panel.
- Click-to-move and drag-and-drop controls.
- Board orientation based on the player's color.
- SVG chess pieces rendered into a software framebuffer.
- Console client for testing the server without a graphical interface.

## Architecture

**Chess engine (`rustchess`)**

The engine is separate from the networking and renderer code. It stores the board as `[[u8; 8]; 8]`, together with the current turn, castling rights, move history, and other information needed to validate moves.

`Game::make_uci_move()` checks and applies a move. `Game::status()` checks whether the game is still running or has reached a final position. The engine handles the chess rules; the client does not decide which moves are legal.

**TCP server**

The server owns a `Game` instance and accepts two TCP connections. The first client plays White and the second plays Black. It handles one match per process.

There is one reader thread for each player. Both threads share `MatchServer` through `Arc<Mutex<MatchServer>>`, so only one thread can modify the game state at a time.

The server receives UCI moves, validates them using the engine, and sends the updated board to both clients. It also stores the players' clock values and handles match results and disconnections. A disconnected player forfeits the match.

**Graphical client (`renderer2D`)**

The GUI has its own main thread for window events and rendering, plus a separate thread for reading TCP messages.

The TCP reader uses blocking reads and forwards parsed `ServerEvent` values through an `mpsc` channel. The main thread reads these events using `try_iter()`, updates `ClientState`, and renders the new state without blocking on the socket.

Sending moves is simpler: the GUI writes the UCI string directly to its TCP stream.

The Win32 and Wayland implementations handle window creation, input, and framebuffer presentation. The board, pieces, text, and HUD code are shared.

## Running

You need Rust/Cargo and either Windows or a Linux Wayland session for the graphical client.

The engine/server and the graphical renderer are separate Cargo projects.

Start the server from the `rustchess` directory:

```bash
cargo run --bin server
```

The default address is `127.0.0.1:50555`. To allow connections from another device or VM:

```bash
cargo run --bin server -- 0.0.0.0:50555
```

Then, from the `renderer2D` directory, start two instances of the graphical client:

```bash
cargo run -- 127.0.0.1:50555
```

Replace the address with the server's IP when connecting from another machine.

You can also use the console client from `rustchess`:

```bash
cargo run --bin client -- 127.0.0.1:50555
```

The first connected client is White. The game starts after Black connects.

## Controls

| Action | Control |
| --- | --- |
| Select a piece | Left-click |
| Move a piece | Select it and click a destination, or drag and drop |
| Choose promotion | Q, R, B, or N |
| Close the window | Escape |

The server rejects invalid moves and moves made out of turn.

## TCP protocol

The protocol uses a persistent TCP connection. Most messages are text lines ending with `\n`. The board state is sent as binary data after a `RENDER` header.

### Client to server

The client sends a UCI move followed by a newline:

```text
e2e4
g8f6
e7e8q
```

Moves contain the starting square and destination square. Promotions add a fifth character (`q`, `r`, `b`, or `n`).

There is no `MOVE` prefix on requests from the client.

### Server to client

| Message | Description |
| --- | --- |
| `ROLE WHITE` / `ROLE BLACK` | Assigns the player's color |
| `WAITING_FOR_OPPONENT` | White is waiting for the second connection |
| `START` | Both players have connected |
| `RENDER ...` | Sends the current position and clocks |
| `MOVE e2e4` | Announces an accepted move for move history |
| `INVALID_MOVE` | The move is not legal |
| `NOT_YOUR_TURN` | The other player must move first |
| `RESULT ...` | Ends the match |

A render message has this format:

```text
RENDER <PLAYER> <TURN> <WHITE_MS> <BLACK_MS> <WK> <WQ> <BK> <BQ>\n
```

The header is followed **immediately by 64 raw bytes** containing the board. The client reads the header with `read_line()` and then reads the 64 bytes with `read_exact()`.

`PLAYER` is the recipient's color, `TURN` is the player to move, and the two clock fields contain the remaining time in milliseconds. `WK`, `WQ`, `BK`, and `BQ` are the castling rights, sent as `true` or `false`.

The board is sent row by row, from `a8` to `h1`. Each square is one `u8`:

| ID | Piece | ID | Piece |
| --- | --- | --- | --- |
| `0` | Empty | | |
| `1` | White pawn | `2` | Black pawn |
| `3` | White knight | `4` | Black knight |
| `5` | White bishop | `6` | Black bishop |
| `7` | White rook | `8` | Black rook |
| `9` | White queen | `10` | Black queen |
| `11` | White king | `12` | Black king |

White pieces have odd IDs, and Black pieces have even IDs.

Results use `RESULT <WINNER> <REASON>`, for example:

```text
RESULT WHITE CHECKMATE
RESULT BLACK TIMEOUT
RESULT WHITE DISCONNECT
RESULT DRAW STALEMATE
```

TCP is a byte stream, so the 64 board bytes must be read by length, not as another text line.

## Rendering

On Windows, the framebuffer is created with `CreateDIBSection` and displayed using `BitBlt`.

On Linux, the client uses Wayland and `wl_shm`. Buffers are backed by shared memory created with `memfd_create` and mapped with `mmap`. Two buffers are used to avoid drawing into a buffer still being displayed by the compositor.

Both versions call the same Rust rendering functions. SVG piece images are rasterized when the board's square size changes rather than every frame.

## Testing

Run these commands in the relevant Cargo directories:

```bash
cargo fmt --check
cargo clippy
cargo test
```

The graphical client has been tested with Windows and Ubuntu (Wayland) clients connected to the same TCP server.

## Limitations

- The Linux Wayland window currently has no title-bar decorations.
- Draw offers, acceptance, and rejection are implemented in the chess engine but are not yet exposed through the TCP protocol or graphical interface. GUI support is planned for a future update.
- Resignation is not exposed as a GUI action; disconnecting forfeits the match.
- One server process supports one match and exactly two players.
- There is no matchmaking, reconnection, or spectator mode.
- The project has no computer opponent.
- The TCP protocol is intended for testing and local-network play; it does not implement authentication or encryption.
