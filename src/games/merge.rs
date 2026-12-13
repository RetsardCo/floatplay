use winit::keyboard::{Key, NamedKey};

#[cfg(debug_assertions)]
use crate::games::GameId;
use crate::games::{AnimationMode, Game, Header, InputEvent, InputResult};
use crate::gfx::canvas::Canvas;
use crate::gfx::text::{FontWeight, TextRenderer};
use crate::rng::Rng;
use crate::save::{Reader, SaveError, Writer};
use crate::ui::chrome::TITLEBAR_H;
use crate::ui::theme;

pub const MERGE_W: u32 = 376;
pub const MERGE_H: u32 = 436;

const BOARD_X: f32 = 16.0;
const BOARD_Y: f32 = 84.0;
const BOARD_W: f32 = 344.0;
const BOARD_CX: f32 = BOARD_X + BOARD_W * 0.5;
const BOARD_CY: f32 = BOARD_Y + BOARD_W * 0.5;
const BOARD_PAD: f32 = 8.0;
const CELL_GAP: f32 = 8.0;
const CELL_SIZE: f32 = 76.0; // 8 + 4*76 + 3*8 + 8 = 344

const HUD_Y: f32 = 41.0;
const HUD_H: f32 = 34.0;
const SCORE_X: f32 = 148.0;
const CARD_W: f32 = 70.0;
const BEST_X: f32 = 224.0;
const UNDO_X: f32 = 300.0;
const NEW_X: f32 = 332.0;
const HUD_BTN_W: f32 = 28.0;

const BANNER_X: f32 = BOARD_CX - 124.0;
const BANNER_Y: f32 = BOARD_CY - 49.0;
const BANNER_W: f32 = 248.0;
const BANNER_H: f32 = 98.0;
const BANNER_BTN_Y: f32 = BANNER_Y + 52.0;
const BANNER_BTN_W: f32 = 104.0;
const BANNER_BTN_H: f32 = 28.0;
const BANNER_LEFT_X: f32 = BOARD_CX - 110.0;
const BANNER_RIGHT_X: f32 = BOARD_CX + 6.0;
const BANNER_SINGLE_X: f32 = BOARD_CX - BANNER_BTN_W * 0.5;

const ANIM_SECS: f32 = 0.12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy)]
struct TileMove {
    from: usize,
    to: usize,
    val: u32,
}

struct MoveAnim {
    moves: Vec<TileMove>,
    merged_cells: Vec<(usize, u32)>,
    spawned: Option<(usize, u32)>,
    elapsed: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MergeHover {
    Undo,
    NewGame,
    BannerKeepGoing,
    BannerNewGame,
}

pub struct MergeGame {
    board: [u32; 16],
    score: u32,
    best: u32,
    undo_state: Option<([u32; 16], u32)>,
    won_banner: bool,
    won_acknowledged: bool,
    game_over: bool,
    paused: bool,
    anim: Option<MoveAnim>,
    drag_start: Option<(f32, f32)>,
    hover: Option<MergeHover>,
    rng: Rng,
    save_requested: bool,
}

impl MergeGame {
    pub fn new() -> Self {
        let mut g = Self {
            board: [0; 16],
            score: 0,
            best: 0,
            undo_state: None,
            won_banner: false,
            won_acknowledged: false,
            game_over: false,
            paused: false,
            anim: None,
            drag_start: None,
            hover: None,
            rng: Rng::from_time(),
            save_requested: false,
        };
        g.new_game();
        g
    }

    pub fn new_game(&mut self) {
        self.board = [0; 16];
        self.score = 0;
        self.undo_state = None;
        self.won_banner = false;
        self.won_acknowledged = false;
        self.game_over = false;
        self.paused = false;
        self.anim = None;
        self.spawn_tile();
        self.spawn_tile();
    }

    #[cfg(test)]
    pub fn board(&self) -> &[u32; 16] {
        &self.board
    }

    #[cfg(test)]
    pub fn score(&self) -> u32 {
        self.score
    }

    #[cfg(test)]
    pub fn is_won_banner(&self) -> bool {
        self.won_banner
    }

    fn spawn_tile(&mut self) -> Option<(usize, u32)> {
        let mut empty = [0usize; 16];
        let mut count = 0usize;
        for (i, &v) in self.board.iter().enumerate() {
            if v == 0 {
                empty[count] = i;
                count += 1;
            }
        }
        if count == 0 {
            return None;
        }
        let pos = empty[self.rng.range_u32(0, count as u32) as usize];
        let val = if self.rng.range_u32(0, 10) == 0 { 4 } else { 2 };
        self.board[pos] = val;
        Some((pos, val))
    }

    pub fn make_move(&mut self, dir: Dir) -> bool {
        if self.paused || self.game_over || self.won_banner {
            return false;
        }
        let prev_board = self.board;
        let prev_score = self.score;

        let (next_board, gained, moves, merged_cells) = slide_board(&self.board, dir);
        if next_board == self.board {
            return false;
        }

        self.undo_state = Some((prev_board, prev_score));
        self.board = next_board;
        self.score += gained;
        if self.score > self.best {
            self.best = self.score;
        }

        let spawned = self.spawn_tile();
        self.anim = Some(MoveAnim {
            moves,
            merged_cells,
            spawned,
            elapsed: 0.0,
        });

        if !self.won_acknowledged && self.board.contains(&2048) {
            self.won_banner = true;
            self.save_requested = true;
        }
        if !has_moves(&self.board) {
            self.game_over = true;
            self.save_requested = true;
        }
        true
    }

    pub fn undo(&mut self) -> bool {
        if self.paused {
            return false;
        }
        let Some((prev_board, prev_score)) = self.undo_state.take() else {
            return false;
        };
        self.board = prev_board;
        self.score = prev_score;
        self.game_over = false;
        self.won_banner = false;
        self.anim = None;
        true
    }

    fn keep_going(&mut self) {
        self.won_banner = false;
        self.won_acknowledged = true;
    }

    fn cell_rect(idx: usize) -> (f32, f32) {
        let r = idx / 4;
        let c = idx % 4;
        let x = BOARD_X + BOARD_PAD + c as f32 * (CELL_SIZE + CELL_GAP);
        let y = BOARD_Y + BOARD_PAD + r as f32 * (CELL_SIZE + CELL_GAP);
        (x, y)
    }

    fn hit_test_ui(&self, x: f32, y: f32) -> Option<MergeHover> {
        if (self.won_banner || self.game_over)
            && (BANNER_BTN_Y..=BANNER_BTN_Y + BANNER_BTN_H).contains(&y)
        {
            if (BANNER_LEFT_X..=BANNER_LEFT_X + BANNER_BTN_W).contains(&x) {
                return Some(MergeHover::BannerKeepGoing);
            }
            if (BANNER_RIGHT_X..=BANNER_RIGHT_X + BANNER_BTN_W).contains(&x) {
                return Some(MergeHover::BannerNewGame);
            }
        }
        if (HUD_Y..=HUD_Y + HUD_H).contains(&y) {
            if (UNDO_X..=UNDO_X + HUD_BTN_W).contains(&x) && self.undo_state.is_some() {
                return Some(MergeHover::Undo);
            }
            if (NEW_X..=NEW_X + HUD_BTN_W).contains(&x) {
                return Some(MergeHover::NewGame);
            }
        }
        None
    }

    fn draw_tile(
        canvas: &mut Canvas,
        text: &mut TextRenderer,
        x: f32,
        y: f32,
        size: f32,
        val: u32,
    ) {
        let (bg, fg) = tile_colors(val);
        canvas.fill_rounded_rect(x, y, size, size, 7.0, bg);
        let label = val.to_string();
        let base_pt = match label.len() {
            1 | 2 => 23.0,
            3 => 19.0,
            4 => 15.5,
            _ => 12.5,
        };
        let scaled_pt = base_pt * (size / CELL_SIZE);
        text.draw_centered(
            canvas,
            &label,
            x + size * 0.5,
            y + size * 0.5,
            scaled_pt,
            FontWeight::SemiBold,
            fg,
            255,
        );
    }

    #[cfg(debug_assertions)]
    pub fn debug_preset(&mut self, won_banner: bool, game_over: bool) {
        self.new_game();
        self.best = 4820;
        if won_banner {
            self.board = [
                2, 4, 8, 16, //
                32, 64, 128, 256, //
                512, 1024, 2048, 4, //
                2, 16, 32, 8, //
            ];
            self.score = 20480;
            self.best = 20480;
            self.won_banner = true;
            self.game_over = false;
        } else if game_over {
            self.board = [
                2, 4, 8, 16, //
                16, 8, 4, 2, //
                2, 4, 8, 16, //
                32, 64, 128, 256, //
            ];
            self.score = 3420;
            self.game_over = true;
            self.won_banner = false;
            self.undo_state = Some((self.board, 3400));
        } else {
            self.board = [
                2, 4, 16, 64, //
                8, 32, 128, 512, //
                4, 16, 256, 1024, //
                0, 2, 8, 4, //
            ];
            self.score = 4820;
            self.undo_state = Some((self.board, 4804));
        }
    }
}

impl Game for MergeGame {
    #[cfg(debug_assertions)]
    fn id(&self) -> GameId {
        GameId::Merge
    }

    fn logical_size(&self) -> (u32, u32) {
        (MERGE_W, MERGE_H)
    }

    fn update(&mut self, dt: f32) {
        if let Some(anim) = &mut self.anim {
            anim.elapsed += dt.min(0.05);
            if anim.elapsed >= ANIM_SECS {
                self.anim = None;
            }
        }
    }

    fn render(&self, canvas: &mut Canvas, text: &mut TextRenderer) {
        let w = canvas.logical_width();
        let h = canvas.logical_height();
        canvas.fill_rect(0.0, TITLEBAR_H + 1.0, w, h - TITLEBAR_H - 1.0, theme::BG);

        // HUD header row (y = 40..76)
        text.draw(
            canvas,
            "2048",
            BOARD_X,
            HUD_Y - 1.0,
            21.0,
            FontWeight::SemiBold,
            theme::TEXT,
            255,
        );
        text.draw(
            canvas,
            "Brain Merge",
            BOARD_X + 1.0,
            HUD_Y + 23.0,
            9.5,
            FontWeight::Regular,
            theme::MUTED,
            255,
        );

        // SCORE card
        canvas.fill_rounded_rect(SCORE_X, HUD_Y, CARD_W, HUD_H, 7.0, theme::SURFACE);
        canvas.stroke_rounded_rect_alpha(
            SCORE_X,
            HUD_Y,
            CARD_W,
            HUD_H,
            7.0,
            1.0,
            theme::BORDER,
            160,
        );
        text.draw_centered(
            canvas,
            "SCORE",
            SCORE_X + CARD_W * 0.5,
            HUD_Y + 9.0,
            8.5,
            FontWeight::SemiBold,
            theme::MUTED,
            255,
        );
        text.draw_centered(
            canvas,
            &self.score.to_string(),
            SCORE_X + CARD_W * 0.5,
            HUD_Y + 23.0,
            12.5,
            FontWeight::SemiBold,
            theme::TEXT,
            255,
        );

        // BEST card
        canvas.fill_rounded_rect(BEST_X, HUD_Y, CARD_W, HUD_H, 7.0, theme::SURFACE);
        canvas.stroke_rounded_rect_alpha(
            BEST_X,
            HUD_Y,
            CARD_W,
            HUD_H,
            7.0,
            1.0,
            theme::BORDER,
            160,
        );
        text.draw_centered(
            canvas,
            "BEST",
            BEST_X + CARD_W * 0.5,
            HUD_Y + 9.0,
            8.5,
            FontWeight::SemiBold,
            theme::MUTED,
            255,
        );
        text.draw_centered(
            canvas,
            &self.best.to_string(),
            BEST_X + CARD_W * 0.5,
            HUD_Y + 23.0,
            12.5,
            FontWeight::SemiBold,
            theme::TEXT,
            255,
        );

        // Undo button
        let can_undo = self.undo_state.is_some();
        let undo_bg = if self.hover == Some(MergeHover::Undo) && can_undo {
            theme::SURFACE_ELEVATED
        } else {
            theme::SURFACE
        };
        canvas.fill_rounded_rect(UNDO_X, HUD_Y, HUD_BTN_W, HUD_H, 7.0, undo_bg);
        canvas.stroke_rounded_rect_alpha(
            UNDO_X,
            HUD_Y,
            HUD_BTN_W,
            HUD_H,
            7.0,
            1.0,
            theme::BORDER,
            160,
        );
        text.draw_centered(
            canvas,
            "↺",
            UNDO_X + HUD_BTN_W * 0.5,
            HUD_Y + HUD_H * 0.5,
            13.0,
            FontWeight::SemiBold,
            if can_undo { theme::TEXT } else { theme::MUTED },
            if can_undo { 255 } else { 110 },
        );

        // New game button
        let new_bg = if self.hover == Some(MergeHover::NewGame) {
            theme::SURFACE_ELEVATED
        } else {
            theme::SURFACE
        };
        canvas.fill_rounded_rect(NEW_X, HUD_Y, HUD_BTN_W, HUD_H, 7.0, new_bg);
        canvas.stroke_rounded_rect_alpha(
            NEW_X,
            HUD_Y,
            HUD_BTN_W,
            HUD_H,
            7.0,
            1.0,
            theme::BORDER,
            160,
        );
        text.draw_centered(
            canvas,
            "↻",
            NEW_X + HUD_BTN_W * 0.5,
            HUD_Y + HUD_H * 0.5,
            13.0,
            FontWeight::SemiBold,
            theme::TEXT_DIM,
            255,
        );

        // Board container
        canvas.fill_rounded_rect(BOARD_X, BOARD_Y, BOARD_W, BOARD_W, 10.0, 0x001B_1F2B);
        canvas.stroke_rounded_rect_alpha(
            BOARD_X,
            BOARD_Y,
            BOARD_W,
            BOARD_W,
            10.0,
            1.0,
            theme::BORDER,
            200,
        );

        // Empty cell slots
        for idx in 0..16 {
            let (cx, cy) = Self::cell_rect(idx);
            canvas.fill_rounded_rect(cx, cy, CELL_SIZE, CELL_SIZE, 7.0, 0x0025_2B3B);
        }

        // Tiles
        if let Some(anim) = &self.anim {
            let t = (anim.elapsed / ANIM_SECS).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t).powi(3);

            // Sliding tiles
            for mv in &anim.moves {
                let (x0, y0) = Self::cell_rect(mv.from);
                let (x1, y1) = Self::cell_rect(mv.to);
                let x = x0 + (x1 - x0) * ease;
                let y = y0 + (y1 - y0) * ease;
                Self::draw_tile(canvas, text, x, y, CELL_SIZE, mv.val);
            }

            // Merge pop
            if t >= 0.55 {
                let pop_t = (t - 0.55) / 0.45;
                let scale = 1.0 + 0.12 * (pop_t * std::f32::consts::PI).sin();
                let sz = CELL_SIZE * scale;
                let off = (sz - CELL_SIZE) * 0.5;
                for &(idx, val) in &anim.merged_cells {
                    let (cx, cy) = Self::cell_rect(idx);
                    Self::draw_tile(canvas, text, cx - off, cy - off, sz, val);
                }
            }

            // Spawn pop
            if let Some((idx, val)) = anim.spawned {
                let scale = 0.35 + 0.65 * ease;
                let sz = CELL_SIZE * scale;
                let off = (CELL_SIZE - sz) * 0.5;
                let (cx, cy) = Self::cell_rect(idx);
                Self::draw_tile(canvas, text, cx + off, cy + off, sz, val);
            }
        } else {
            for (idx, &val) in self.board.iter().enumerate() {
                if val > 0 {
                    let (cx, cy) = Self::cell_rect(idx);
                    Self::draw_tile(canvas, text, cx, cy, CELL_SIZE, val);
                }
            }
        }

        // Overlays (Paused / 2048 Banner / Game Over)
        if self.paused {
            let pause_w = 184.0;
            let pause_h = 50.0;
            let pause_x = BOARD_CX - pause_w * 0.5;
            let pause_y = BOARD_CY - pause_h * 0.5;
            canvas.fill_rounded_rect_alpha(
                BOARD_X,
                BOARD_Y,
                BOARD_W,
                BOARD_W,
                10.0,
                0x0010_1014,
                175,
            );
            canvas.fill_rounded_rect_alpha(
                pause_x,
                pause_y,
                pause_w,
                pause_h,
                10.0,
                0x0024_2428,
                240,
            );
            canvas.stroke_rounded_rect_alpha(
                pause_x,
                pause_y,
                pause_w,
                pause_h,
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
                "Press any key or click to resume",
                BOARD_CX,
                pause_y + 35.0,
                10.0,
                FontWeight::Regular,
                theme::TEXT_DIM,
                255,
            );
        } else if self.won_banner || self.game_over {
            canvas.fill_rounded_rect_alpha(
                BOARD_X,
                BOARD_Y,
                BOARD_W,
                BOARD_W,
                10.0,
                0x0012_1216,
                195,
            );
            canvas.fill_rounded_rect_alpha(
                BANNER_X,
                BANNER_Y,
                BANNER_W,
                BANNER_H,
                12.0,
                0x0022_2227,
                252,
            );
            canvas.stroke_rounded_rect_alpha(
                BANNER_X,
                BANNER_Y,
                BANNER_W,
                BANNER_H,
                12.0,
                1.0,
                theme::BORDER,
                230,
            );

            let (title, title_col, left_label) = if self.won_banner {
                ("You reached 2048!", theme::GREEN, "Keep going")
            } else {
                (
                    "No more moves",
                    theme::TEXT,
                    if can_undo { "Undo" } else { "Close" },
                )
            };
            text.draw_centered(
                canvas,
                title,
                BOARD_CX,
                BANNER_Y + 20.0,
                14.5,
                FontWeight::SemiBold,
                title_col,
                255,
            );
            let sub = format!("Score {}  ·  Best {}", self.score, self.best);
            text.draw_centered(
                canvas,
                &sub,
                BOARD_CX,
                BANNER_Y + 38.0,
                11.0,
                FontWeight::Regular,
                theme::TEXT_DIM,
                255,
            );

            // Left action button
            if self.won_banner || can_undo {
                let l_bg = if self.hover == Some(MergeHover::BannerKeepGoing) {
                    theme::SURFACE_ELEVATED
                } else {
                    theme::SURFACE
                };
                canvas.fill_rounded_rect(
                    BANNER_LEFT_X,
                    BANNER_BTN_Y,
                    BANNER_BTN_W,
                    BANNER_BTN_H,
                    7.0,
                    l_bg,
                );
                canvas.stroke_rounded_rect_alpha(
                    BANNER_LEFT_X,
                    BANNER_BTN_Y,
                    BANNER_BTN_W,
                    BANNER_BTN_H,
                    7.0,
                    1.0,
                    theme::BORDER,
                    200,
                );
                text.draw_centered(
                    canvas,
                    left_label,
                    BANNER_LEFT_X + BANNER_BTN_W * 0.5,
                    BANNER_BTN_Y + BANNER_BTN_H * 0.5,
                    11.0,
                    FontWeight::SemiBold,
                    theme::TEXT,
                    255,
                );

                let r_bg = if self.hover == Some(MergeHover::BannerNewGame) {
                    theme::ACCENT_HOVER
                } else {
                    theme::ACCENT
                };
                canvas.fill_rounded_rect(
                    BANNER_RIGHT_X,
                    BANNER_BTN_Y,
                    BANNER_BTN_W,
                    BANNER_BTN_H,
                    7.0,
                    r_bg,
                );
                text.draw_centered(
                    canvas,
                    "New game",
                    BANNER_RIGHT_X + BANNER_BTN_W * 0.5,
                    BANNER_BTN_Y + BANNER_BTN_H * 0.5,
                    11.0,
                    FontWeight::SemiBold,
                    theme::ACCENT_FG,
                    255,
                );
            } else {
                let r_bg = if self.hover == Some(MergeHover::BannerNewGame) {
                    theme::ACCENT_HOVER
                } else {
                    theme::ACCENT
                };
                canvas.fill_rounded_rect(
                    BANNER_SINGLE_X,
                    BANNER_BTN_Y,
                    BANNER_BTN_W,
                    BANNER_BTN_H,
                    7.0,
                    r_bg,
                );
                text.draw_centered(
                    canvas,
                    "Try again",
                    BANNER_SINGLE_X + BANNER_BTN_W * 0.5,
                    BANNER_BTN_Y + BANNER_BTN_H * 0.5,
                    11.0,
                    FontWeight::SemiBold,
                    theme::ACCENT_FG,
                    255,
                );
            }
        }
    }

    fn input(&mut self, event: InputEvent) -> InputResult {
        let mut res = InputResult::default();
        match event {
            InputEvent::KeyDown { key, repeat: false } => {
                if self.paused {
                    self.paused = false;
                    return res;
                }
                match &key {
                    Key::Named(NamedKey::ArrowLeft) => {
                        self.make_move(Dir::Left);
                    }
                    Key::Named(NamedKey::ArrowRight) => {
                        self.make_move(Dir::Right);
                    }
                    Key::Named(NamedKey::ArrowUp) => {
                        self.make_move(Dir::Up);
                    }
                    Key::Named(NamedKey::ArrowDown) => {
                        self.make_move(Dir::Down);
                    }
                    Key::Character(c) if c.eq_ignore_ascii_case("a") => {
                        self.make_move(Dir::Left);
                    }
                    Key::Character(c) if c.eq_ignore_ascii_case("d") => {
                        self.make_move(Dir::Right);
                    }
                    Key::Character(c) if c.eq_ignore_ascii_case("w") => {
                        self.make_move(Dir::Up);
                    }
                    Key::Character(c) if c.eq_ignore_ascii_case("s") => {
                        self.make_move(Dir::Down);
                    }
                    Key::Character(c) if c.eq_ignore_ascii_case("z") => {
                        self.undo();
                    }
                    Key::Character(c) if c.eq_ignore_ascii_case("r") => {
                        self.new_game();
                        res.request_save = true;
                    }
                    Key::Named(NamedKey::Space | NamedKey::Enter) if self.won_banner => {
                        self.keep_going();
                    }
                    Key::Named(NamedKey::Space | NamedKey::Enter) if self.game_over => {
                        self.new_game();
                        res.request_save = true;
                    }
                    Key::Character(c) if c.eq_ignore_ascii_case("p") => {
                        self.paused = !self.paused;
                    }
                    _ => {}
                }
            }
            InputEvent::MouseMove { x, y } => {
                self.hover = self.hit_test_ui(x, y);
                res.pointer_cursor = self.hover.is_some();
                if let Some((sx, sy)) = self.drag_start {
                    let dx = x - sx;
                    let dy = y - sy;
                    if dx.abs().max(dy.abs()) >= 24.0 {
                        let dir = if dx.abs() > dy.abs() {
                            if dx > 0.0 { Dir::Right } else { Dir::Left }
                        } else if dy > 0.0 {
                            Dir::Down
                        } else {
                            Dir::Up
                        };
                        self.drag_start = None;
                        self.make_move(dir);
                    }
                }
            }
            InputEvent::MouseLeave => {
                self.hover = None;
                self.drag_start = None;
            }
            InputEvent::MouseDown { x, y } => {
                if self.paused && y > TITLEBAR_H {
                    self.paused = false;
                    return res;
                }
                if self.won_banner || self.game_over {
                    let can_undo = self.undo_state.is_some();
                    if self.game_over
                        && !can_undo
                        && (BANNER_BTN_Y..=BANNER_BTN_Y + BANNER_BTN_H).contains(&y)
                        && (BANNER_SINGLE_X..=BANNER_SINGLE_X + BANNER_BTN_W).contains(&x)
                    {
                        self.new_game();
                        res.request_save = true;
                        return res;
                    }
                    match self.hit_test_ui(x, y) {
                        Some(MergeHover::BannerKeepGoing) => {
                            if self.won_banner {
                                self.keep_going();
                            } else if can_undo {
                                self.undo();
                            }
                            return res;
                        }
                        Some(MergeHover::BannerNewGame) => {
                            self.new_game();
                            res.request_save = true;
                            return res;
                        }
                        _ => {}
                    }
                }
                match self.hit_test_ui(x, y) {
                    Some(MergeHover::Undo) => {
                        self.undo();
                    }
                    Some(MergeHover::NewGame) => {
                        self.new_game();
                        res.request_save = true;
                    }
                    _ if (BOARD_X..=BOARD_X + BOARD_W).contains(&x)
                        && (BOARD_Y..=BOARD_Y + BOARD_W).contains(&y) =>
                    {
                        self.drag_start = Some((x, y));
                    }
                    _ => {}
                }
            }
            InputEvent::MouseUp => {
                self.drag_start = None;
            }
            _ => {}
        }
        res
    }

    fn animation_mode(&self) -> AnimationMode {
        if self.anim.is_some() {
            AnimationMode::Active
        } else {
            AnimationMode::None
        }
    }

    fn pause(&mut self) {
        self.paused = true;
        self.drag_start = None;
    }

    fn resume(&mut self) {
        self.paused = false;
    }

    fn is_paused(&self) -> bool {
        self.paused
    }

    fn take_save_requested(&mut self) -> bool {
        std::mem::take(&mut self.save_requested)
    }

    fn header(&self) -> Header {
        Header {
            primary: format!("{}", self.score),
            secondary: String::new(),
        }
    }

    fn save(&self, w: &mut Writer) {
        for v in self.board {
            w.write_u32(v);
        }
        w.write_u32(self.score);
        w.write_u32(self.best);
        w.write_bool(self.won_banner);
        w.write_bool(self.won_acknowledged);
        w.write_bool(self.game_over);
        if let Some((ub, us)) = self.undo_state {
            w.write_bool(true);
            for v in ub {
                w.write_u32(v);
            }
            w.write_u32(us);
        } else {
            w.write_bool(false);
        }
    }

    fn load(&mut self, r: &mut Reader<'_>) -> Result<(), SaveError> {
        let mut board = [0u32; 16];
        for item in &mut board {
            let v = r.read_u32()?;
            if v != 0 && !v.is_power_of_two() {
                return Err(SaveError::InvalidData);
            }
            *item = v;
        }
        let score = r.read_u32()?;
        let best = r.read_u32()?;
        let won_banner = r.read_bool()?;
        let won_acknowledged = r.read_bool()?;
        let game_over = r.read_bool()?;
        let has_undo = r.read_bool()?;
        let undo_state = if has_undo {
            let mut ub = [0u32; 16];
            for item in &mut ub {
                let v = r.read_u32()?;
                if v != 0 && !v.is_power_of_two() {
                    return Err(SaveError::InvalidData);
                }
                *item = v;
            }
            let us = r.read_u32()?;
            Some((ub, us))
        } else {
            None
        };

        self.board = board;
        self.score = score;
        self.best = best;
        self.won_banner = won_banner;
        self.won_acknowledged = won_acknowledged;
        self.game_over = game_over;
        self.undo_state = undo_state;
        self.paused = false;
        self.anim = None;
        Ok(())
    }
}

fn tile_colors(val: u32) -> (u32, u32) {
    match val {
        2 => (0x003A_3D47, 0x00ED_EDED),
        4 => (0x0048_4C5C, 0x00ED_EDED),
        8 => (0x00D9_773B, 0x00FF_FFFF),
        16 => (0x00DC_5A38, 0x00FF_FFFF),
        32 => (0x00D6_424B, 0x00FF_FFFF),
        64 => (0x00C9_2E5C, 0x00FF_FFFF),
        128 => (0x00D6_A432, 0x0016_1619),
        256 => (0x00DF_B330, 0x0016_1619),
        512 => (0x00E6_BE28, 0x0016_1619),
        1024 => (0x00EC_CB22, 0x0016_1619),
        2048 => (0x0028_C840, 0x0007_1C0C),
        _ => (0x000A_84FF, 0x00FF_FFFF),
    }
}

fn line_indices(line: usize, dir: Dir) -> [usize; 4] {
    match dir {
        Dir::Left => [line * 4, line * 4 + 1, line * 4 + 2, line * 4 + 3],
        Dir::Right => [line * 4 + 3, line * 4 + 2, line * 4 + 1, line * 4],
        Dir::Up => [line, line + 4, line + 8, line + 12],
        Dir::Down => [line + 12, line + 8, line + 4, line],
    }
}

type SlideResult = ([u32; 16], u32, Vec<TileMove>, Vec<(usize, u32)>);

fn slide_board(board: &[u32; 16], dir: Dir) -> SlideResult {
    let mut next = [0u32; 16];
    let mut total_gain = 0u32;
    let mut moves = Vec::with_capacity(16);
    let mut merged_cells = Vec::with_capacity(8);

    for line in 0..4 {
        let idxs = line_indices(line, dir);
        let mut non_zero = [(0usize, 0u32); 4];
        let mut count = 0usize;
        for &src_idx in &idxs {
            let v = board[src_idx];
            if v != 0 {
                non_zero[count] = (src_idx, v);
                count += 1;
            }
        }

        let mut i = 0usize;
        let mut out_pos = 0usize;
        while i < count {
            let (src_a, val_a) = non_zero[i];
            let dst_idx = idxs[out_pos];
            if i + 1 < count && non_zero[i + 1].1 == val_a {
                let (src_b, val_b) = non_zero[i + 1];
                let merged_val = val_a * 2;
                next[dst_idx] = merged_val;
                total_gain += merged_val;
                moves.push(TileMove {
                    from: src_a,
                    to: dst_idx,
                    val: val_a,
                });
                moves.push(TileMove {
                    from: src_b,
                    to: dst_idx,
                    val: val_b,
                });
                merged_cells.push((dst_idx, merged_val));
                i += 2;
            } else {
                next[dst_idx] = val_a;
                moves.push(TileMove {
                    from: src_a,
                    to: dst_idx,
                    val: val_a,
                });
                i += 1;
            }
            out_pos += 1;
        }
    }

    (next, total_gain, moves, merged_cells)
}

pub fn has_moves(board: &[u32; 16]) -> bool {
    for r in 0..4 {
        for c in 0..4 {
            let v = board[r * 4 + c];
            if v == 0 {
                return true;
            }
            if c + 1 < 4 && board[r * 4 + c + 1] == v {
                return true;
            }
            if r + 1 < 4 && board[(r + 1) * 4 + c] == v {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_merge_per_move_rules() {
        let b1 = [
            2, 2, 4, 0, //
            2, 2, 2, 2, //
            4, 2, 2, 0, //
            0, 0, 0, 0, //
        ];
        let (out, gain, _, _) = slide_board(&b1, Dir::Left);
        assert_eq!(
            &out[0..4],
            &[4, 4, 0, 0],
            "[2,2,4,0] must not chain-merge to 8"
        );
        assert_eq!(
            &out[4..8],
            &[4, 4, 0, 0],
            "[2,2,2,2] must merge into two 4s"
        );
        assert_eq!(&out[8..12], &[4, 4, 0, 0]);
        assert_eq!(gain, 4 + 4 + 4 + 4);
    }

    #[test]
    fn right_up_down_directions() {
        let b = [
            2, 0, 2, 0, //
            0, 4, 0, 0, //
            0, 4, 0, 0, //
            0, 0, 0, 0, //
        ];
        let (right, _, _, _) = slide_board(&b, Dir::Right);
        assert_eq!(&right[0..4], &[0, 0, 0, 4]);

        let (up, _, _, _) = slide_board(&b, Dir::Up);
        assert_eq!(up[1], 8);

        let (down, _, _, _) = slide_board(&b, Dir::Down);
        assert_eq!(down[13], 8);
    }

    #[test]
    fn noop_move_and_single_undo() {
        let mut g = MergeGame::new();
        g.board = [
            2, 4, 8, 16, //
            0, 0, 0, 0, //
            0, 0, 0, 0, //
            0, 0, 0, 0, //
        ];
        g.score = 100;
        g.undo_state = None;

        // Moving Up does nothing -> must not spawn or create undo
        assert!(!g.make_move(Dir::Up));
        assert_eq!(g.score, 100);
        assert!(g.undo_state.is_none());

        // Moving Down shifts row 0 down and spawns 1 tile
        assert!(g.make_move(Dir::Down));
        assert!(g.undo_state.is_some());
        assert_ne!(g.board[12], 0);

        // Undo restores exact board & score, and cannot undo twice
        assert!(g.undo());
        assert_eq!(g.board[0..4], [2, 4, 8, 16]);
        assert_eq!(g.board[4..16], [0; 12]);
        assert!(!g.undo());
    }

    #[test]
    fn game_over_and_2048_banner() {
        let locked = [
            2, 4, 8, 16, //
            16, 8, 4, 2, //
            2, 4, 8, 16, //
            16, 8, 4, 2, //
        ];
        assert!(!has_moves(&locked));

        let mut playable = locked;
        playable[15] = 4; // adjacent match with playable[14] == 4
        assert!(has_moves(&playable));

        let mut g = MergeGame::new();
        g.board = [
            1024, 1024, 0, 0, //
            0, 0, 0, 0, //
            0, 0, 0, 0, //
            0, 0, 0, 0, //
        ];
        assert!(g.make_move(Dir::Left));
        assert!(g.is_won_banner());
        g.keep_going();
        assert!(!g.is_won_banner());
        assert!(g.won_acknowledged);
    }
}
