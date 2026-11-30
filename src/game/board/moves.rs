// Simulate / apply a move and update castling rights, history, and turn.
use super::pieces::*;
use super::state::Game;
use super::types::{ChessMove, MoveInput, Position};

impl Game {
    // Simulates only the 64 squares; no history allocation or mutation.
    pub(super) fn board_after_move(
        &self,
        from: Position,
        to: Position,
        promotion: Option<u8>,
    ) -> [[u8; 8]; 8] {
        let mut board = self.board;
        let piece = board[from.0][from.1];
        let target = board[to.0][to.1];

        // En passant removes the pawn beside the moving pawn, not on 'to'.
        if Self::is_pawn(piece) && from.1 != to.1 && target == EMPTY {
            board[from.0][to.1] = EMPTY;
        }

        match piece {
            WHITE_KING | BLACK_KING if from.1.abs_diff(to.1) == 2 => {
                let (rook_from, rook_to) = if to.1 == 6 { (7, 5) } else { (0, 3) };
                board[from.0][rook_to] = board[from.0][rook_from];
                board[from.0][rook_from] = EMPTY;
            }
            _ => {}
        }

        board[from.0][from.1] = EMPTY;
        let promoted = if piece == WHITE_PAWN && to.0 == 0 {
            Some(promotion.unwrap_or(WHITE_QUEEN))
        } else if piece == BLACK_PAWN && to.0 == 7 {
            Some(promotion.unwrap_or(BLACK_QUEEN))
        } else {
            None
        };
        board[to.0][to.1] = promoted.unwrap_or(piece);
        board
    }

    pub(super) fn revoke_rook_right_at(&mut self, square: Position) {
        match square {
            (7, 0) => self.white_queenside_castling = false,
            (7, 7) => self.white_kingside_castling = false,
            (0, 0) => self.black_queenside_castling = false,
            (0, 7) => self.black_kingside_castling = false,
            _ => {}
        }
    }

    // Applies a move already known to be legal; do not call from untrusted input.
    pub(super) fn apply_legal_unchecked(
        &mut self,
        from: Position,
        to: Position,
        promotion: Option<u8>,
    ) {
        let piece = self.board[from.0][from.1];
        let target = self.board[to.0][to.1];
        let is_ep = Self::is_pawn(piece) && from.1 != to.1 && target == EMPTY;
        let captured = if is_ep {
            self.board[from.0][to.1]
        } else {
            target
        };
        let actual_promotion = if piece == WHITE_PAWN && to.0 == 0 {
            Some(promotion.unwrap_or(WHITE_QUEEN))
        } else if piece == BLACK_PAWN && to.0 == 7 {
            Some(promotion.unwrap_or(BLACK_QUEEN))
        } else {
            None
        };

        // A captured rook on its original square loses its castling right.
        match target {
            WHITE_ROOK | BLACK_ROOK => self.revoke_rook_right_at(to),
            _ => {}
        }
        match piece {
            WHITE_KING => {
                self.white_kingside_castling = false;
                self.white_queenside_castling = false;
            }
            BLACK_KING => {
                self.black_kingside_castling = false;
                self.black_queenside_castling = false;
            }
            WHITE_ROOK | BLACK_ROOK => self.revoke_rook_right_at(from),
            _ => {}
        }

        self.board = self.board_after_move(from, to, actual_promotion);
        self.history.push(ChessMove {
            from,
            to,
            piece,
            captured,
            promotion: actual_promotion,
        });
        self.turn = self.turn.opposite();
        self.draw_offer = None;
        let key = self.position_key();
        self.positions.push(key);
    }

    // Server-facing entry point. Validate the move, then update game state.
    pub fn make_move_request(&mut self, request: MoveInput) -> bool {
        if self.status().is_finished() || !self.is_legal_move(request) {
            return false;
        }
        self.apply_legal_unchecked(request.from, request.to, request.promotion);
        true
    }
}
