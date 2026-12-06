// Halfmove clock, repetition, draw handling, and resignation.
use super::pieces::*;
use super::state::Game;
use super::types::{Color, GameStatus, MoveInput, Position};

impl Game {
    // Counts half-moves since the last pawn move or capture.
    // 100 half-moves (50 moves per player) trigger an automatic draw.
    pub fn halfmove_clock(&self) -> usize {
        self.history
            .iter()
            .rev()
            .take_while(|m| !Self::is_pawn(m.piece) && m.captured == EMPTY)
            .count()
    }

    // En passant differentiates repeated positions only if it is *legal*.
    pub(super) fn en_passant_for_repetition(&self) -> Option<Position> {
        let last = self.history.last()?;
        if !Self::is_pawn(last.piece)
            || last.from.0.abs_diff(last.to.0) != 2
            || last.from.1 != last.to.1
        {
            return None;
        }
        let pawn = if self.turn == Color::White {
            WHITE_PAWN
        } else {
            BLACK_PAWN
        };
        let dir: isize = if self.turn == Color::White { -1 } else { 1 };
        let target_row = last.to.0 as isize + dir;
        if !(0..8).contains(&target_row) {
            return None;
        }
        let to = (target_row as usize, last.to.1);
        for offset in [-1isize, 1] {
            let col = last.to.1 as isize + offset;
            if (0..8).contains(&col) {
                let from = (last.to.0, col as usize);
                if self.board[from.0][from.1] == pawn
                    && self.is_legal_move(MoveInput {
                        from,
                        to,
                        promotion: None,
                    })
                {
                    return Some(to);
                }
            }
        }
        None
    }

    pub fn repetition_count(&self) -> usize {
        let key = self.position_key();
        self.positions
            .iter()
            .filter(|previous| **previous == key)
            .count()
    }

    // Players may offer a draw once both sides have made at least one move.
    // The server must authenticate which player sent this request.
    pub fn offer_draw(&mut self, by: Color) -> bool {
        if self.status().is_finished() || self.history.len() < 2 || self.draw_offer.is_some() {
            return false;
        }
        self.draw_offer = Some(by);
        true
    }

    pub fn pending_draw_offer(&self) -> Option<Color> {
        self.draw_offer
    }

    pub fn reject_draw(&mut self, by: Color) -> bool {
        if self.draw_offer == Some(by.opposite()) {
            self.draw_offer = None;
            return true;
        }
        false
    }

    pub fn accept_draw(&mut self, by: Color) -> bool {
        if self.status().is_finished() {
            return false;
        }

        if self.draw_offer == Some(by.opposite()) {
            self.draw_offer = None;
            self.conclusion = Some(GameStatus::DrawByAgreement);
            return true;
        }
        false
    }

    pub fn resign(&mut self, by: Color) -> bool {
        if self.status().is_finished() {
            return false;
        }
        self.conclusion = Some(GameStatus::Resignation {
            winner: by.opposite(),
        });
        true
    }
}
