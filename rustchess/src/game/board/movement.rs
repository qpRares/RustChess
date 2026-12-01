// Geometry and special movement rules; does not decide king safety.
use super::pieces::*;
use super::state::Game;
use super::types::Position;

impl Game {
    pub(super) fn valid_position(pos: Position) -> bool {
        pos.0 < 8 && pos.1 < 8
    }

    pub(super) fn path_clear_on(board: &[[u8; 8]; 8], from: Position, to: Position) -> bool {
        if from == to {
            return false;
        }
        let dr = (to.0 as isize - from.0 as isize).signum();
        let dc = (to.1 as isize - from.1 as isize).signum();
        let mut row = from.0 as isize + dr;
        let mut col = from.1 as isize + dc;
        while (row, col) != (to.0 as isize, to.1 as isize) {
            if board[row as usize][col as usize] != EMPTY {
                return false;
            }
            row += dr;
            col += dc;
        }
        true
    }

    pub(super) fn valid_pawn_move(&self, from: Position, to: Position) -> bool {
        let piece = self.board[from.0][from.1];
        let direction: isize = if piece == WHITE_PAWN { -1 } else { 1 };
        let start_row = if piece == WHITE_PAWN { 6 } else { 1 };
        let dr = to.0 as isize - from.0 as isize;
        let dc = to.1 as isize - from.1 as isize;
        let target = self.board[to.0][to.1];

        if dc == 0 && dr == direction && target == EMPTY {
            return true;
        }
        if dc == 0 && dr == 2 * direction && from.0 == start_row && target == EMPTY {
            let middle = (from.0 as isize + direction) as usize;
            return self.board[middle][from.1] == EMPTY;
        }
        if dc.abs() != 1 || dr != direction {
            return false;
        }
        if target != EMPTY {
            return Self::piece_color(target) != Self::piece_color(piece);
        }

        // The last move must be an enemy pawn's two-square advance next to us.
        let Some(last) = self.history.last() else {
            return false;
        };
        let enemy_pawn = if piece == WHITE_PAWN {
            BLACK_PAWN
        } else {
            WHITE_PAWN
        };
        let enemy_start_row = if piece == WHITE_PAWN { 1 } else { 6 };
        last.piece == enemy_pawn
            && last.from.0 == enemy_start_row
            && last.from.0.abs_diff(last.to.0) == 2
            && last.from.1 == last.to.1
            && last.to == (from.0, to.1)
            && self.board[last.to.0][last.to.1] == enemy_pawn
    }

    pub(super) fn valid_knight_move(&self, from: Position, to: Position) -> bool {
        let dr = from.0.abs_diff(to.0);
        let dc = from.1.abs_diff(to.1);
        (dr == 1 && dc == 2) || (dr == 2 && dc == 1)
    }

    pub(super) fn valid_bishop_move(&self, from: Position, to: Position) -> bool {
        from.0.abs_diff(to.0) == from.1.abs_diff(to.1) && Self::path_clear_on(&self.board, from, to)
    }

    pub(super) fn valid_rook_move(&self, from: Position, to: Position) -> bool {
        (from.0 == to.0 || from.1 == to.1) && Self::path_clear_on(&self.board, from, to)
    }

    pub(super) fn valid_queen_move(&self, from: Position, to: Position) -> bool {
        self.valid_rook_move(from, to) || self.valid_bishop_move(from, to)
    }

    pub(super) fn valid_king_move(&self, from: Position, to: Position) -> bool {
        let dr = from.0.abs_diff(to.0);
        let dc = from.1.abs_diff(to.1);
        if dr <= 1 && dc <= 1 {
            return true;
        }

        let piece = self.board[from.0][from.1];
        let home_row = if piece == WHITE_KING { 7 } else { 0 };
        let enemy = Self::piece_color(piece).unwrap().opposite();
        let rook = if piece == WHITE_KING {
            WHITE_ROOK
        } else {
            BLACK_ROOK
        };
        if from != (home_row, 4) || to.0 != home_row {
            return false;
        }

        let (rook_col, transit_col, right) = match (piece, to.1) {
            (WHITE_KING, 6) => (7, 5, self.white_kingside_castling),
            (WHITE_KING, 2) => (0, 3, self.white_queenside_castling),
            (BLACK_KING, 6) => (7, 5, self.black_kingside_castling),
            (BLACK_KING, 2) => (0, 3, self.black_queenside_castling),
            _ => return false,
        };
        if !right || self.board[home_row][rook_col] != rook {
            return false;
        }
        if !Self::path_clear_on(&self.board, from, (home_row, rook_col)) {
            return false;
        }
        // A king cannot castle out of, through, or into check.
        !self.is_square_attacked(from, enemy)
            && !self.is_square_attacked((home_row, transit_col), enemy)
            && !self.is_square_attacked(to, enemy)
    }

    // Checks movement geometry and turn ownership, but not self-check.
    pub fn is_valid_piece_move(&self, from: Position, to: Position) -> bool {
        if !Self::valid_position(from) || !Self::valid_position(to) || from == to {
            return false;
        }
        let piece = self.board[from.0][from.1];
        let target = self.board[to.0][to.1];
        if Self::piece_color(piece) != Some(self.turn) {
            return false;
        }
        if Self::piece_color(target) == Some(self.turn) {
            return false;
        }
        // Capturing a king is never a legal chess move.
        match target {
            WHITE_KING | BLACK_KING => return false,
            _ => {}
        }

        match piece {
            WHITE_PAWN | BLACK_PAWN => self.valid_pawn_move(from, to),
            WHITE_KNIGHT | BLACK_KNIGHT => self.valid_knight_move(from, to),
            WHITE_BISHOP | BLACK_BISHOP => self.valid_bishop_move(from, to),
            WHITE_ROOK | BLACK_ROOK => self.valid_rook_move(from, to),
            WHITE_QUEEN | BLACK_QUEEN => self.valid_queen_move(from, to),
            WHITE_KING | BLACK_KING => self.valid_king_move(from, to),
            _ => false,
        }
    }
}
