use crate::{
    board::layout,
    color::Color,
    math::Vec2i,
    network::{ClientState, Side},
    renderer::{fill_rect, text::draw_text},
};

use fontdue::Font;

const CLOCK_PADDING: i32 = 10;
const CLOCK_GAP: i32 = 8;

struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

fn format_clock(milliseconds: u64) -> String {
    let seconds = milliseconds.div_ceil(1000);
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn clock_font_sizes(width: i32) -> (f32, f32) {
    let label_size = (width as f32 * 0.13).clamp(11.0, 16.0);
    let clock_size = (width as f32 * 0.23).clamp(16.0, 28.0);

    (label_size, clock_size)
}

fn line_height(font: &Font, font_size: f32) -> i32 {
    font.horizontal_line_metrics(font_size)
        .map_or(font_size, |metrics| metrics.new_line_size)
        .ceil() as i32
}

fn clock_height(font: &Font, width: i32) -> i32 {
    let (label_size, clock_size) = clock_font_sizes(width);

    2 * CLOCK_PADDING + line_height(font, label_size) + CLOCK_GAP + line_height(font, clock_size)
}

fn draw_clock(
    buffer: &mut [u8],
    size: Vec2i,
    font: &Font,
    side: Side,
    milliseconds: u64,
    active: bool,
    rect: Rect,
) {
    let Rect {
        x,
        y,
        width,
        height,
    } = rect;

    if width <= 0 || height <= 0 {
        return;
    }

    let background = if active {
        Color {
            r: 65,
            g: 85,
            b: 62,
            a: 255,
        }
    } else {
        Color {
            r: 36,
            g: 38,
            b: 42,
            a: 255,
        }
    };

    let foreground = Color {
        r: 245,
        g: 245,
        b: 245,
        a: 255,
    };

    let (label_size, clock_size) = clock_font_sizes(width);

    fill_rect(buffer, size, x, y, width, height, background);

    draw_text(
        buffer,
        size,
        font,
        side.name(),
        label_size,
        Vec2i {
            x: x + CLOCK_PADDING,
            y: y + CLOCK_PADDING,
        },
        foreground,
    );

    draw_text(
        buffer,
        size,
        font,
        &format_clock(milliseconds),
        clock_size,
        Vec2i {
            x: x + CLOCK_PADDING,
            y: y + CLOCK_PADDING + line_height(font, label_size) + CLOCK_GAP,
        },
        foreground,
    );
}

fn result_text(message: &str) -> Option<(&'static str, &'static str)> {
    let mut fields = message.split_whitespace();

    if fields.next()? != "RESULT" {
        return None;
    }

    let title = match fields.next()? {
        "WHITE" => "WHITE WINS",
        "BLACK" => "BLACK WINS",
        "DRAW" => "DRAW",
        _ => return None,
    };

    let reason = match fields.next()? {
        "CHECKMATE" => "Checkmate",
        "TIMEOUT" => "Timeout",
        "DISCONNECT" => "Opponent disconnected",
        "RESIGNATION" => "Resignation",
        "STALEMATE" => "Stalemate",
        "DEAD_POSITION" => "Dead position",
        "THREEFOLD_REPETITION" => "Threefold repetition",
        "FIFTY_MOVES" => "50-move rule",
        "AGREEMENT" => "Draw by agreement",
        _ => "Game finished",
    };

    Some((title, reason))
}

fn draw_result(buffer: &mut [u8], size: Vec2i, font: &Font, message: &str) {
    let Some((title, reason)) = result_text(message) else {
        return;
    };

    let width = (size.x - 20).min(360);
    let height = (size.y - 20).min(150);

    if width <= 0 || height <= 0 {
        return;
    }

    let x = (size.x - width) / 2;
    let y = (size.y - height) / 2;

    let background = Color {
        r: 30,
        g: 32,
        b: 36,
        a: 255,
    };

    let foreground = Color {
        r: 245,
        g: 245,
        b: 245,
        a: 255,
    };

    fill_rect(buffer, size, x, y, width, height, background);

    let title_size = 27.0;
    let reason_size = 16.0;

    let text_width = |text: &str, font_size: f32| -> i32 {
        text.chars()
            .map(|c| font.metrics(c, font_size).advance_width)
            .sum::<f32>()
            .ceil() as i32
    };

    draw_text(
        buffer,
        size,
        font,
        title,
        title_size,
        Vec2i {
            x: x + (width - text_width(title, title_size)) / 2,
            y: y + height / 2 - 35,
        },
        foreground,
    );

    draw_text(
        buffer,
        size,
        font,
        reason,
        reason_size,
        Vec2i {
            x: x + (width - text_width(reason, reason_size)) / 2,
            y: y + height / 2 + 12,
        },
        foreground,
    );
}

pub fn draw_hud(buffer: &mut [u8], size: Vec2i, font: &Font, state: &ClientState) {
    let geometry = layout(size);

    if geometry.square <= 0 {
        return;
    }

    let background = Color {
        r: 30,
        g: 32,
        b: 36,
        a: 255,
    };

    let foreground = Color {
        r: 230,
        g: 230,
        b: 230,
        a: 255,
    };

    // History panel.
    fill_rect(
        buffer,
        size,
        geometry.left_x,
        geometry.y,
        geometry.left_width,
        geometry.board_size,
        background,
    );

    let history_font_size = (geometry.square as f32 * 0.23).clamp(10.0, 15.0);

    draw_text(
        buffer,
        size,
        font,
        "MOVES",
        history_font_size,
        Vec2i {
            x: geometry.left_x + 8,
            y: geometry.y + 10,
        },
        foreground,
    );

    // Show the latest moves when the list becomes too long.
    let line_height = (history_font_size * 1.8) as i32;
    let visible_lines = ((geometry.board_size - 45) / line_height).max(0) as usize;

    let first = state.history.len().saturating_sub(visible_lines);

    for (offset, index) in (first..state.history.len()).enumerate() {
        let uci = &state.history[index];

        let label = if index % 2 == 0 {
            format!("{}. {uci}", index / 2 + 1)
        } else {
            format!("... {uci}")
        };

        draw_text(
            buffer,
            size,
            font,
            &label,
            history_font_size,
            Vec2i {
                x: geometry.left_x + 8,
                y: geometry.y + 38 + offset as i32 * line_height,
            },
            foreground,
        );
    }

    // Clocks follow the visual orientation of the board.
    let top_side = if state.black_view() {
        Side::White
    } else {
        Side::Black
    };

    let bottom_side = if state.black_view() {
        Side::Black
    } else {
        Side::White
    };

    let (white_ms, black_ms) = state.displayed_times();

    let time_for = |side: Side| match side {
        Side::White => white_ms,
        Side::Black => black_ms,
    };

    let height = clock_height(font, geometry.right_width);

    draw_clock(
        buffer,
        size,
        font,
        top_side,
        time_for(top_side),
        state.started && !state.finished && state.turn == Some(top_side),
        Rect {
            x: geometry.right_x,
            y: geometry.y + 4,
            width: geometry.right_width,
            height,
        },
    );

    draw_clock(
        buffer,
        size,
        font,
        bottom_side,
        time_for(bottom_side),
        state.started && !state.finished && state.turn == Some(bottom_side),
        Rect {
            x: geometry.right_x,
            y: geometry.y + geometry.board_size - height - 4,
            width: geometry.right_width,
            height,
        },
    );

    if state.finished {
        draw_result(buffer, size, font, &state.message);
    }
}
