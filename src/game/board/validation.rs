// Attack detection, king safety, and legal-move generation.
use super::pieces::*;
use super::state::Game;
use super::types::{Color, MoveInput, Position};

impl Game {
    // Attack detection deliberately ignores pins and turn ownership.
    // Pawns attack diagonally even when the target square is empty.
    fn square_attacked_on(board: &[[u8; 8]; 8], square: Position, by: Color) -> bool {
        for row in 0..8 {
            for col in 0..8 {
                let piece = board[row][col];
                if Self::piece_color(piece) != Some(by) {
                    continue;
                }
                let from = (row, col);
                let dr = row.abs_diff(square.0);
                let dc = col.abs_diff(square.1);
                let attacks = match piece {
                    WHITE_PAWN => row.checked_sub(1) == Some(square.0) && dc == 1,
                    BLACK_PAWN => row + 1 == square.0 && dc == 1,
                    WHITE_KNIGHT | BLACK_KNIGHT => (dr == 1 && dc == 2) || (dr == 2 && dc == 1),
                    WHITE_BISHOP | BLACK_BISHOP => {
                        dr == dc && Self::path_clear_on(board, from, square)
                    }
                    WHITE_ROOK | BLACK_ROOK => {
                        (dr == 0 || dc == 0) && Self::path_clear_on(board, from, square)
                    }
                    WHITE_QUEEN | BLACK_QUEEN => {
                        (dr == dc || dr == 0 || dc == 0) && Self::path_clear_on(board, from, square)
                    }
                    WHITE_KING | BLACK_KING => dr <= 1 && dc <= 1 && from != square,
                    _ => false,
                };
                if attacks {
                    return true;
                }
            }
        }
        false
    }

    pub fn is_square_attacked(&self, square: Position, by: Color) -> bool {
        Self::valid_position(square) && Self::square_attacked_on(&self.board, square, by)
    }

    pub(super) fn check_on(board: &[[u8; 8]; 8], color: Color) -> bool {
        let king = if color == Color::White {
            WHITE_KING
        } else {
            BLACK_KING
        };
        for row in 0..8 {
            for col in 0..8 {
                if board[row][col] == king {
                    return Self::square_attacked_on(board, (row, col), color.opposite());
                }
            }
        }
        true // An invalid test position with no king is never considered safe.
    }

    pub fn is_in_check(&self, color: Color) -> bool {
        Self::check_on(&self.board, color)
    }

    pub(super) fn valid_promotion(
        &self,
        from: Position,
        to: Position,
        promotion: Option<u8>,
    ) -> bool {
        if !Self::valid_position(from) || !Self::valid_position(to) {
            return false;
        }
        let piece = self.board[from.0][from.1];
        let promotes = (piece == WHITE_PAWN && to.0 == 0) || (piece == BLACK_PAWN && to.0 == 7);
        match (promotes, promotion) {
            (false, None) | (true, None) => true,

            (true, Some(p)) if piece == WHITE_PAWN => {
                matches!(p, WHITE_QUEEN | WHITE_ROOK | WHITE_BISHOP | WHITE_KNIGHT)
            }

            (true, Some(p)) if piece == BLACK_PAWN => {
                matches!(p, BLACK_QUEEN | BLACK_ROOK | BLACK_BISHOP | BLACK_KNIGHT)
            }

            _ => false,
        }
    }

    // Validates a move request without changing the board.
    pub fn is_legal_move(&self, request: MoveInput) -> bool {
        let MoveInput {
            from,
            to,
            promotion,
        } = request;
        if !self.valid_promotion(from, to, promotion) || !self.is_valid_piece_move(from, to) {
            return false;
        }
        let board = self.board_after_move(from, to, promotion);
        !Self::check_on(&board, self.turn)
    }

    // Returns every legal destination, including all four promotion choices.
    pub fn legal_moves_from(&self, from: Position) -> Vec<MoveInput> {
        let mut result = Vec::new();
        if !Self::valid_position(from)
            || Self::piece_color(self.board[from.0][from.1]) != Some(self.turn)
        {
            return result;
        }
        let piece = self.board[from.0][from.1];
        for row in 0..8 {
            for col in 0..8 {
                let to = (row, col);
                let promotes =
                    (piece == WHITE_PAWN && row == 0) || (piece == BLACK_PAWN && row == 7);
                if promotes {
                    let options = if piece == WHITE_PAWN {
                        [WHITE_QUEEN, WHITE_ROOK, WHITE_BISHOP, WHITE_KNIGHT]
                    } else {
                        [BLACK_QUEEN, BLACK_ROOK, BLACK_BISHOP, BLACK_KNIGHT]
                    };
                    for p in options {
                        if self.is_legal_move(MoveInput {
                            from,
                            to,
                            promotion: Some(p),
                        }) {
                            result.push(MoveInput {
                                from,
                                to,
                                promotion: Some(p),
                            });
                        }
                    }
                } else if self.is_legal_move(MoveInput {
                    from,
                    to,
                    promotion: None,
                }) {
                    result.push(MoveInput {
                        from,
                        to,
                        promotion: None,
                    });
                }
            }
        }
        result
    }

    pub fn legal_moves(&self) -> Vec<MoveInput> {
        let mut result = Vec::new();
        for row in 0..8 {
            for col in 0..8 {
                if Self::piece_color(self.board[row][col]) == Some(self.turn) {
                    result.extend(self.legal_moves_from((row, col)));
                }
            }
        }
        result
    }

    pub fn has_legal_move(&self) -> bool {
        for row in 0..8 {
            for col in 0..8 {
                if Self::piece_color(self.board[row][col]) != Some(self.turn) {
                    continue;
                }
                for r in 0..8 {
                    for c in 0..8 {
                        // The default queen promotion suffices for testing king safety.
                        if self.is_legal_move(MoveInput {
                            from: (row, col),
                            to: (r, c),
                            promotion: None,
                        }) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}
