use crate::gfx::canvas::Canvas;

pub const CAT_PALETTE: [u32; 11] = [
    0x0000_0000, // 0: transparent
    0x00FF_9F43, // 1 G: warm ginger coat
    0x00D9_6B27, // 2 D: deeper ginger tabby stripes
    0x00FF_F0D6, // 3 C: warm cream belly / paws / muzzle / tail tip
    0x00FF_8FAB, // 4 P: pink inner ear & nose
    0x002C_E5C5, // 5 M: signature FloatPlay Mint-Teal scarf
    0x0018_B59B, // 6 T: deeper teal scarf fold / fluttering tail
    0x00FF_FFFF, // 7 W: eye white / gleam
    0x0010_1B24, // 8 K: eye pupil
    0x00FF_E066, // 9 Y: golden collar bell
    0x00FF_5F57, // 10 X: bonk alert highlight
];

const fn map_cat(b: u8) -> u8 {
    match b {
        b'G' => 1,
        b'D' => 2,
        b'C' => 3,
        b'P' => 4,
        b'M' => 5,
        b'T' => 6,
        b'W' => 7,
        b'K' => 8,
        b'Y' => 9,
        b'X' => 10,
        _ => 0,
    }
}

const fn parse_sprite<const W: usize, const H: usize, const N: usize>(
    rows: [&[u8; W]; H],
) -> [u8; N] {
    let mut out = [0u8; N];
    let mut r = 0;
    while r < H {
        let mut c = 0;
        while c < W {
            out[r * W + c] = map_cat(rows[r][c]);
            c += 1;
        }
        r += 1;
    }
    out
}

pub const CAT_W: usize = 20;
pub const CAT_H: usize = 16;

pub const CAT_IDLE: [u8; CAT_W * CAT_H] = parse_sprite::<20, 16, 320>([
    b"........DG....DG....",
    b"........DPG..DPG....",
    b"........GGGGGGGG....",
    b".......GDDGGGGDGG...",
    b".......GGGGGGWKGG...",
    b".......GGGGGCWKCG...",
    b".CC.....GGGGCCCP....",
    b".G.....TMMMMMTM.....",
    b".DG...TGGMMYMM......",
    b"..G...GGGGGGGG......",
    b"..GGGGGGGCCCGG......",
    b"...GGGGGGCCCGG......",
    b"....GGGGGGGG........",
    b"....GG....GG........",
    b"....CC....CC........",
    b"....................",
]);

pub const CAT_BLINK: [u8; CAT_W * CAT_H] = parse_sprite::<20, 16, 320>([
    b"........DG....DG....",
    b"........DPG..DPG....",
    b"........GGGGGGGG....",
    b".......GDDGGGGDGG...",
    b".......GGGGGGGGGG...",
    b".......GGGGCKKCCG...",
    b".CC.....GGGGCCCP....",
    b".G.....TMMMMMTM.....",
    b".DG...TGGMMYMM......",
    b"..G...GGGGGGGG......",
    b"..GGGGGGGCCCGG......",
    b"...GGGGGGCCCGG......",
    b"....GGGGGGGG........",
    b"....GG....GG........",
    b"....CC....CC........",
    b"....................",
]);

pub const CAT_RUN_1: [u8; CAT_W * CAT_H] = parse_sprite::<20, 16, 320>([
    b"........DG....DG....",
    b"........DPG..DPG....",
    b"........GGGGGGGG....",
    b".......GDDGGGGDGG...",
    b".......GGGGGGWKGG...",
    b".......GGGGGCWKCG...",
    b"CC......GGGGCCCP....",
    b".GG..TTTMMMMMTM.....",
    b"..G.TTGGGMMYMM......",
    b"..GGGGGGGGGGGG......",
    b"...GGGGGGCCCGG......",
    b"....GGGGGCCCGG......",
    b".....GGGGG.GG.......",
    b"...GG.......GG......",
    b"...CC........CC.....",
    b"....................",
]);

pub const CAT_RUN_2: [u8; CAT_W * CAT_H] = parse_sprite::<20, 16, 320>([
    b"........DG....DG....",
    b"........DPG..DPG....",
    b"........GGGGGGGG....",
    b".......GDDGGGGDGG...",
    b".......GGGGGGWKGG...",
    b".......GGGGGCWKCG...",
    b".CC.....GGGGCCCP....",
    b".GG.TTTTMMMMMTM.....",
    b"..G...GGGMMYMM......",
    b"..GGGGGGGGGGGG......",
    b"...GGGGGGCCCGG......",
    b"....GGGGGCCCGG......",
    b".....GGGGG.GG.......",
    b"......GG..GG........",
    b"......CC..CC........",
    b"....................",
]);

pub const CAT_JUMP: [u8; CAT_W * CAT_H] = parse_sprite::<20, 16, 320>([
    b"........DG....DG....",
    b"........DPG..DPG....",
    b"........GGGGGGGG....",
    b".......GDDGGGGDGG...",
    b".......GGGGGGWKGG...",
    b".......GGGGGCWKCG...",
    b"........GGGGCCCP....",
    b"CC..TTTTMMMMMTM.....",
    b".GG..TTGGMMYMM......",
    b"..GGGGGGGGGGGG......",
    b"...GGGGGGCCCGG......",
    b"....GGGGGGGG........",
    b"...GG......GG.......",
    b"..CC........CC......",
    b"....................",
    b"....................",
]);

pub const CAT_BONK: [u8; CAT_W * CAT_H] = parse_sprite::<20, 16, 320>([
    b"..C.....DG....DG....",
    b".CG.....DPG..DPG....",
    b".DG.....GGGGGGGG....",
    b".GG....GDDGGGGDGG...",
    b".G.....GGGGGGWXWG...",
    b".G.....GGGGGCWXWG...",
    b"..G.....GGGGCCCP....",
    b"..GG...TMMMMMTM.....",
    b"...G..TGGMMYMM......",
    b"...GGGGGGGGGGG......",
    b"....GGGGGCCCGG......",
    b"....GGGGGGGG........",
    b"....GG....GG........",
    b"....CC....CC........",
    b"....................",
    b"....................",
]);

pub const DUCK_W: usize = 24;
pub const DUCK_H: usize = 11;

pub const CAT_DUCK_1: [u8; DUCK_W * DUCK_H] = parse_sprite::<24, 11, 264>([
    b"............DG....DG....",
    b"............DPG..DPG....",
    b"CC.........GGGGGGGGGG...",
    b".GGG..TTTTTMMMMGGWKGG...",
    b"..GGGGGGTTTMMMYGCWKCP...",
    b"...GGGGGGGGGGGCCCCC.....",
    b"....GGGGGGGGCCCGG.......",
    b".....GGG........GG......",
    b"...GG............CC.....",
    b"...CC...................",
    b"........................",
]);

pub const CAT_DUCK_2: [u8; DUCK_W * DUCK_H] = parse_sprite::<24, 11, 264>([
    b"............DG....DG....",
    b"............DPG..DPG....",
    b".CC........GGGGGGGGGG...",
    b"..GG.TTTTTTMMMMGGWKGG...",
    b"..GGGGGGGGMMMYYGCWKCP...",
    b"...GGGGGGGGGGGCCCCC.....",
    b"....GGGGGGGGCCCGG.......",
    b".....GGG.......GG.......",
    b"......GG.......CC.......",
    b"......CC................",
    b"........................",
]);

pub const CLOUD_PALETTE: [u32; 3] = [0x0000_0000, 0x001F_263B, 0x0026_2F47];
pub const CLOUD_W: usize = 16;
pub const CLOUD_H: usize = 5;
pub const CLOUD_SPRITE: [u8; CLOUD_W * CLOUD_H] = [
    0, 0, 0, 0, 0, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, //
    0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 0, 0, 0, //
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
];

pub const BIRD_PALETTE: [u32; 5] = [
    0x0000_0000,
    0x004A_5678, // 1: slate-indigo wing/body
    0x009B_ACDA, // 2: soft wingtip highlight
    0x002C_E5C5, // 3: FloatPlay mint eye gleam
    0x00FF_B84D, // 4: warm beak
];

pub const BIRD_W: usize = 14;
pub const BIRD_H: usize = 9;

pub const BIRD_FRAME_1: [u8; BIRD_W * BIRD_H] = [
    0, 0, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 1, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 1, 1, 1, 0, 0, 1, 1, 0, 0, 0, 0, //
    0, 4, 4, 1, 3, 1, 1, 1, 2, 1, 1, 0, 0, 0, //
    0, 0, 0, 1, 1, 1, 1, 1, 1, 2, 1, 2, 0, 0, //
    0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
];

pub const BIRD_FRAME_2: [u8; BIRD_W * BIRD_H] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 4, 4, 1, 3, 1, 1, 1, 1, 1, 0, 0, 0, 0, //
    0, 0, 0, 1, 1, 1, 1, 1, 2, 1, 1, 2, 0, 0, //
    0, 0, 0, 0, 0, 1, 2, 1, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 2, 1, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
];

pub fn draw_cat(
    canvas: &mut Canvas,
    x: f32,
    ground_y: f32,
    jump_y: f32,
    sprite_idx: usize,
    ducking: bool,
) {
    let px = 2.0;
    if ducking && jump_y <= 0.5 {
        let top = ground_y - (DUCK_H as f32 - 1.0) * px;
        let frame = if sprite_idx.is_multiple_of(2) {
            &CAT_DUCK_1
        } else {
            &CAT_DUCK_2
        };
        canvas.blit_sprite(x, top, px, DUCK_W, DUCK_H, &CAT_PALETTE, frame);
    } else {
        let top = ground_y - jump_y - (CAT_H as f32 - 1.0) * px;
        let frame = match sprite_idx {
            0 => &CAT_IDLE,
            1 => &CAT_BLINK,
            2 => &CAT_RUN_1,
            3 => &CAT_RUN_2,
            4 => &CAT_JUMP,
            _ => &CAT_BONK,
        };
        canvas.blit_sprite(x, top, px, CAT_W, CAT_H, &CAT_PALETTE, frame);
    }
}
