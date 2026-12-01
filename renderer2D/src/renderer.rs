use crate::color::Color;
use crate::math::Vec2i;
pub mod image;
pub mod text;

pub fn update_pixel(buffer: &mut [u8], size: Vec2i, p: Vec2i, c: Color) {
    if p.x < 0 || p.x >= size.x || p.y < 0 || p.y >= size.y {
        return;
    }

    if c.a == 0 {
        return;
    }

    let index = ((p.y * size.x + p.x) * 4) as usize;

    if c.a == 255 {
        buffer[index] = c.b;
        buffer[index + 1] = c.g;
        buffer[index + 2] = c.r;
        buffer[index + 3] = 255;
        return;
    }

    let alpha = c.a as u32;
    let inverse_alpha = 255 - alpha;

    buffer[index] = ((c.b as u32 * alpha + buffer[index] as u32 * inverse_alpha + 127) / 255) as u8;

    buffer[index + 1] =
        ((c.g as u32 * alpha + buffer[index + 1] as u32 * inverse_alpha + 127) / 255) as u8;

    buffer[index + 2] =
        ((c.r as u32 * alpha + buffer[index + 2] as u32 * inverse_alpha + 127) / 255) as u8;

    buffer[index + 3] = 255;
}

pub fn fill_rect(
    buffer: &mut [u8],
    size: Vec2i,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    color: Color,
) {
    // Clip rectangle to framebuffer bounds.
    let x0 = x.clamp(0, size.x);
    let y0 = y.clamp(0, size.y);
    let x1 = (x + width).clamp(0, size.x);
    let y1 = (y + height).clamp(0, size.y);

    for py in y0..y1 {
        for px in x0..x1 {
            update_pixel(buffer, size, Vec2i { x: px, y: py }, color);
        }
    }
}
