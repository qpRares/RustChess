// Game state and setup.

use super::pieces::*;
use super::types::{ChessMove, Color, GameStatus, Position};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PositionKey {
    board: [[u8; 8]; 8],
    turn: Color,
    // Order: white king-side, white queen-side, black king-side, black queen-side.
    castling: [bool; 4],
    // Include en passant only when an actual legal en passant capture exists.
    en_passant: Option<Position>,
}

#[derive(Clone, Debug)]
pub struct Game {
    pub board: [[u8; 8]; 8],
    pub turn: Color,

    pub white_kingside_castling: bool,
    pub white_queenside_castling: bool,
    pub black_kingside_castling: bool,
    pub black_queenside_castling: bool,

    // Full move history. history.last() is used for en passant.
    pub history: Vec<ChessMove>,

    // Private bookkeeping: users should change state via make_move_request(), not by editing public fields.
    pub(super) positions: Vec<PositionKey>,
    pub(super) conclusion: Option<GameStatus>,
    pub(super) draw_offer: Option<Color>,
}

impl Game {
    pub(super) fn position_key(&self) -> PositionKey {
        PositionKey {
            board: self.board,
            turn: self.turn,
            castling: [
                self.white_kingside_castling,
                self.white_queenside_castling,
                self.black_kingside_castling,
                self.black_queenside_castling,
            ],
            en_passant: self.en_passant_for_repetition(),
        }
    }

    pub fn new() -> Self {
        let mut game = Self {
            board: [
                [
                    BLACK_ROOK,
                    BLACK_KNIGHT,
                    BLACK_BISHOP,
                    BLACK_QUEEN,
                    BLACK_KING,
                    BLACK_BISHOP,
                    BLACK_KNIGHT,
                    BLACK_ROOK,
                ],
                [BLACK_PAWN; 8],
                [EMPTY; 8],
                [EMPTY; 8],
                [EMPTY; 8],
                [EMPTY; 8],
                [WHITE_PAWN; 8],
                [
                    WHITE_ROOK,
                    WHITE_KNIGHT,
                    WHITE_BISHOP,
                    WHITE_QUEEN,
                    WHITE_KING,
                    WHITE_BISHOP,
                    WHITE_KNIGHT,
                    WHITE_ROOK,
                ],
            ],
            turn: Color::White,
            white_kingside_castling: true,
            white_queenside_castling: true,
            black_kingside_castling: true,
            black_queenside_castling: true,
            history: Vec::new(),
            positions: Vec::new(),
            conclusion: None,
            draw_offer: None,
        };
        let key = game.position_key();
        game.positions.push(key);
        game
    }

    pub fn last_move(&self) -> Option<ChessMove> {
        self.history.last().copied()
    }

    pub fn fullmove_number(&self) -> usize {
        1 + self.history.len() / 2
    }
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}
