// Halfmove clock, repetition, draw handling, and resignation.
use super::pieces::*;
use super::state::Game;
use super::types::{Color, GameStatus, MoveInput, Position};

impl Game {
    // Half-moves since the last pawn move or capture. 100 = 50 moves by each
    // side, 150 = 75 moves by each side.
    pub fn halfmove_clock(&self) -> usize {
        self.history
            .iter()
            .rev()
            .take_while(|m| !Self::is_pawn(m.piece) && m.captured == EMPTY)
            .count()
    }

    pub fn can_claim_fifty_move_draw(&self) -> bool {
        self.halfmove_clock() >= 100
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

    pub fn can_claim_threefold_draw(&self) -> bool {
        self.repetition_count() >= 3
    }

    pub fn claim_fifty_move_draw(&mut self) -> bool {
        if self.status().is_finished() || !self.can_claim_fifty_move_draw() {
            return false;
        }
        self.conclusion = Some(GameStatus::DrawClaimedFiftyMoves);
        true
    }

    pub fn claim_threefold_draw(&mut self) -> bool {
        if self.status().is_finished() || !self.can_claim_threefold_draw() {
            return false;
        }
        self.conclusion = Some(GameStatus::DrawClaimedThreefoldRepetition);
        true
    }

    // FIDE also permits a claim based on a declared, not-yet-played move.
    // A successful claim ends the game without making that move on the board.
    pub fn claim_fifty_with_move(&mut self, request: MoveInput) -> bool {
        if self.status().is_finished() || !self.is_legal_move(request) {
            return false;
        }
        let mut hypothetical = self.clone();
        hypothetical.apply_legal_unchecked(request.from, request.to, request.promotion);
        if hypothetical.halfmove_clock() < 100 || hypothetical.is_checkmate() {
            return false;
        }
        self.conclusion = Some(GameStatus::DrawClaimedFiftyMoves);
        true
    }

    // Claim threefold repetition from an intended move, including a legal
    // en passant right or castling-right changes in the position identity.
    pub fn claim_threefold_with_move(&mut self, request: MoveInput) -> bool {
        if self.status().is_finished() || !self.is_legal_move(request) {
            return false;
        }
        let mut hypothetical = self.clone();
        hypothetical.apply_legal_unchecked(request.from, request.to, request.promotion);
        if hypothetical.repetition_count() < 3 || hypothetical.is_checkmate() {
            return false;
        }
        self.conclusion = Some(GameStatus::DrawClaimedThreefoldRepetition);
        true
    }

    // Players may offer a draw once both sides have made at least one move.
    // The server must authenticate which player sent this request.
    pub fn offer_draw(&mut self, by: Color) -> bool {
        if self.status().is_finished() || self.history.len() < 2 || self.draw_offer == Some(by) {
            return false;
        }
        self.draw_offer = Some(by);
        true
    }

    pub fn pending_draw_offer(&self) -> Option<Color> {
        self.draw_offer
    }

    pub fn reject_draw(&mut self, by: Color) -> bool {
        if self.draw_offer != Some(by.opposite()) {
            return false;
        }
        self.draw_offer = None;
        true
    }

    pub fn accept_draw(&mut self, by: Color) -> bool {
        if self.status().is_finished() || self.draw_offer != Some(by.opposite()) {
            return false;
        }
        self.draw_offer = None;
        self.conclusion = Some(GameStatus::DrawByAgreement);
        true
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
