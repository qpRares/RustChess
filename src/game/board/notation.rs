// Translate UCI strings (e2e4, e7e8q) into move requests.
use super::pieces::*;
use super::state::Game;
use super::types::{Color, MoveInput, Position};

impl Game {
    // Parses e2e4, e7e8q, e7e8n, etc. Case-insensitive promotion suffix.
    pub fn parse_uci_move(&self, input: &str) -> Option<MoveInput> {
        let bytes = input.trim().as_bytes();
        if bytes.len() != 4 && bytes.len() != 5 {
            return None;
        }
        let from = Self::parse_square(&bytes[0..2])?;
        let to = Self::parse_square(&bytes[2..4])?;
        let promotion = if bytes.len() == 5 {
            let white = self.turn == Color::White;
            match bytes[4].to_ascii_lowercase() {
                b'q' => Some(if white { WHITE_QUEEN } else { BLACK_QUEEN }),
                b'r' => Some(if white { WHITE_ROOK } else { BLACK_ROOK }),
                b'b' => Some(if white { WHITE_BISHOP } else { BLACK_BISHOP }),
                b'n' => Some(if white { WHITE_KNIGHT } else { BLACK_KNIGHT }),
                _ => return None,
            }
        } else {
            None
        };
        Some(MoveInput {
            from,
            to,
            promotion,
        })
    }

    pub(super) fn parse_square(bytes: &[u8]) -> Option<Position> {
        if bytes.len() != 2
            || !(b'a'..=b'h').contains(&bytes[0])
            || !(b'1'..=b'8').contains(&bytes[1])
        {
            return None;
        }
        Some((7 - (bytes[1] - b'1') as usize, (bytes[0] - b'a') as usize))
    }

    pub fn make_uci_move(&mut self, input: &str) -> bool {
        match self.parse_uci_move(input) {
            Some(request) => self.make_move_request(request),
            None => false,
        }
    }
}
