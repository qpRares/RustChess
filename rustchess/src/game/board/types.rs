pub type Position = (usize, usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    White,
    Black,
}

impl Color {
    pub fn opposite(self) -> Self {
        match self {
            Self::White => Self::Black,
            Self::Black => Self::White,
        }
    }
}

// A move request, before the server has validated or applied it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveInput {
    pub from: Position,
    pub to: Position,
    // None means automatic promotion to a queen when promotion is required.
    pub promotion: Option<u8>,
}

// A move recorded after the server has applied it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChessMove {
    pub from: Position,
    pub to: Position,
    // The original piece (a pawn even if the move promoted it).
    pub piece: u8,
    // Captured piece, including captures made en passant.
    pub captured: u8,
    pub promotion: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameStatus {
    Ongoing,
    Check(Color),
    Checkmate { winner: Color },
    Stalemate,
    DrawDeadPosition,
    DrawFivefoldRepetition,
    DrawSeventyFiveMoves,
    DrawClaimedThreefoldRepetition,
    DrawClaimedFiftyMoves,
    DrawByAgreement,
    Resignation { winner: Color },
}

impl GameStatus {
    pub fn is_finished(self) -> bool {
        !matches!(self, GameStatus::Ongoing | GameStatus::Check(_))
    }
}
