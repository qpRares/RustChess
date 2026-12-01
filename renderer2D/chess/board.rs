use crate::{
    color::Color,
    math::Vec2i,
    renderer::{fill_rect, text::draw_char},
};

use super::pieces::{PieceTextures, draw_piece};

use fontdue::Font;

pub struct BoardLayout {
    pub x: i32,
    pub y: i32,
    pub square: i32,
    pub board_size: i32,
    pub left_x: i32,
    pub left_width: i32,
    pub right_x: i32,
    pub right_width: i32,
}

pub fn layout(size: Vec2i) -> BoardLayout {
    let margin = 12;
    let gap = 10;

    let left_width = (size.x / 5).clamp(0, 210);
    let right_width = (size.x / 6).clamp(0, 150);

    let available_width = (size.x - 2 * margin - 2 * gap - left_width - right_width).max(0);
    let available_height = (size.y - 2 * margin).max(0);

    let square = available_width.min(available_height) / 8;
    let board_size = square * 8;

    let x = margin + left_width + gap + (available_width - board_size) / 2;
    let y = (size.y - board_size) / 2;

    BoardLayout {
        x,
        y,
        square,
        board_size,
        left_x: x - gap - left_width,
        left_width,
        right_x: x + board_size + gap,
        right_width,
    }
}

pub fn square_size(size: Vec2i) -> i32 {
    layout(size).square
}

pub fn mouse_to_square(
    size: Vec2i,
    mouse_x: i32,
    mouse_y: i32,
    flipped: bool,
) -> Option<(usize, usize)> {
    let geometry = layout(size);

    if geometry.square <= 0 {
        return None;
    }

    let x = mouse_x - geometry.x;
    let y = mouse_y - geometry.y;

    if x < 0 || y < 0 || x >= geometry.board_size || y >= geometry.board_size {
        return None;
    }

    let row = (y / geometry.square) as usize;
    let col = (x / geometry.square) as usize;

    if flipped {
        Some((7 - row, 7 - col))
    } else {
        Some((row, col))
    }
}

pub fn draw_board(
    buffer: &mut [u8],
    size: Vec2i,
    font: &Font,
    board: &[[u8; 8]; 8],
    pieces: &PieceTextures,
    selected: Option<(usize, usize)>,
    flipped: bool,
) -> Result<(), String> {
    let geometry = layout(size);
    let square = geometry.square;

    if square <= 0 {
        return Ok(());
    }

    let start_x: i32 = geometry.x;
    let start_y = geometry.y;

    let light = Color {
        r: 240,
        g: 217,
        b: 181,
        a: 255,
    };

    let dark = Color {
        r: 181,
        g: 136,
        b: 99,
        a: 255,
    };

    let highlight = Color {
        r: 210,
        g: 205,
        b: 105,
        a: 255,
    };

    let font_size = square as f32 * 0.25;
    let padding = (square / 16).max(2);

    for display_row in 0..8 {
        for display_col in 0..8 {
            let row = if flipped {
                7 - display_row
            } else {
                display_row
            };

            let col = if flipped {
                7 - display_col
            } else {
                display_col
            };

            let is_light = (row + col) % 2 == 0;
            let text_color = if is_light { dark } else { light };

            let color = if selected == Some((row as usize, col as usize)) {
                highlight
            } else if is_light {
                light
            } else {
                dark
            };

            let x = start_x + display_col * square;
            let y = start_y + display_row * square;

            fill_rect(buffer, size, x, y, square, square, color);

            let piece = board[row as usize][col as usize];
            draw_piece(buffer, size, pieces, piece, x, y)?;

            if square < 24 {
                continue;
            }

            // Draw rank labels.
            if display_col == 0 {
                draw_char(
                    buffer,
                    size,
                    font,
                    char::from(b'8' - row as u8),
                    font_size,
                    Vec2i {
                        x: x + padding,
                        y: y + padding,
                    },
                    text_color,
                );
            }

            // Draw file labels.
            if display_row == 7 {
                let character = char::from(b'a' + col as u8);
                let metrics = font.metrics(character, font_size);

                let ascent = font
                    .horizontal_line_metrics(font_size)
                    .map_or(font_size, |line| line.ascent)
                    .ceil() as i32;

                draw_char(
                    buffer,
                    size,
                    font,
                    character,
                    font_size,
                    Vec2i {
                        x: x + square - padding - metrics.xmin - metrics.width as i32,
                        y: y + square - padding - ascent + metrics.ymin,
                    },
                    text_color,
                );
            }
        }
    }

    Ok(())
}
