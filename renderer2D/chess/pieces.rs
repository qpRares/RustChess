use crate::{
    math::Vec2i,
    renderer::image::{draw_image, rasterize_svg},
};

use image::RgbaImage;

const PIECE_SVGS: [(&str, &[u8]); 12] = [
    ("wP", include_bytes!("../assets/pieces/wP.svg")),
    ("bP", include_bytes!("../assets/pieces/bP.svg")),
    ("wN", include_bytes!("../assets/pieces/wN.svg")),
    ("bN", include_bytes!("../assets/pieces/bN.svg")),
    ("wB", include_bytes!("../assets/pieces/wB.svg")),
    ("bB", include_bytes!("../assets/pieces/bB.svg")),
    ("wR", include_bytes!("../assets/pieces/wR.svg")),
    ("bR", include_bytes!("../assets/pieces/bR.svg")),
    ("wQ", include_bytes!("../assets/pieces/wQ.svg")),
    ("bQ", include_bytes!("../assets/pieces/bQ.svg")),
    ("wK", include_bytes!("../assets/pieces/wK.svg")),
    ("bK", include_bytes!("../assets/pieces/bK.svg")),
];

pub struct PieceTextures {
    textures: Vec<RgbaImage>,
    pub square_size: u32,
}

pub fn load_pieces(square_size: u32) -> Result<PieceTextures, String> {
    if square_size == 0 {
        return Err("Invalid square size".to_string());
    }

    let mut textures = Vec::with_capacity(12);

    for (name, svg) in PIECE_SVGS {
        let image = rasterize_svg(svg, square_size)
            .map_err(|error| format!("Failed to load {name}: {error}"))?;

        textures.push(image);
    }

    Ok(PieceTextures {
        textures,
        square_size,
    })
}

pub fn draw_piece(
    buffer: &mut [u8],
    size: Vec2i,
    pieces: &PieceTextures,
    piece: u8,
    x: i32,
    y: i32,
) -> Result<(), String> {
    if piece == 0 {
        return Ok(());
    }

    let texture = pieces
        .textures
        .get((piece - 1) as usize)
        .ok_or_else(|| format!("Invalid piece ID: {piece}"))?;

    draw_image(buffer, size, texture, x, y);

    Ok(())
}
