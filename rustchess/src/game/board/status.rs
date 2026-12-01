// Checkmate, stalemate, dead positions, and game status.
use super::pieces::*;
use super::state::Game;
use super::types::GameStatus;

impl Game {
    pub fn is_checkmate(&self) -> bool {
        self.is_in_check(self.turn) && !self.has_legal_move()
    }

    pub fn is_stalemate(&self) -> bool {
        !self.is_in_check(self.turn) && !self.has_legal_move()
    }

    // Detects dead positions based on remaining material.
    pub fn is_dead_position(&self) -> bool {
        let mut minors = 0usize;
        let mut knights = 0usize;
        let mut bishop_square_color = None;
        let mut same_bishop_squares = true;
        for row in 0..8 {
            for col in 0..8 {
                match self.board[row][col] {
                    EMPTY | WHITE_KING | BLACK_KING => {}
                    WHITE_KNIGHT | BLACK_KNIGHT => {
                        minors += 1;
                        knights += 1;
                    }
                    WHITE_BISHOP | BLACK_BISHOP => {
                        minors += 1;
                        let square_color = (row + col) % 2;
                        if let Some(first) = bishop_square_color {
                            if first != square_color {
                                same_bishop_squares = false;
                            }
                        } else {
                            bishop_square_color = Some(square_color);
                        }
                    }
                    // A pawn, rook, or queen may make a legal checkmate possible.
                    _ => return false,
                }
            }
        }
        minors <= 1 || (knights == 0 && same_bishop_squares)
    }

    pub fn status(&self) -> GameStatus {
        if let Some(result) = self.conclusion {
            return result;
        }
        let in_check = self.is_in_check(self.turn);
        if !self.has_legal_move() {
            return if in_check {
                GameStatus::Checkmate {
                    winner: self.turn.opposite(),
                }
            } else {
                GameStatus::Stalemate
            };
        }
        if self.is_dead_position() {
            return GameStatus::DrawDeadPosition;
        }
        if self.halfmove_clock() >= 150 {
            return GameStatus::DrawSeventyFiveMoves;
        }
        if self.repetition_count() >= 5 {
            return GameStatus::DrawFivefoldRepetition;
        }
        if in_check {
            GameStatus::Check(self.turn)
        } else {
            GameStatus::Ongoing
        }
    }
}
