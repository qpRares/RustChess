use crate::{color::Color, math::Vec2i, renderer::update_pixel};

use fontdue::{Font, FontSettings};

pub fn load_font() -> Result<Font, String> {
    Font::from_bytes(
        include_bytes!("../../assets/DejaVuSans.ttf") as &[u8],
        FontSettings::default(),
    )
    .map_err(|error| error.to_string())
}

pub fn draw_char(
    buffer: &mut [u8],
    size: Vec2i,
    font: &Font,
    character: char,
    font_size: f32,
    position: Vec2i,
    color: Color,
) {
    let Vec2i { x, y } = position;

    let (metrics, bitmap) = font.rasterize(character, font_size);

    let ascent = font
        .horizontal_line_metrics(font_size)
        .map_or(font_size, |line| line.ascent);

    let baseline = y + ascent.ceil() as i32;

    for row in 0..metrics.height {
        for col in 0..metrics.width {
            let coverage = bitmap[row * metrics.width + col];

            update_pixel(
                buffer,
                size,
                Vec2i {
                    x: x + metrics.xmin + col as i32,
                    y: baseline - metrics.ymin - metrics.height as i32 + row as i32,
                },
                Color {
                    r: color.r,
                    g: color.g,
                    b: color.b,
                    a: ((coverage as u16 * color.a as u16) / 255) as u8,
                },
            );
        }
    }
}

pub fn draw_text(
    buffer: &mut [u8],
    size: Vec2i,
    font: &Font,
    text: &str,
    font_size: f32,
    position: Vec2i,
    color: Color,
) {
    let Vec2i { x, y } = position;

    let mut cursor_x = x as f32;

    for character in text.chars() {
        draw_char(
            buffer,
            size,
            font,
            character,
            font_size,
            Vec2i {
                x: cursor_x.round() as i32,
                y,
            },
            color,
        );

        cursor_x += font.metrics(character, font_size).advance_width;
    }
}
