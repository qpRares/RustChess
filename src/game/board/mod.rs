//! Standard chess rules (non-Chess960).
//! Coordinates: a8 = (0, 0), h1 = (7, 7).
//! White pieces have odd IDs, black pieces have even IDs.

pub mod draw;
pub mod movement;
pub mod moves;
pub mod notation;
pub mod pieces;
pub mod state;
pub mod status;
pub mod types;
pub mod validation;

#[cfg(test)]
mod tests;
