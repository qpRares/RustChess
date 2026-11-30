// Piece IDs: odd = White, even = Black.
use super::state::Game;
use super::types::Color;

pub const EMPTY: u8 = 0;
pub const WHITE_PAWN: u8 = 1;
pub const BLACK_PAWN: u8 = 2;
pub const WHITE_KNIGHT: u8 = 3;
pub const BLACK_KNIGHT: u8 = 4;
pub const WHITE_BISHOP: u8 = 5;
pub const BLACK_BISHOP: u8 = 6;
pub const WHITE_ROOK: u8 = 7;
pub const BLACK_ROOK: u8 = 8;
pub const WHITE_QUEEN: u8 = 9;
pub const BLACK_QUEEN: u8 = 10;
pub const WHITE_KING: u8 = 11;
pub const BLACK_KING: u8 = 12;

impl Game {
    pub fn piece_color(piece: u8) -> Option<Color> {
        match piece {
            1..=12 if piece % 2 == 1 => Some(Color::White),
            1..=12 => Some(Color::Black),
            _ => None,
        }
    }

    pub(super) fn is_pawn(piece: u8) -> bool {
        matches!(piece, WHITE_PAWN | BLACK_PAWN)
    }
}
