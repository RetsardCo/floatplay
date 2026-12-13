use super::board::{Color, PieceKind};
use crate::gfx::canvas::Canvas;

pub const PIECE_W: usize = 18;
pub const PIECE_H: usize = 18;

pub const WHITE_PALETTE: [u32; 6] = [
    0x0000_0000, // 0: transparent
    0x0018_1E2B, // 1 O: crisp dark outline
    0x00FF_F8EA, // 2 B: warm ivory body
    0x00D8_CEBC, // 3 S: warm beige shadow
    0x00FF_FFFF, // 4 H: specular white highlight
    0x00FF_9F43, // 5 J: warm ginger-gold trim
];

pub const BLACK_PALETTE: [u32; 6] = [
    0x0000_0000, // 0: transparent
    0x000D_111A, // 1 O: deep midnight outline
    0x0023_2B3D, // 2 B: slate-indigo body
    0x0016_1C28, // 3 S: deep shadow fold
    0x008F_A3C4, // 4 H: cool silver rim highlight
    0x002C_E5C5, // 5 J: FloatPlay Mint-Teal emblem gleam
];

const fn map_px(b: u8) -> u8 {
    match b {
        b'O' => 1,
        b'B' => 2,
        b'S' => 3,
        b'H' => 4,
        b'J' => 5,
        _ => 0,
    }
}

const fn parse_18x18(rows: [&[u8; 18]; 18]) -> [u8; PIECE_W * PIECE_H] {
    let mut out = [0u8; PIECE_W * PIECE_H];
    let mut r = 0;
    while r < 18 {
        let mut c = 0;
        while c < 18 {
            out[r * 18 + c] = map_px(rows[r][c]);
            c += 1;
        }
        r += 1;
    }
    out
}

pub const PAWN_SPRITE: [u8; PIECE_W * PIECE_H] = parse_18x18([
    b"..................",
    b"..................",
    b"..................",
    b".......OOOO.......",
    b"......OHBBBO......",
    b"......OHBBSO......",
    b"......OBBSSO......",
    b".......OOOO.......",
    b"......OHBBBO......",
    b".......OBSO.......",
    b"......OHBBBO......",
    b"......OBBSSO......",
    b".....OHBBBBSO.....",
    b".....OBBBBBBO.....",
    b"....OHBBBBBBBO....",
    b"....OSSSSSSSSO....",
    b"....OOOOOOOOOO....",
    b"..................",
]);

pub const KNIGHT_SPRITE: [u8; PIECE_W * PIECE_H] = parse_18x18([
    b"..................",
    b".......OOO.OO.....",
    b"......OHBOOHBO....",
    b".....OOHBBBBBO....",
    b"....OJJBBJOHBO....",
    b"...OHBBBBBBBBO....",
    b"...OBBBBBBSSSBO...",
    b"..OHBBBBBBO..OO...",
    b"..OBBSSBBO........",
    b"..OBBOOBBBO.......",
    b"..OBO.OHBBO.......",
    b"......OBBSSO......",
    b".....OHBBBBSO.....",
    b".....OBBBBBBO.....",
    b"....OHBBBBBBBO....",
    b"....OSSSSSSSSO....",
    b"....OOOOOOOOOO....",
    b"..................",
]);

pub const BISHOP_SPRITE: [u8; PIECE_W * PIECE_H] = parse_18x18([
    b"........OO........",
    b".......OJJO.......",
    b".......OOOO.......",
    b"......OHBBBO......",
    b".....OHBBOBBO.....",
    b".....OBBOOSSO.....",
    b".....OBOBBBBO.....",
    b"......OBBBBO......",
    b".......OSSO.......",
    b".....OOJBBJOO.....",
    b"......OHBBBO......",
    b"......OBBSSO......",
    b".....OHBBBBSO.....",
    b".....OBBBBBBO.....",
    b"....OHBBBBBBBO....",
    b"....OSSSSSSSSO....",
    b"....OOOOOOOOOO....",
    b"..................",
]);

pub const ROOK_SPRITE: [u8; PIECE_W * PIECE_H] = parse_18x18([
    b"..................",
    b"...OOO..OO..OOO...",
    b"...OHBOOHBOOHBO...",
    b"...OBBBBBBBBBBO...",
    b"...OBBBBBBBBBBO...",
    b"....OSSSSSSSSO....",
    b".....OHBBBBBO.....",
    b".....OBBBBBBO.....",
    b".....OBBBBBBO.....",
    b".....OBBSSSBO.....",
    b".....OHBBBBBO.....",
    b".....OBBBBBBO.....",
    b".....OBBSSSBO.....",
    b"....OHBBBBBBBO....",
    b"....OBBBBBBBBO....",
    b"....OSSSSSSSSO....",
    b"....OOOOOOOOOO....",
    b"..................",
]);

pub const QUEEN_SPRITE: [u8; PIECE_W * PIECE_H] = parse_18x18([
    b"..OO...OOOO...OO..",
    b".OJJO.OOHBBO.OJJO.",
    b"..OO..OB..BO..OO..",
    b"..OHO.OB..BO.OBO..",
    b"..OBO.OB..BO.OBO..",
    b"..OBBOOHBBBOOBBO..",
    b"...OBBBBBBBBBBO...",
    b"...OHBBJBBJBBBO...",
    b"....OBBBBBBBBO....",
    b".....OBSSSSBO.....",
    b".....OHBBBBBO.....",
    b".....OBBBBBBO.....",
    b"....OHBBBBBBBO....",
    b"....OBBSSSSBBO....",
    b"...OHBBBBBBBBBO...",
    b"...OSSSSSSSSSSO...",
    b"...OOOOOOOOOOOO...",
    b"..................",
]);

pub const KING_SPRITE: [u8; PIECE_W * PIECE_H] = parse_18x18([
    b"........OO........",
    b".......OJJO.......",
    b"......OJJJJO......",
    b".......OJJO.......",
    b".......OOOO.......",
    b"....OOOHBBBOOO....",
    b"...OHBBBBBBBBSO...",
    b"...OBBBSBBBSBBO...",
    b"...OBBBBBBBBBBO...",
    b"....OHBBBBBBBO....",
    b".....OJJJJJJO.....",
    b".....OHBBBBBO.....",
    b".....OBBSSSBO.....",
    b"....OHBBBBBBBO....",
    b"....OBBBBBBBBO....",
    b"....OSSSSSSSSO....",
    b"....OOOOOOOOOO....",
    b"..................",
]);

pub fn sprite_for_kind(kind: PieceKind) -> &'static [u8; PIECE_W * PIECE_H] {
    match kind {
        PieceKind::Pawn => &PAWN_SPRITE,
        PieceKind::Knight => &KNIGHT_SPRITE,
        PieceKind::Bishop => &BISHOP_SPRITE,
        PieceKind::Rook => &ROOK_SPRITE,
        PieceKind::Queen => &QUEEN_SPRITE,
        PieceKind::King => &KING_SPRITE,
    }
}

pub fn draw_piece(canvas: &mut Canvas, x: f32, y: f32, scale: f32, color: Color, kind: PieceKind) {
    let palette = match color {
        Color::White => &WHITE_PALETTE,
        Color::Black => &BLACK_PALETTE,
    };
    canvas.blit_sprite(
        x,
        y,
        scale,
        PIECE_W,
        PIECE_H,
        palette,
        sprite_for_kind(kind),
    );
}
