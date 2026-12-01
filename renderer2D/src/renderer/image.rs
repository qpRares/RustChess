use crate::{color::Color, math::Vec2i, renderer::update_pixel};

use image::{Rgba, RgbaImage};
use resvg::{tiny_skia, usvg};

pub fn draw_image(buffer: &mut [u8], size: Vec2i, image: &RgbaImage, x: i32, y: i32) {
    for (col, row, pixel) in image.enumerate_pixels() {
        update_pixel(
            buffer,
            size,
            Vec2i {
                x: x + col as i32,
                y: y + row as i32,
            },
            Color {
                r: pixel[0],
                g: pixel[1],
                b: pixel[2],
                a: pixel[3],
            },
        );
    }
}

pub fn rasterize_svg(svg: &[u8], target_size: u32) -> Result<RgbaImage, String> {
    if target_size == 0 {
        return Err("Invalid target size".to_string());
    }

    // Parse the SVG.
    let tree =
        usvg::Tree::from_data(svg, &usvg::Options::default()).map_err(|error| error.to_string())?;

    // Create a transparent pixel buffer.
    let mut pixmap =
        tiny_skia::Pixmap::new(target_size, target_size).ok_or("Failed to create pixmap")?;

    // Scale the vector image.
    let scale =
        (target_size as f32 / tree.size().width()).min(target_size as f32 / tree.size().height());

    let transform = tiny_skia::Transform::from_scale(scale, scale);

    // Render SVG into the pixmap.
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // Convert premultiplied RGBA to standard RGBA.
    let mut image = RgbaImage::new(target_size, target_size);

    for (index, pixel) in pixmap.pixels().iter().enumerate() {
        let color = pixel.demultiply();

        let x = index as u32 % target_size;
        let y = index as u32 / target_size;

        image.put_pixel(
            x,
            y,
            Rgba([color.red(), color.green(), color.blue(), color.alpha()]),
        );
    }

    Ok(image)
}
