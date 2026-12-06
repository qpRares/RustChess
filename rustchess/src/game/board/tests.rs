use super::pieces::*;
use super::state::Game;
use super::types::{ChessMove, Color, GameStatus, MoveInput, Position};

// Test-only helper for constructing custom board positions.
impl Game {
    fn reset_tracking(&mut self) {
        self.history.clear();
        self.positions.clear();
        self.conclusion = None;
        self.draw_offer = None;
        self.positions.push(self.position_key());
    }
}

// Test-only helper for the existing public is_legal_move() API.
fn is_legal(game: &Game, from: Position, to: Position) -> bool {
    game.is_legal_move(MoveInput {
        from,
        to,
        promotion: None,
    })
}

fn empty_game() -> Game {
    let mut game = Game::new();
    game.board = [[EMPTY; 8]; 8];
    game.board[7][4] = WHITE_KING;
    game.board[0][4] = BLACK_KING;
    game.white_kingside_castling = false;
    game.white_queenside_castling = false;
    game.black_kingside_castling = false;
    game.black_queenside_castling = false;
    game.reset_tracking();
    game
}

fn quiet_knight_move() -> ChessMove {
    ChessMove {
        from: (7, 1),
        to: (5, 2),
        piece: WHITE_KNIGHT,
        captured: EMPTY,
        promotion: None,
    }
}

fn square_to_uci((row, col): Position) -> String {
    format!("{}{}", (b'a' + col as u8) as char, 8 - row)
}

#[test]
fn initial_position_has_twenty_moves() {
    let game = Game::new();
    assert_eq!(game.legal_moves().len(), 20);
    assert_eq!(game.status(), GameStatus::Ongoing);
}

#[test]
fn pawn_double_advance_and_wrong_turn() {
    let mut game = Game::new();
    assert!(game.make_uci_move("e2e4"));
    assert_eq!(game.board[4][4], WHITE_PAWN);
    assert_eq!(game.last_move().unwrap().piece, WHITE_PAWN);
    assert_eq!(game.halfmove_clock(), 0);
    assert!(!game.make_uci_move("d2d4"));
}

#[test]
fn pieces_cannot_jump_except_knights() {
    let game = Game::new();
    assert!(is_legal(&game, (7, 1), (5, 2)));
    assert!(!is_legal(&game, (7, 2), (5, 4)));
    assert!(!is_legal(&game, (7, 0), (5, 0)));
}

#[test]
fn pawn_cannot_jump_over_blocker() {
    let mut game = Game::new();
    game.board[5][4] = BLACK_KNIGHT;
    game.reset_tracking();
    assert!(!is_legal(&game, (6, 4), (4, 4)));
    assert!(!game.make_uci_move("e2e4"));
}

#[test]
fn pawn_capture_and_en_passant() {
    let mut game = Game::new();
    for m in ["e2e4", "a7a6", "e4e5", "d7d5", "e5d6"] {
        assert!(game.make_uci_move(m), "move {m} should be legal");
    }
    assert_eq!(game.board[3][3], EMPTY);
    assert_eq!(game.board[2][3], WHITE_PAWN);
    assert_eq!(game.last_move().unwrap().captured, BLACK_PAWN);
}

#[test]
fn en_passant_expires() {
    let mut game = Game::new();
    for m in ["e2e4", "a7a6", "e4e5", "d7d5", "g1f3", "a6a5"] {
        assert!(game.make_uci_move(m));
    }
    assert!(!game.make_uci_move("e5d6"));
}

#[test]
fn en_passant_that_exposes_king_is_illegal() {
    let mut game = empty_game();
    game.board[0][4] = BLACK_ROOK;
    game.board[0][0] = BLACK_KING;
    game.board[3][4] = WHITE_PAWN;
    game.board[3][3] = BLACK_PAWN;
    game.reset_tracking();
    game.history.push(ChessMove {
        from: (1, 3),
        to: (3, 3),
        piece: BLACK_PAWN,
        captured: EMPTY,
        promotion: None,
    });
    assert!(!is_legal(&game, (3, 4), (2, 3)));
    assert!(!game.make_uci_move("e5d6"));
}

#[test]
fn legal_en_passant_changes_repetition_position_key() {
    let mut game = empty_game();
    game.board[3][4] = WHITE_PAWN; // e5
    game.board[3][3] = BLACK_PAWN; // d5
    game.history.push(ChessMove {
        from: (1, 3),
        to: (3, 3),
        piece: BLACK_PAWN,
        captured: EMPTY,
        promotion: None,
    });
    let with_en_passant = game.position_key();
    game.history.clear();
    let without_en_passant = game.position_key();
    assert_ne!(with_en_passant, without_en_passant);
}

#[test]
fn illegal_en_passant_does_not_change_repetition_position_key() {
    let mut game = empty_game();
    game.board[0][4] = BLACK_ROOK;
    game.board[0][0] = BLACK_KING;
    game.board[3][4] = WHITE_PAWN;
    game.board[3][3] = BLACK_PAWN;
    game.history.push(ChessMove {
        from: (1, 3),
        to: (3, 3),
        piece: BLACK_PAWN,
        captured: EMPTY,
        promotion: None,
    });
    let with_last_move = game.position_key();
    game.history.clear();
    assert_eq!(with_last_move, game.position_key());
}

#[test]
fn pinned_rook_cannot_expose_king() {
    let mut game = empty_game();
    game.board[6][4] = WHITE_ROOK;
    game.board[0][4] = BLACK_ROOK;
    game.board[0][0] = BLACK_KING;
    game.reset_tracking();
    assert!(!is_legal(&game, (6, 4), (6, 5)));
    assert!(!game.make_uci_move("e2f2"));
}

#[test]
fn both_white_castles_move_the_rook() {
    let mut game = Game::new();
    game.board[7][5] = EMPTY;
    game.board[7][6] = EMPTY;
    game.reset_tracking();
    assert!(game.make_uci_move("e1g1"));
    assert_eq!(game.board[7][5], WHITE_ROOK);
    assert_eq!(game.board[7][6], WHITE_KING);
    assert!(!game.white_kingside_castling);
    assert!(!game.white_queenside_castling);

    let mut game = Game::new();
    game.board[7][1] = EMPTY;
    game.board[7][2] = EMPTY;
    game.board[7][3] = EMPTY;
    game.reset_tracking();
    assert!(game.make_uci_move("e1c1"));
    assert_eq!(game.board[7][3], WHITE_ROOK);
    assert_eq!(game.board[7][2], WHITE_KING);
}

#[test]
fn castling_through_attack_is_forbidden() {
    let mut game = empty_game();
    game.board[7][7] = WHITE_ROOK;
    game.board[4][2] = BLACK_BISHOP; // Bishop on c4 attacks f1.
    game.white_kingside_castling = true;
    game.reset_tracking();
    assert!(!is_legal(&game, (7, 4), (7, 6)));
    assert!(!game.make_uci_move("e1g1"));
}

#[test]
fn rook_capture_revokes_castling_rights() {
    let mut game = empty_game();
    game.board[7][7] = WHITE_ROOK;
    game.board[0][7] = BLACK_ROOK;
    game.black_kingside_castling = true;
    game.reset_tracking();
    assert!(game.make_uci_move("h1h8"));
    assert!(!game.black_kingside_castling);
}

#[test]
fn all_four_promotion_choices_are_generated() {
    let mut game = empty_game();
    game.board[1][0] = WHITE_PAWN;
    game.reset_tracking();
    assert_eq!(
        game.legal_moves_from((1, 0))
            .iter()
            .filter(|m| m.to == (0, 0))
            .count(),
        4
    );
    assert!(game.make_uci_move("a7a8n"));
    assert_eq!(game.board[0][0], WHITE_KNIGHT);
    assert_eq!(game.last_move().unwrap().promotion, Some(WHITE_KNIGHT));
}

#[test]
fn automatic_promotion_to_queen() {
    let mut game = empty_game();
    game.board[1][0] = WHITE_PAWN;
    game.reset_tracking();
    assert!(game.make_uci_move("a7a8"));
    assert_eq!(game.board[0][0], WHITE_QUEEN);
}

#[test]
fn black_pawn_can_underpromote() {
    let mut game = empty_game();
    game.board[6][0] = BLACK_PAWN;
    game.turn = Color::Black;
    game.reset_tracking();
    assert!(game.make_uci_move("a2a1r"));
    assert_eq!(game.board[7][0], BLACK_ROOK);
}

#[test]
fn fools_mate() {
    let mut game = Game::new();
    for m in ["f2f3", "e7e5", "g2g4", "d8h4"] {
        assert!(game.make_uci_move(m), "move {m} should be legal");
    }
    assert_eq!(
        game.status(),
        GameStatus::Checkmate {
            winner: Color::Black
        }
    );
    assert!(!game.make_uci_move("e1f2"));
}

#[test]
fn stalemate_is_not_checkmate() {
    let mut game = empty_game();
    game.board[7][4] = EMPTY;
    game.board[0][4] = EMPTY;
    game.board[1][5] = WHITE_KING; // f7
    game.board[2][6] = WHITE_QUEEN; // g6
    game.board[0][7] = BLACK_KING; // h8
    game.turn = Color::Black;
    game.reset_tracking();
    assert_eq!(game.status(), GameStatus::Stalemate);
}

#[test]
fn king_cannot_be_captured() {
    let mut game = empty_game();
    game.board[1][4] = WHITE_ROOK;
    game.reset_tracking();
    assert!(!is_legal(&game, (1, 4), (0, 4)));
    assert!(!game.make_uci_move("e7e8"));
}

#[test]
fn threefold_repetition_is_automatic() {
    let mut game = Game::new();
    for m in ["g1f3", "g8f6", "f3g1", "f6g8"] {
        assert!(game.make_uci_move(m));
    }
    assert_eq!(game.repetition_count(), 2);
    assert_eq!(game.status(), GameStatus::Ongoing);

    for m in ["g1f3", "g8f6", "f3g1", "f6g8"] {
        assert!(game.make_uci_move(m));
    }
    assert_eq!(game.repetition_count(), 3);
    assert_eq!(game.status(), GameStatus::DrawThreefoldRepetition);
    assert!(!game.make_uci_move("e2e4"));
}

#[test]
fn fifty_move_rule_is_automatic() {
    // Synthetic history isolates the halfmove counter from repetition.
    let mut game = Game::new();
    game.history = vec![quiet_knight_move(); 99];
    assert_eq!(game.halfmove_clock(), 99);
    assert_eq!(game.status(), GameStatus::Ongoing);

    // The 100th quiet halfmove triggers the draw immediately.
    assert!(game.make_uci_move("g1f3"));
    assert_eq!(game.halfmove_clock(), 100);
    assert_eq!(game.status(), GameStatus::DrawFiftyMoves);
    assert!(!game.make_uci_move("e7e5"));
}

#[test]
fn pawn_move_resets_fifty_move_clock() {
    let mut game = Game::new();
    game.history = vec![quiet_knight_move(); 99];
    assert!(game.make_uci_move("e2e4"));
    assert_eq!(game.halfmove_clock(), 0);
    assert_eq!(game.status(), GameStatus::Ongoing);
}

#[test]
fn dead_material_cases_with_promoted_bishops() {
    let mut game = empty_game();
    assert_eq!(game.status(), GameStatus::DrawDeadPosition); // King vs king.

    game.board[5][0] = WHITE_KNIGHT;
    game.reset_tracking();
    assert_eq!(game.status(), GameStatus::DrawDeadPosition); // King + knight vs king.

    game.board[4][1] = WHITE_KNIGHT;
    game.reset_tracking();
    assert_eq!(game.status(), GameStatus::Ongoing); // Two knights can mate with help.

    game.board[5][0] = EMPTY;
    game.board[4][1] = EMPTY;
    game.board[4][0] = WHITE_BISHOP;
    game.board[2][2] = WHITE_BISHOP;
    game.board[4][4] = BLACK_BISHOP;
    game.reset_tracking();
    assert_eq!(game.status(), GameStatus::DrawDeadPosition); // Same square colour.

    game.board[4][4] = EMPTY;
    game.board[3][4] = BLACK_BISHOP;
    game.reset_tracking();
    assert_eq!(game.status(), GameStatus::Ongoing); // Opposite square colours.
}

#[test]
fn draw_offer_is_not_an_immediate_draw() {
    let mut game = Game::new();
    assert!(!game.offer_draw(Color::White));
    assert!(game.make_uci_move("e2e4"));
    assert!(game.make_uci_move("e7e5"));
    assert!(game.offer_draw(Color::White));
    assert_eq!(game.pending_draw_offer(), Some(Color::White));
    assert!(!game.offer_draw(Color::Black)); // Cannot replace a pending offer.
    assert!(!game.accept_draw(Color::White)); // Cannot accept own offer.
    assert!(game.accept_draw(Color::Black));
    assert_eq!(game.status(), GameStatus::DrawByAgreement);
    assert!(!game.make_uci_move("g1f3"));
}

#[test]
fn opponent_can_reject_a_draw_offer() {
    let mut game = Game::new();
    assert!(game.make_uci_move("e2e4"));
    assert!(game.make_uci_move("e7e5"));
    assert!(!game.reject_draw(Color::Black));
    assert!(!game.accept_draw(Color::Black));
    assert!(game.offer_draw(Color::White));
    assert!(!game.reject_draw(Color::White));
    assert!(game.reject_draw(Color::Black));
    assert_eq!(game.pending_draw_offer(), None);
    assert_eq!(game.status(), GameStatus::Ongoing);
}

#[test]
fn draw_offer_expires_on_next_move() {
    let mut game = Game::new();
    assert!(game.make_uci_move("e2e4"));
    assert!(game.make_uci_move("e7e5"));
    assert!(game.offer_draw(Color::Black));
    assert!(game.make_uci_move("g1f3"));
    assert_eq!(game.pending_draw_offer(), None);
}

#[test]
fn resignation_ends_the_game() {
    let mut game = Game::new();
    assert!(game.resign(Color::Black));
    assert_eq!(
        game.status(),
        GameStatus::Resignation {
            winner: Color::White
        }
    );
    assert!(!game.make_uci_move("e2e4"));
}

#[test]
fn uci_move_rejects_bad_input() {
    let mut game = Game::new();
    for input in ["i2e4", "e0e4", "e2e9", "e2", "e2e4x", "e2 e4", "", "e2e4q"] {
        assert!(!game.make_uci_move(input), "invalid UCI move: {input}");
    }
    assert_eq!(game.history.len(), 0);
    assert!(game.make_uci_move("e2e4"));
    assert_eq!(game.board[6][4], EMPTY);
    assert_eq!(game.board[4][4], WHITE_PAWN);
}

#[test]
fn white_and_black_king_attacks_are_symmetric() {
    let mut game = empty_game();
    game.board[0][4] = EMPTY;
    game.board[6][4] = BLACK_KING;
    game.turn = Color::White;
    game.reset_tracking();
    assert!(game.is_in_check(Color::White));
    assert!(game.is_in_check(Color::Black));
    assert!(!is_legal(&game, (7, 4), (7, 5)));
}

#[test]
fn legal_move_can_block_a_check() {
    let mut game = empty_game();
    game.board[0][4] = BLACK_ROOK;
    game.board[0][0] = BLACK_KING;
    game.board[6][3] = WHITE_BISHOP;
    game.reset_tracking();
    assert!(game.is_in_check(Color::White));
    assert!(is_legal(&game, (6, 3), (5, 4)));
    assert!(game.make_uci_move("d2e3"));
    assert!(!game.is_in_check(Color::White));
}

#[test]
fn starting_position_perft_depth_two() {
    // Perft tests move generation and king safety without bypassing the UCI API.
    let game = Game::new();
    let mut nodes = 0usize;
    for m in game.legal_moves() {
        let mut next = game.clone();
        let uci = format!("{}{}", square_to_uci(m.from), square_to_uci(m.to));
        assert!(next.make_uci_move(&uci), "move {uci} should be legal");
        nodes += next.legal_moves().len();
    }
    assert_eq!(nodes, 400);
}
