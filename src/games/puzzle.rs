use std::time::Duration;

use winit::keyboard::{Key, NamedKey};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

#[cfg(debug_assertions)]
use crate::games::GameId;
use crate::games::{AnimationMode, Game, Header, InputEvent, InputResult};
use crate::gfx::canvas::Canvas;
use crate::gfx::text::{FontWeight, TextRenderer};
use crate::rng::Rng;
use crate::save::{self, Reader, SaveError, Writer};
use crate::ui::chrome::TITLEBAR_H;
use crate::ui::theme;

pub const PUZZLE_W: u32 = 376;
pub const PUZZLE_H: u32 = 436;
pub const CUSTOM_PIC_IDX: usize = 4;

const BOARD_X: f32 = 16.0;
const BOARD_Y: f32 = 42.0;
const BOARD_W: f32 = 344.0;
const BOARD_CX: f32 = BOARD_X + BOARD_W * 0.5;
const BOARD_CY: f32 = BOARD_Y + BOARD_W * 0.5;
const INNER_PAD: f32 = 5.0;
const GRID_X: f32 = BOARD_X + INNER_PAD;
const GRID_Y: f32 = BOARD_Y + INNER_PAD;
const GRID_W: f32 = BOARD_W - INNER_PAD * 2.0;
const TILE_GAP: f32 = 3.0;

const CTRL_Y: f32 = 398.0;
const CTRL_H: f32 = 26.0;
const SIZE_BTN_W: f32 = 30.0;
const SIZE_BTN_STEP: f32 = 34.0;
const PIC_PILL_X: f32 = 122.0;
const PIC_PILL_W: f32 = 124.0;
const BROWSE_X: f32 = 252.0;
const BROWSE_W: f32 = 40.0;
const PEEK_X: f32 = 297.0;
const PEEK_W: f32 = 29.0;
const SHUFFLE_X: f32 = 331.0;
const SHUFFLE_W: f32 = 29.0;

const SLIDE_ANIM_SECS: f32 = 0.10;
const TOAST_DURATION_SECS: f32 = 2.2;

static PICTURES: [(&str, &[u8]); 4] = [
    ("Lake", include_bytes!("../../assets/nature_lake.jpg")),
    ("Forest", include_bytes!("../../assets/nature_forest.jpg")),
    ("Coast", include_bytes!("../../assets/nature_coast.jpg")),
    ("Falls", include_bytes!("../../assets/nature_waterfall.jpg")),
];

struct DecodedImage {
    width: u32,
    height: u32,
    pixels: Vec<u32>,
}

struct SlideAnim {
    moving_tiles: Vec<u8>,
    dx_cells: f32,
    dy_cells: f32,
    elapsed: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PuzzleHover {
    Size(u8),
    PrevPic,
    NextPic,
    Browse,
    Peek,
    Shuffle,
    Tile(usize),
}

pub struct PuzzleGame {
    grid_size: u8,
    picture_idx: usize,
    board: Vec<u8>,
    moves: u32,
    elapsed_secs: f32,
    timer_accum: f32,
    solved: bool,
    new_best: bool,
    paused: bool,
    peek_key: bool,
    peek_mouse: bool,
    drop_hover: bool,
    toast: Option<(String, f32)>,
    best_moves: [u32; 3],
    best_secs: [u32; 3],
    decoded: Option<(usize, DecodedImage)>,
    anim: Option<SlideAnim>,
    hover: Option<PuzzleHover>,
    rng: Rng,
    save_requested: bool,
}

impl PuzzleGame {
    pub fn new() -> Self {
        let mut g = Self {
            grid_size: 4,
            picture_idx: 0,
            board: Vec::new(),
            moves: 0,
            elapsed_secs: 0.0,
            timer_accum: 0.0,
            solved: false,
            new_best: false,
            paused: false,
            peek_key: false,
            peek_mouse: false,
            drop_hover: false,
            toast: None,
            best_moves: [0; 3],
            best_secs: [0; 3],
            decoded: None,
            anim: None,
            hover: None,
            rng: Rng::from_time(),
            save_requested: false,
        };
        g.shuffle_new();
        g
    }

    fn has_custom_image() -> bool {
        save::custom_puzzle_path().is_some_and(|p| p.is_file())
    }

    fn available_picture_count() -> usize {
        if Self::has_custom_image() {
            PICTURES.len() + 1
        } else {
            PICTURES.len()
        }
    }

    fn picture_label(idx: usize) -> &'static str {
        if idx == CUSTOM_PIC_IDX {
            "Custom"
        } else {
            PICTURES.get(idx).map(|p| p.0).unwrap_or("Lake")
        }
    }

    pub fn set_drop_hover(&mut self, hovering: bool) {
        self.drop_hover = hovering;
    }

    pub fn show_toast(&mut self, msg: &str) {
        self.toast = Some((msg.to_string(), TOAST_DURATION_SECS));
    }

    pub fn on_custom_image_loaded(&mut self) {
        self.drop_hover = false;
        self.picture_idx = CUSTOM_PIC_IDX;
        self.decoded = None;
        self.ensure_decoded();
        if self.solved {
            self.shuffle_new();
        }
        self.show_toast("Custom photo loaded");
        self.save_requested = true;
    }

    fn size_index(size: u8) -> usize {
        match size {
            3 => 0,
            4 => 1,
            _ => 2,
        }
    }

    fn blank_value(&self) -> u8 {
        self.grid_size * self.grid_size - 1
    }

    fn is_board_solved(board: &[u8]) -> bool {
        board.iter().enumerate().all(|(i, &v)| usize::from(v) == i)
    }

    pub fn shuffle_new(&mut self) {
        let n = self.grid_size as usize;
        let total = n * n;
        let mut board: Vec<u8> = (0..total as u8).collect();
        let mut blank_pos = total - 1;
        let mut prev_pos = usize::MAX;
        let steps = match self.grid_size {
            3 => 90,
            4 => 170,
            _ => 270,
        };

        for _ in 0..steps {
            let br = blank_pos / n;
            let bc = blank_pos % n;
            let mut neighbors = [0usize; 4];
            let mut count = 0usize;
            if br > 0 {
                neighbors[count] = (br - 1) * n + bc;
                count += 1;
            }
            if br + 1 < n {
                neighbors[count] = (br + 1) * n + bc;
                count += 1;
            }
            if bc > 0 {
                neighbors[count] = br * n + (bc - 1);
                count += 1;
            }
            if bc + 1 < n {
                neighbors[count] = br * n + (bc + 1);
                count += 1;
            }

            let mut choice = neighbors[self.rng.range_u32(0, count as u32) as usize];
            if choice == prev_pos && count > 1 {
                for &cand in &neighbors[..count] {
                    if cand != prev_pos {
                        choice = cand;
                        break;
                    }
                }
            }
            board.swap(blank_pos, choice);
            prev_pos = blank_pos;
            blank_pos = choice;
        }

        // Ensure shuffle never accidentally lands on the solved state.
        if Self::is_board_solved(&board) {
            board.swap(total - 1, total - 2);
            board.swap(total - 2, total - 2 - n);
        }

        self.board = board;
        self.moves = 0;
        self.elapsed_secs = 0.0;
        self.timer_accum = 0.0;
        self.solved = false;
        self.new_best = false;
        self.paused = false;
        self.anim = None;
    }

    fn ensure_decoded(&mut self) {
        if let Some((idx, _)) = &self.decoded
            && *idx == self.picture_idx
        {
            return;
        }
        if let Some(img) = decode_picture(self.picture_idx) {
            self.decoded = Some((self.picture_idx, img));
        } else if self.picture_idx == CUSTOM_PIC_IDX {
            self.picture_idx = 0;
            if let Some(img) = decode_picture(0) {
                self.decoded = Some((0, img));
            }
        }
    }

    /// Slides clicked tile (or an entire line of tiles toward the blank) and returns true if moved.
    pub fn slide_at_index(&mut self, tile_pos: usize) -> bool {
        if self.solved || self.paused {
            return false;
        }
        let n = self.grid_size as usize;
        if tile_pos >= n * n {
            return false;
        }
        let blank_val = self.blank_value();
        let blank_pos = self
            .board
            .iter()
            .position(|&v| v == blank_val)
            .unwrap_or(n * n - 1);
        if tile_pos == blank_pos {
            return false;
        }

        let tr = tile_pos / n;
        let tc = tile_pos % n;
        let br = blank_pos / n;
        let bc = blank_pos % n;

        let mut moved = Vec::new();
        let mut dx_cells = 0.0f32;
        let mut dy_cells = 0.0f32;

        if tr == br {
            let step: isize = if tc < bc { -1 } else { 1 };
            dx_cells = if tc < bc { 1.0 } else { -1.0 };
            let mut cur = blank_pos as isize;
            while cur != tile_pos as isize {
                let next = cur + step;
                let tile_id = self.board[next as usize];
                moved.push(tile_id);
                self.board.swap(cur as usize, next as usize);
                cur = next;
            }
        } else if tc == bc {
            let step: isize = if tr < br { -(n as isize) } else { n as isize };
            dy_cells = if tr < br { 1.0 } else { -1.0 };
            let mut cur = blank_pos as isize;
            while cur != tile_pos as isize {
                let next = cur + step;
                let tile_id = self.board[next as usize];
                moved.push(tile_id);
                self.board.swap(cur as usize, next as usize);
                cur = next;
            }
        } else {
            return false;
        }

        self.moves += 1;
        self.anim = Some(SlideAnim {
            moving_tiles: moved,
            dx_cells,
            dy_cells,
            elapsed: 0.0,
        });

        if Self::is_board_solved(&self.board) {
            self.finish_puzzle();
        }
        true
    }

    /// Slides a neighbor into the blank in the given `(dr, dc)` direction of tile travel.
    /// For example, pressing ArrowLeft moves the tile to the RIGHT of the blank left into the blank.
    fn slide_by_key(&mut self, dr_tile_move: isize, dc_tile_move: isize) -> bool {
        let n = self.grid_size as isize;
        let blank_val = self.blank_value();
        let blank_pos = self.board.iter().position(|&v| v == blank_val).unwrap_or(0) as isize;
        let br = blank_pos / n;
        let bc = blank_pos % n;
        let sr = br - dr_tile_move;
        let sc = bc - dc_tile_move;
        if sr < 0 || sr >= n || sc < 0 || sc >= n {
            return false;
        }
        self.slide_at_index((sr * n + sc) as usize)
    }

    fn finish_puzzle(&mut self) {
        self.solved = true;
        self.save_requested = true;
        let idx = Self::size_index(self.grid_size);
        let secs = self.elapsed_secs.round().max(1.0) as u32;
        if self.best_moves[idx] == 0 || self.moves < self.best_moves[idx] {
            self.best_moves[idx] = self.moves;
            self.new_best = true;
        }
        if self.best_secs[idx] == 0 || secs < self.best_secs[idx] {
            self.best_secs[idx] = secs;
        }
    }

    fn hit_test_controls(&self, x: f32, y: f32) -> Option<PuzzleHover> {
        // Board tiles
        if (GRID_X..=GRID_X + GRID_W).contains(&x) && (GRID_Y..=GRID_Y + GRID_W).contains(&y) {
            let n = usize::from(self.grid_size);
            let cell = (GRID_W - TILE_GAP * (n as f32 - 1.0)) / n as f32;
            let stride = cell + TILE_GAP;
            let rx = x - GRID_X;
            let ry = y - GRID_Y;
            let c = (rx / stride).floor() as usize;
            let r = (ry / stride).floor() as usize;
            if c < n && r < n {
                let in_x = rx - c as f32 * stride;
                let in_y = ry - r as f32 * stride;
                if in_x <= cell && in_y <= cell {
                    return Some(PuzzleHover::Tile(r * n + c));
                }
            }
            return None;
        }

        if !(CTRL_Y..=CTRL_Y + CTRL_H).contains(&y) {
            return None;
        }

        for (i, size) in [3u8, 4, 5].iter().enumerate() {
            let bx = BOARD_X + i as f32 * SIZE_BTN_STEP;
            if (bx..=bx + SIZE_BTN_W).contains(&x) {
                return Some(PuzzleHover::Size(*size));
            }
        }
        if (PIC_PILL_X..=PIC_PILL_X + 22.0).contains(&x) {
            return Some(PuzzleHover::PrevPic);
        }
        if (PIC_PILL_X + PIC_PILL_W - 22.0..=PIC_PILL_X + PIC_PILL_W).contains(&x) {
            return Some(PuzzleHover::NextPic);
        }
        if (BROWSE_X..=BROWSE_X + BROWSE_W).contains(&x) {
            return Some(PuzzleHover::Browse);
        }
        if (PEEK_X..=PEEK_X + PEEK_W).contains(&x) {
            return Some(PuzzleHover::Peek);
        }
        if (SHUFFLE_X..=SHUFFLE_X + SHUFFLE_W).contains(&x) {
            return Some(PuzzleHover::Shuffle);
        }
        None
    }

    fn is_peeking(&self) -> bool {
        self.peek_key || self.peek_mouse
    }

    #[cfg(debug_assertions)]
    pub fn debug_preset(&mut self, solved: bool, peek: bool, size: u8) {
        self.grid_size = size;
        self.shuffle_new();
        self.ensure_decoded();
        self.moves = 14;
        self.elapsed_secs = 42.0;
        self.peek_key = peek;
        if solved {
            let total = size * size;
            self.board = (0..total).collect();
            self.finish_puzzle();
        }
    }

    #[cfg(debug_assertions)]
    pub fn debug_set_drop_hover(&mut self, drop_hover: bool) {
        self.drop_hover = drop_hover;
    }

    #[cfg(debug_assertions)]
    pub fn debug_preset_custom(&mut self) {
        self.grid_size = 4;
        self.shuffle_new();
        self.picture_idx = CUSTOM_PIC_IDX;
        let w = 256u32;
        let mut pixels = vec![0u32; (w * w) as usize];
        for y in 0..w {
            for x in 0..w {
                let r = 25 + (x * 190) / w;
                let g = 140 + (y * 90) / w;
                let b = (195u32).saturating_sub((x * 110) / w);
                pixels[(y * w + x) as usize] = (r << 16) | (g << 8) | b;
            }
        }
        self.decoded = Some((
            CUSTOM_PIC_IDX,
            DecodedImage {
                width: w,
                height: w,
                pixels,
            },
        ));
        self.show_toast("Custom photo loaded");
    }
}

impl Game for PuzzleGame {
    #[cfg(debug_assertions)]
    fn id(&self) -> GameId {
        GameId::Puzzle
    }

    fn logical_size(&self) -> (u32, u32) {
        (PUZZLE_W, PUZZLE_H)
    }

    fn update(&mut self, dt: f32) {
        let clamped = dt.min(0.05);
        if let Some(anim) = &mut self.anim {
            anim.elapsed += clamped;
            if anim.elapsed >= SLIDE_ANIM_SECS {
                self.anim = None;
            }
        }
        if !self.paused && !self.solved && self.moves > 0 {
            self.elapsed_secs += clamped;
            self.timer_accum += clamped;
        }
        if let Some((_, rem)) = &mut self.toast {
            *rem -= clamped;
            if *rem <= 0.0 {
                self.toast = None;
            }
        }
    }

    fn render(&self, canvas: &mut Canvas, text: &mut TextRenderer) {
        let w = canvas.logical_width();
        let h = canvas.logical_height();
        canvas.fill_rect(0.0, TITLEBAR_H + 1.0, w, h - TITLEBAR_H - 1.0, theme::BG);

        // Outer board frame
        canvas.fill_rounded_rect(BOARD_X, BOARD_Y, BOARD_W, BOARD_W, 10.0, theme::SURFACE);
        canvas.stroke_rounded_rect_alpha(
            BOARD_X,
            BOARD_Y,
            BOARD_W,
            BOARD_W,
            10.0,
            1.0,
            theme::BORDER,
            220,
        );
        canvas.fill_rounded_rect(
            GRID_X - 1.0,
            GRID_Y - 1.0,
            GRID_W + 2.0,
            GRID_W + 2.0,
            7.0,
            0x0015_1518,
        );

        let img_opt = self
            .decoded
            .as_ref()
            .filter(|(idx, _)| *idx == self.picture_idx)
            .map(|(_, img)| img);
        let n = usize::from(self.grid_size);
        let cell = (GRID_W - TILE_GAP * (n as f32 - 1.0)) / n as f32;
        let stride = cell + TILE_GAP;
        let blank_val = self.blank_value();

        if self.is_peeking() || (self.solved && self.anim.is_none()) {
            // Render the complete seamless nature photo
            if let Some(img) = img_opt {
                canvas.blit_image_region(
                    GRID_X,
                    GRID_Y,
                    GRID_W,
                    GRID_W,
                    &img.pixels,
                    img.width,
                    img.height,
                    0.0,
                    0.0,
                    img.width as f32,
                    img.height as f32,
                    7.0,
                );
            }
        } else {
            let ease = if let Some(anim) = &self.anim {
                let t = (anim.elapsed / SLIDE_ANIM_SECS).clamp(0.0, 1.0);
                1.0 - (1.0 - t).powi(3)
            } else {
                1.0
            };

            for (pos, &tile_id) in self.board.iter().enumerate() {
                if tile_id == blank_val {
                    continue;
                }
                let r = pos / n;
                let c = pos % n;
                let mut dx = 0.0f32;
                let mut dy = 0.0f32;
                if let Some(anim) = &self.anim
                    && anim.moving_tiles.contains(&tile_id)
                {
                    dx = -anim.dx_cells * (1.0 - ease) * stride;
                    dy = -anim.dy_cells * (1.0 - ease) * stride;
                }

                let dst_x = GRID_X + c as f32 * stride + dx;
                let dst_y = GRID_Y + r as f32 * stride + dy;
                let tile_radius = if self.grid_size >= 5 { 4.0 } else { 5.5 };

                if let Some(img) = img_opt {
                    let src_r = usize::from(tile_id) / n;
                    let src_c = usize::from(tile_id) % n;
                    let sw = img.width as f32 / n as f32;
                    let sh = img.height as f32 / n as f32;
                    canvas.blit_image_region(
                        dst_x,
                        dst_y,
                        cell,
                        cell,
                        &img.pixels,
                        img.width,
                        img.height,
                        src_c as f32 * sw,
                        src_r as f32 * sh,
                        sw,
                        sh,
                        tile_radius,
                    );
                } else {
                    canvas.fill_rounded_rect(
                        dst_x,
                        dst_y,
                        cell,
                        cell,
                        tile_radius,
                        theme::SURFACE_ELEVATED,
                    );
                    let lbl = format!("{}", tile_id + 1);
                    text.draw_centered(
                        canvas,
                        &lbl,
                        dst_x + cell * 0.5,
                        dst_y + cell * 0.5,
                        16.0,
                        FontWeight::SemiBold,
                        theme::TEXT,
                        255,
                    );
                }

                // Subtle highlight on hovered movable tile
                if self.hover == Some(PuzzleHover::Tile(pos)) {
                    let blank_pos = self.board.iter().position(|&v| v == blank_val).unwrap_or(0);
                    if r == blank_pos / n || c == blank_pos % n {
                        canvas.stroke_rounded_rect_alpha(
                            dst_x,
                            dst_y,
                            cell,
                            cell,
                            tile_radius,
                            1.5,
                            0x00FF_FFFF,
                            95,
                        );
                    }
                }
            }
        }

        // Overlays on board (Drop hover, Peek pill, Paused, Solved)
        if self.drop_hover {
            canvas.fill_rounded_rect_alpha(
                BOARD_X,
                BOARD_Y,
                BOARD_W,
                BOARD_W,
                10.0,
                0x0010_141E,
                210,
            );
            canvas.stroke_rounded_rect_alpha(
                GRID_X + 6.0,
                GRID_Y + 6.0,
                GRID_W - 12.0,
                GRID_W - 12.0,
                8.0,
                2.0,
                theme::ACCENT,
                235,
            );
            text.draw_centered(
                canvas,
                "Drop image for Puzzle",
                BOARD_CX,
                BOARD_CY - 10.0,
                13.5,
                FontWeight::SemiBold,
                theme::ACCENT,
                255,
            );
            text.draw_centered(
                canvas,
                "JPG · PNG · WebP · BMP · GIF",
                BOARD_CX,
                BOARD_CY + 12.0,
                10.5,
                FontWeight::Regular,
                theme::TEXT_DIM,
                255,
            );
        } else if self.is_peeking() {
            canvas.fill_rounded_rect_alpha(
                BOARD_CX - 56.0,
                GRID_Y + 8.0,
                112.0,
                22.0,
                11.0,
                0x0016_161A,
                220,
            );
            text.draw_centered(
                canvas,
                "Preview (H)",
                BOARD_CX,
                GRID_Y + 19.0,
                11.0,
                FontWeight::SemiBold,
                theme::TEXT,
                255,
            );
        } else if self.paused {
            let pause_x = BOARD_CX - 92.0;
            let pause_y = BOARD_CY - 25.0;
            canvas.fill_rounded_rect_alpha(
                BOARD_X,
                BOARD_Y,
                BOARD_W,
                BOARD_W,
                10.0,
                0x0010_131C,
                175,
            );
            canvas.fill_rounded_rect_alpha(
                pause_x,
                pause_y,
                184.0,
                50.0,
                10.0,
                theme::SURFACE,
                244,
            );
            canvas.stroke_rounded_rect_alpha(
                pause_x,
                pause_y,
                184.0,
                50.0,
                10.0,
                1.0,
                theme::BORDER,
                220,
            );
            text.draw_centered(
                canvas,
                "Paused",
                BOARD_CX,
                pause_y + 17.0,
                13.0,
                FontWeight::SemiBold,
                theme::TEXT,
                255,
            );
            text.draw_centered(
                canvas,
                "Click or yellow button to resume",
                BOARD_CX,
                pause_y + 35.0,
                10.0,
                FontWeight::Regular,
                theme::TEXT_DIM,
                255,
            );
        } else if self.solved {
            let win_x = BOARD_CX - 132.0;
            let win_y = BOARD_CY - 44.0;
            canvas.fill_rounded_rect_alpha(win_x, win_y, 264.0, 88.0, 12.0, theme::BG, 238);
            canvas.stroke_rounded_rect_alpha(
                win_x,
                win_y,
                264.0,
                88.0,
                12.0,
                1.0,
                theme::BORDER,
                230,
            );
            let title = if self.new_best {
                "Solved · New Best!"
            } else {
                "Puzzle Solved!"
            };
            text.draw_centered(
                canvas,
                title,
                BOARD_CX,
                win_y + 22.0,
                14.5,
                FontWeight::SemiBold,
                if self.new_best {
                    theme::YELLOW
                } else {
                    theme::GREEN
                },
                255,
            );
            let secs = self.elapsed_secs.round() as u32;
            let summary = format!("{} moves  ·  {:02}:{:02}", self.moves, secs / 60, secs % 60);
            text.draw_centered(
                canvas,
                &summary,
                BOARD_CX,
                win_y + 45.0,
                12.0,
                FontWeight::Regular,
                theme::TEXT,
                255,
            );
            text.draw_centered(
                canvas,
                "Press Space or ↻ for next board",
                BOARD_CX,
                win_y + 68.0,
                10.5,
                FontWeight::Regular,
                theme::TEXT_DIM,
                255,
            );
        }

        if let Some((msg, rem)) = &self.toast {
            let alpha = if *rem < 0.4 {
                ((*rem / 0.4).clamp(0.0, 1.0) * 235.0) as u8
            } else {
                235
            };
            let pill_w = (msg.len() as f32 * 6.5 + 22.0).clamp(116.0, 220.0);
            let pill_x = BOARD_CX - pill_w * 0.5;
            let pill_y = GRID_Y + GRID_W - 30.0;
            canvas.fill_rounded_rect_alpha(pill_x, pill_y, pill_w, 22.0, 11.0, theme::BG, alpha);
            canvas.stroke_rounded_rect_alpha(
                pill_x,
                pill_y,
                pill_w,
                22.0,
                11.0,
                1.0,
                theme::ACCENT,
                alpha,
            );
            text.draw_centered(
                canvas,
                msg,
                BOARD_CX,
                pill_y + 11.0,
                10.5,
                FontWeight::SemiBold,
                theme::ACCENT,
                alpha,
            );
        }

        // Bottom control pills
        for (i, size) in [3u8, 4, 5].iter().enumerate() {
            let bx = BOARD_X + i as f32 * SIZE_BTN_STEP;
            let active = self.grid_size == *size;
            let hovered = self.hover == Some(PuzzleHover::Size(*size));
            let bg = if active {
                theme::ACCENT
            } else if hovered {
                theme::SURFACE_ELEVATED
            } else {
                theme::SURFACE
            };
            canvas.fill_rounded_rect(bx, CTRL_Y, SIZE_BTN_W, CTRL_H, 6.0, bg);
            if !active {
                canvas.stroke_rounded_rect_alpha(
                    bx,
                    CTRL_Y,
                    SIZE_BTN_W,
                    CTRL_H,
                    6.0,
                    1.0,
                    theme::BORDER,
                    180,
                );
            }
            let lbl = format!("{size}×{size}");
            text.draw_centered(
                canvas,
                &lbl,
                bx + SIZE_BTN_W * 0.5,
                CTRL_Y + CTRL_H * 0.5,
                10.0,
                if active {
                    FontWeight::SemiBold
                } else {
                    FontWeight::Regular
                },
                if active {
                    theme::ACCENT_FG
                } else {
                    theme::TEXT_DIM
                },
                255,
            );
        }

        // Picture selector pill: [◀  Label  ▶]
        canvas.fill_rounded_rect(PIC_PILL_X, CTRL_Y, PIC_PILL_W, CTRL_H, 6.0, theme::SURFACE);
        canvas.stroke_rounded_rect_alpha(
            PIC_PILL_X,
            CTRL_Y,
            PIC_PILL_W,
            CTRL_H,
            6.0,
            1.0,
            theme::BORDER,
            180,
        );
        if self.hover == Some(PuzzleHover::PrevPic) {
            canvas.fill_rounded_rect(
                PIC_PILL_X + 1.0,
                CTRL_Y + 1.0,
                21.0,
                CTRL_H - 2.0,
                5.0,
                theme::SURFACE_ELEVATED,
            );
        }
        if self.hover == Some(PuzzleHover::NextPic) {
            canvas.fill_rounded_rect(
                PIC_PILL_X + PIC_PILL_W - 22.0,
                CTRL_Y + 1.0,
                21.0,
                CTRL_H - 2.0,
                5.0,
                theme::SURFACE_ELEVATED,
            );
        }
        text.draw_centered(
            canvas,
            "◀",
            PIC_PILL_X + 11.0,
            CTRL_Y + CTRL_H * 0.5,
            9.5,
            FontWeight::Regular,
            theme::TEXT_DIM,
            255,
        );
        let pic_label = Self::picture_label(self.picture_idx);
        text.draw_centered(
            canvas,
            pic_label,
            PIC_PILL_X + PIC_PILL_W * 0.5,
            CTRL_Y + CTRL_H * 0.5,
            11.0,
            FontWeight::SemiBold,
            if self.picture_idx == CUSTOM_PIC_IDX {
                theme::ACCENT
            } else {
                theme::TEXT
            },
            255,
        );
        text.draw_centered(
            canvas,
            "▶",
            PIC_PILL_X + PIC_PILL_W - 11.0,
            CTRL_Y + CTRL_H * 0.5,
            9.5,
            FontWeight::Regular,
            theme::TEXT_DIM,
            255,
        );

        // Browse button [+Img]
        let browse_bg = if self.hover == Some(PuzzleHover::Browse) {
            theme::SURFACE_ELEVATED
        } else {
            theme::SURFACE
        };
        canvas.fill_rounded_rect(BROWSE_X, CTRL_Y, BROWSE_W, CTRL_H, 6.0, browse_bg);
        canvas.stroke_rounded_rect_alpha(
            BROWSE_X,
            CTRL_Y,
            BROWSE_W,
            CTRL_H,
            6.0,
            1.0,
            theme::BORDER,
            180,
        );
        text.draw_centered(
            canvas,
            "+Img",
            BROWSE_X + BROWSE_W * 0.5,
            CTRL_Y + CTRL_H * 0.5,
            10.0,
            FontWeight::SemiBold,
            theme::ACCENT,
            255,
        );

        // Peek button [H]
        let peek_bg = if self.is_peeking() {
            theme::ACCENT
        } else if self.hover == Some(PuzzleHover::Peek) {
            theme::SURFACE_ELEVATED
        } else {
            theme::SURFACE
        };
        canvas.fill_rounded_rect(PEEK_X, CTRL_Y, PEEK_W, CTRL_H, 6.0, peek_bg);
        if !self.is_peeking() {
            canvas.stroke_rounded_rect_alpha(
                PEEK_X,
                CTRL_Y,
                PEEK_W,
                CTRL_H,
                6.0,
                1.0,
                theme::BORDER,
                180,
            );
        }
        text.draw_centered(
            canvas,
            "H",
            PEEK_X + PEEK_W * 0.5,
            CTRL_Y + CTRL_H * 0.5,
            11.0,
            FontWeight::SemiBold,
            if self.is_peeking() {
                theme::ACCENT_FG
            } else {
                theme::TEXT_DIM
            },
            255,
        );

        // Shuffle button [↻]
        let shuf_bg = if self.hover == Some(PuzzleHover::Shuffle) {
            theme::SURFACE_ELEVATED
        } else {
            theme::SURFACE
        };
        canvas.fill_rounded_rect(SHUFFLE_X, CTRL_Y, SHUFFLE_W, CTRL_H, 6.0, shuf_bg);
        canvas.stroke_rounded_rect_alpha(
            SHUFFLE_X,
            CTRL_Y,
            SHUFFLE_W,
            CTRL_H,
            6.0,
            1.0,
            theme::BORDER,
            180,
        );
        text.draw_centered(
            canvas,
            "↻",
            SHUFFLE_X + SHUFFLE_W * 0.5,
            CTRL_Y + CTRL_H * 0.5,
            12.5,
            FontWeight::SemiBold,
            theme::TEXT_DIM,
            255,
        );
    }

    fn input(&mut self, event: InputEvent) -> InputResult {
        self.ensure_decoded();
        let mut res = InputResult::default();
        match event {
            InputEvent::KeyDown { key, repeat: false } => match &key {
                Key::Named(NamedKey::ArrowLeft) => {
                    self.slide_by_key(0, -1);
                }
                Key::Named(NamedKey::ArrowRight) => {
                    self.slide_by_key(0, 1);
                }
                Key::Named(NamedKey::ArrowUp) => {
                    self.slide_by_key(-1, 0);
                }
                Key::Named(NamedKey::ArrowDown) => {
                    self.slide_by_key(1, 0);
                }
                Key::Character(c) if c.eq_ignore_ascii_case("a") => {
                    self.slide_by_key(0, -1);
                }
                Key::Character(c) if c.eq_ignore_ascii_case("d") => {
                    self.slide_by_key(0, 1);
                }
                Key::Character(c) if c.eq_ignore_ascii_case("w") => {
                    self.slide_by_key(-1, 0);
                }
                Key::Character(c) if c.eq_ignore_ascii_case("s") => {
                    self.slide_by_key(1, 0);
                }
                Key::Character(c) if c.eq_ignore_ascii_case("h") => {
                    self.peek_key = true;
                }
                Key::Character(c) if c.eq_ignore_ascii_case("r") => {
                    self.shuffle_new();
                }
                Key::Named(NamedKey::Space) if self.solved => {
                    self.shuffle_new();
                }
                Key::Character(c) if c.eq_ignore_ascii_case("p") => {
                    self.paused = !self.paused;
                }
                _ => {}
            },
            InputEvent::KeyUp { key } => {
                if let Key::Character(c) = &key
                    && c.eq_ignore_ascii_case("h")
                {
                    self.peek_key = false;
                }
            }
            InputEvent::MouseMove { x, y } => {
                self.hover = self.hit_test_controls(x, y);
                res.pointer_cursor = self.hover.is_some();
            }
            InputEvent::MouseLeave => {
                self.hover = None;
                self.peek_mouse = false;
            }
            InputEvent::MouseDown { x, y } => {
                if self.paused && y > TITLEBAR_H && y < CTRL_Y {
                    self.paused = false;
                    return res;
                }
                match self.hit_test_controls(x, y) {
                    Some(PuzzleHover::Tile(pos)) => {
                        if self.solved {
                            self.shuffle_new();
                        } else {
                            self.slide_at_index(pos);
                        }
                    }
                    Some(PuzzleHover::Size(size)) => {
                        if self.grid_size != size {
                            self.grid_size = size;
                            self.shuffle_new();
                            res.request_save = true;
                        }
                    }
                    Some(PuzzleHover::PrevPic) => {
                        let count = Self::available_picture_count();
                        self.picture_idx = (self.picture_idx + count - 1) % count;
                        self.decoded = None;
                        self.ensure_decoded();
                        res.request_save = true;
                    }
                    Some(PuzzleHover::NextPic) => {
                        let count = Self::available_picture_count();
                        self.picture_idx = (self.picture_idx + 1) % count;
                        self.decoded = None;
                        self.ensure_decoded();
                        res.request_save = true;
                    }
                    Some(PuzzleHover::Browse) => {
                        res.request_pick_image = true;
                    }
                    Some(PuzzleHover::Peek) => {
                        self.peek_mouse = true;
                    }
                    Some(PuzzleHover::Shuffle) => {
                        self.shuffle_new();
                    }
                    None => {}
                }
            }
            InputEvent::MouseUp => {
                self.peek_mouse = false;
            }
            _ => {}
        }
        res
    }

    fn animation_mode(&self) -> AnimationMode {
        if self.anim.is_some() {
            AnimationMode::Active
        } else if self.toast.is_some() {
            AnimationMode::Slow(Duration::from_millis(120))
        } else if !self.paused && !self.solved && self.moves > 0 {
            AnimationMode::Slow(Duration::from_millis(500))
        } else {
            AnimationMode::None
        }
    }

    fn pause(&mut self) {
        self.paused = true;
        self.peek_key = false;
        self.peek_mouse = false;
    }

    fn resume(&mut self) {
        self.paused = false;
    }

    fn is_paused(&self) -> bool {
        self.paused
    }

    fn on_activate(&mut self) {
        self.ensure_decoded();
    }

    fn on_deactivate(&mut self) {
        // Release decoded 320x320 RGB buffer (~410 KB) when hidden or on another tab.
        self.decoded = None;
        self.peek_key = false;
        self.peek_mouse = false;
    }

    fn take_save_requested(&mut self) -> bool {
        std::mem::take(&mut self.save_requested)
    }

    fn header(&self) -> Header {
        let secs = self.elapsed_secs.floor() as u32;
        let idx = Self::size_index(self.grid_size);
        let best_m = self.best_moves[idx];
        Header {
            primary: format!("{}m {:02}:{:02}", self.moves, secs / 60, secs % 60),
            secondary: if best_m > 0 {
                format!("B:{best_m}m")
            } else {
                String::new()
            },
        }
    }

    fn save(&self, w: &mut Writer) {
        w.write_u8(self.grid_size);
        w.write_u8(self.picture_idx as u8);
        w.write_u32(self.moves);
        w.write_f32(self.elapsed_secs);
        w.write_bool(self.solved);
        w.write_bool(self.new_best);
        for m in self.best_moves {
            w.write_u32(m);
        }
        for s in self.best_secs {
            w.write_u32(s);
        }
        w.write_bytes(&self.board);
    }

    fn load(&mut self, r: &mut Reader<'_>) -> Result<(), SaveError> {
        let grid_size = r.read_u8()?;
        if !(3..=5).contains(&grid_size) {
            return Err(SaveError::InvalidData);
        }
        let mut pic = r.read_u8()? as usize;
        if pic > CUSTOM_PIC_IDX {
            return Err(SaveError::InvalidData);
        }
        if pic == CUSTOM_PIC_IDX && !Self::has_custom_image() {
            pic = 0;
        }
        let moves = r.read_u32()?;
        let elapsed_secs = r.read_f32()?.max(0.0);
        let solved = r.read_bool()?;
        let new_best = r.read_bool()?;
        let mut best_moves = [0u32; 3];
        let mut best_secs = [0u32; 3];
        for item in &mut best_moves {
            *item = r.read_u32()?;
        }
        for item in &mut best_secs {
            *item = r.read_u32()?;
        }
        let expected_len = usize::from(grid_size) * usize::from(grid_size);
        let board = r.read_bytes(25)?.to_vec();
        if board.len() != expected_len
            || !is_valid_permutation(&board)
            || !is_solvable(grid_size, &board)
        {
            return Err(SaveError::InvalidData);
        }

        self.grid_size = grid_size;
        self.picture_idx = pic;
        self.moves = moves;
        self.elapsed_secs = elapsed_secs;
        self.solved = solved;
        self.new_best = new_best;
        self.best_moves = best_moves;
        self.best_secs = best_secs;
        self.board = board;
        self.decoded = None;
        self.paused = false;
        self.anim = None;
        Ok(())
    }
}

fn decode_picture(idx: usize) -> Option<DecodedImage> {
    let owned: Vec<u8>;
    let bytes: &[u8] = if idx == CUSTOM_PIC_IDX {
        let path = save::custom_puzzle_path()?;
        owned = std::fs::read(path).ok()?;
        &owned
    } else {
        PICTURES.get(idx)?.1
    };
    let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), opts);
    let rgb = decoder.decode().ok()?;
    let info = decoder.info()?;
    let w = u32::from(info.width);
    let h = u32::from(info.height);
    let count = (w * h) as usize;
    if rgb.len() < count * 3 {
        return None;
    }
    let mut pixels = Vec::with_capacity(count);
    for chunk in rgb.as_chunks::<3>().0.iter().take(count) {
        let p = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        pixels.push(p);
    }
    Some(DecodedImage {
        width: w,
        height: h,
        pixels,
    })
}

fn is_valid_permutation(board: &[u8]) -> bool {
    let mut seen = vec![false; board.len()];
    for &v in board {
        let idx = usize::from(v);
        if idx >= board.len() || seen[idx] {
            return false;
        }
        seen[idx] = true;
    }
    true
}

pub fn is_solvable(grid_size: u8, board: &[u8]) -> bool {
    let n = usize::from(grid_size);
    if board.len() != n * n {
        return false;
    }
    let blank = (n * n - 1) as u8;
    let mut inversions = 0usize;
    for i in 0..board.len() {
        if board[i] == blank {
            continue;
        }
        for j in (i + 1)..board.len() {
            if board[j] != blank && board[i] > board[j] {
                inversions += 1;
            }
        }
    }
    if n.is_multiple_of(2) {
        let blank_pos = board.iter().position(|&v| v == blank).unwrap_or(0);
        let blank_row_from_bottom = n - (blank_pos / n);
        !(inversions + blank_row_from_bottom).is_multiple_of(2)
    } else {
        inversions.is_multiple_of(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_embedded_jpegs_decode_cleanly() {
        for idx in 0..PICTURES.len() {
            let img = decode_picture(idx).expect("decode embedded nature JPEG");
            assert_eq!(img.width, 320);
            assert_eq!(img.height, 320);
            assert_eq!(img.pixels.len(), 320 * 320);
        }
    }

    #[test]
    fn shuffles_are_always_solvable_and_never_solved() {
        let mut g = PuzzleGame::new();
        for size in [3u8, 4, 5] {
            g.grid_size = size;
            for _ in 0..50 {
                g.shuffle_new();
                assert!(is_valid_permutation(&g.board));
                assert!(
                    is_solvable(size, &g.board),
                    "unsolvable {size}x{size} board"
                );
                assert!(
                    !PuzzleGame::is_board_solved(&g.board),
                    "pre-solved {size}x{size} board"
                );
            }
        }
    }

    #[test]
    fn adjacent_and_multi_tile_slide_and_invalid_click() {
        let mut g = PuzzleGame::new();
        g.grid_size = 4;
        // Start from solved board: blank is at index 15 (row 3, col 3)
        g.board = (0..16).collect();
        g.moves = 0;
        g.solved = false;

        // Invalid diagonal tile (row 2, col 2 = index 10)
        assert!(!g.slide_at_index(10));
        assert_eq!(g.moves, 0);

        // Multi-tile slide in row 3: click col 0 (index 12) -> shifts [12, 13, 14, 15]
        assert!(g.slide_at_index(12));
        assert_eq!(g.moves, 1);
        assert_eq!(&g.board[12..16], &[15, 12, 13, 14]);

        // Adjacent slide in col 0: click row 2, col 0 (index 8) -> shifts 8 down into 12
        assert!(g.slide_at_index(8));
        assert_eq!(g.moves, 2);
        assert_eq!(g.board[8], 15);
        assert_eq!(g.board[12], 8);
    }

    #[test]
    fn solving_updates_state_and_best_record() {
        let mut g = PuzzleGame::new();
        g.grid_size = 3;
        g.board = vec![0, 1, 2, 3, 4, 5, 6, 8, 7]; // 1 move from solved!
        g.moves = 0;
        g.elapsed_secs = 9.4;
        g.solved = false;

        assert!(g.slide_at_index(8));
        assert!(g.solved);
        assert_eq!(g.moves, 1);
        assert_eq!(g.best_moves[0], 1);
        assert_eq!(g.best_secs[0], 9);
    }

    #[test]
    fn activate_decodes_and_deactivate_releases_image() {
        let mut g = PuzzleGame::new();
        assert!(g.decoded.is_none());
        g.on_activate();
        assert!(g.decoded.is_some());
        g.on_deactivate();
        assert!(g.decoded.is_none());
    }
}
