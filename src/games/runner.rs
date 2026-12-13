use std::time::Duration;

use winit::keyboard::{Key, NamedKey};

use crate::assets::sprites::{
    self, BIRD_FRAME_1, BIRD_FRAME_2, BIRD_H, BIRD_PALETTE, BIRD_W, CLOUD_H, CLOUD_PALETTE,
    CLOUD_SPRITE, CLOUD_W,
};
#[cfg(debug_assertions)]
use crate::games::GameId;
use crate::games::{AnimationMode, Game, Header, InputEvent, InputResult};
use crate::gfx::canvas::{Canvas, lerp_rgb};
use crate::gfx::text::{FontWeight, TextRenderer};
use crate::rng::Rng;
use crate::save::{Reader, SaveError, Writer};
use crate::ui::chrome::TITLEBAR_H;
use crate::ui::theme;

pub const RUNNER_W: u32 = 520;
pub const RUNNER_H: u32 = 180;
const GROUND_Y: f32 = 148.0;
const CAT_X: f32 = 44.0;

const GRAVITY: f32 = 2150.0;
const JUMP_VEL: f32 = 595.0;
const BASE_SPEED: f32 = 240.0;
const MAX_SPEED: f32 = 470.0;
const FIXED_DT: f32 = 1.0 / 120.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerState {
    Idle,
    Playing,
    Paused,
    GameOver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ObstacleKind {
    Chimney,
    Planter,
    AcUnit,
    Combo,
    Bird,
}

#[derive(Debug, Clone, Copy)]
struct Obstacle {
    x: f32,
    y_bottom: f32,
    w: f32,
    h: f32,
    kind: ObstacleKind,
}

#[derive(Debug, Clone, Copy)]
struct Cloud {
    x: f32,
    y: f32,
    scale: f32,
    speed_mul: f32,
}

#[derive(Debug, Clone, Copy)]
struct Building {
    x: f32,
    w: f32,
    h: f32,
    lit_window: bool,
}

#[derive(Debug, Clone, Copy)]
struct MortarTick {
    x: f32,
    y: f32,
    w: f32,
}

pub struct RunnerGame {
    state: RunnerState,
    jump_y: f32,
    vy: f32,
    jump_held: bool,
    duck_held: bool,
    jump_buffer: f32,
    speed: f32,
    distance: f32,
    score: u32,
    high_score: u32,
    run_timer: f32,
    idle_timer: f32,
    dusk_blend: f32,
    spawn_gap: f32,
    accum: f32,
    obstacles: Vec<Obstacle>,
    clouds: [Cloud; 3],
    far_skyline: [Building; 9],
    near_skyline: [Building; 7],
    mortar_ticks: [MortarTick; 7],
    rng: Rng,
    new_best: bool,
    save_requested: bool,
}

impl RunnerGame {
    pub fn new() -> Self {
        let mut game = Self {
            state: RunnerState::Idle,
            jump_y: 0.0,
            vy: 0.0,
            jump_held: false,
            duck_held: false,
            jump_buffer: 0.0,
            speed: BASE_SPEED,
            distance: 0.0,
            score: 0,
            high_score: 0,
            run_timer: 0.0,
            idle_timer: 0.0,
            dusk_blend: 0.0,
            spawn_gap: 175.0,
            accum: 0.0,
            obstacles: Vec::with_capacity(8),
            clouds: [
                Cloud {
                    x: 118.0,
                    y: 60.0,
                    scale: 2.0,
                    speed_mul: 0.09,
                },
                Cloud {
                    x: 278.0,
                    y: 48.0,
                    scale: 2.0,
                    speed_mul: 0.06,
                },
                Cloud {
                    x: 410.0,
                    y: 68.0,
                    scale: 2.0,
                    speed_mul: 0.11,
                },
            ],
            far_skyline: [
                Building {
                    x: 8.0,
                    w: 54.0,
                    h: 42.0,
                    lit_window: false,
                },
                Building {
                    x: 66.0,
                    w: 48.0,
                    h: 56.0,
                    lit_window: false,
                },
                Building {
                    x: 120.0,
                    w: 62.0,
                    h: 36.0,
                    lit_window: false,
                },
                Building {
                    x: 188.0,
                    w: 46.0,
                    h: 62.0,
                    lit_window: false,
                },
                Building {
                    x: 240.0,
                    w: 58.0,
                    h: 46.0,
                    lit_window: false,
                },
                Building {
                    x: 304.0,
                    w: 52.0,
                    h: 52.0,
                    lit_window: false,
                },
                Building {
                    x: 362.0,
                    w: 64.0,
                    h: 38.0,
                    lit_window: false,
                },
                Building {
                    x: 432.0,
                    w: 48.0,
                    h: 58.0,
                    lit_window: false,
                },
                Building {
                    x: 486.0,
                    w: 56.0,
                    h: 44.0,
                    lit_window: false,
                },
            ],
            near_skyline: [
                Building {
                    x: 14.0,
                    w: 66.0,
                    h: 28.0,
                    lit_window: true,
                },
                Building {
                    x: 92.0,
                    w: 58.0,
                    h: 38.0,
                    lit_window: false,
                },
                Building {
                    x: 164.0,
                    w: 72.0,
                    h: 24.0,
                    lit_window: true,
                },
                Building {
                    x: 250.0,
                    w: 60.0,
                    h: 34.0,
                    lit_window: false,
                },
                Building {
                    x: 324.0,
                    w: 74.0,
                    h: 30.0,
                    lit_window: true,
                },
                Building {
                    x: 412.0,
                    w: 62.0,
                    h: 40.0,
                    lit_window: false,
                },
                Building {
                    x: 486.0,
                    w: 64.0,
                    h: 26.0,
                    lit_window: true,
                },
            ],
            mortar_ticks: [
                MortarTick {
                    x: 36.0,
                    y: 158.0,
                    w: 6.0,
                },
                MortarTick {
                    x: 112.0,
                    y: 164.0,
                    w: 8.0,
                },
                MortarTick {
                    x: 192.0,
                    y: 157.0,
                    w: 5.0,
                },
                MortarTick {
                    x: 266.0,
                    y: 166.0,
                    w: 7.0,
                },
                MortarTick {
                    x: 342.0,
                    y: 159.0,
                    w: 6.0,
                },
                MortarTick {
                    x: 418.0,
                    y: 163.0,
                    w: 8.0,
                },
                MortarTick {
                    x: 486.0,
                    y: 158.0,
                    w: 5.0,
                },
            ],
            rng: Rng::from_time(),
            new_best: false,
            save_requested: false,
        };
        game.place_idle_preview_obstacle();
        game
    }

    fn place_idle_preview_obstacle(&mut self) {
        self.obstacles.clear();
        self.obstacles.push(Obstacle {
            x: 364.0,
            y_bottom: GROUND_Y,
            w: 18.0,
            h: 26.0,
            kind: ObstacleKind::Planter,
        });
    }

    #[cfg(test)]
    pub fn state(&self) -> RunnerState {
        self.state
    }

    #[cfg(test)]
    pub fn score(&self) -> u32 {
        self.score
    }

    #[cfg(test)]
    pub fn high_score(&self) -> u32 {
        self.high_score
    }

    #[cfg(test)]
    pub fn jump_height(&self) -> f32 {
        self.jump_y
    }

    pub fn start_or_retry(&mut self) {
        self.state = RunnerState::Playing;
        self.jump_y = 0.0;
        self.vy = 0.0;
        self.jump_buffer = 0.0;
        self.speed = BASE_SPEED;
        self.distance = 0.0;
        self.score = 0;
        self.run_timer = 0.0;
        self.dusk_blend = 0.0;
        self.spawn_gap = 200.0;
        self.accum = 0.0;
        self.new_best = false;
        self.obstacles.clear();
    }

    fn trigger_jump(&mut self) {
        self.jump_held = true;
        match self.state {
            RunnerState::Idle => {
                self.start_or_retry();
                self.vy = JUMP_VEL;
            }
            RunnerState::Playing => {
                if self.jump_y <= 0.5 {
                    self.vy = JUMP_VEL;
                    self.jump_buffer = 0.0;
                } else {
                    self.jump_buffer = 0.10;
                }
            }
            RunnerState::Paused => {
                self.state = RunnerState::Playing;
            }
            RunnerState::GameOver => {
                self.start_or_retry();
            }
        }
    }

    fn release_jump(&mut self) {
        self.jump_held = false;
        if self.state == RunnerState::Playing && self.vy > 180.0 {
            self.vy *= 0.52;
        }
    }

    fn step_fixed(&mut self, dt: f32) {
        if self.state == RunnerState::Idle {
            self.idle_timer = (self.idle_timer + dt) % 2.8;
            return;
        }
        if self.state != RunnerState::Playing {
            return;
        }

        self.run_timer += dt;
        if self.jump_buffer > 0.0 {
            self.jump_buffer = (self.jump_buffer - dt).max(0.0);
        }

        // Jump & fall physics
        if self.jump_y > 0.0 || self.vy > 0.0 {
            let g_mul = if self.duck_held { 2.6 } else { 1.0 };
            self.vy -= GRAVITY * g_mul * dt;
            self.jump_y += self.vy * dt;
            if self.jump_y <= 0.0 {
                self.jump_y = 0.0;
                self.vy = 0.0;
                if self.jump_buffer > 0.0 {
                    self.vy = JUMP_VEL;
                    self.jump_buffer = 0.0;
                }
            }
        } else if self.jump_buffer > 0.0 {
            self.vy = JUMP_VEL;
            self.jump_buffer = 0.0;
        }

        // Scroll speed and score
        self.speed = (BASE_SPEED + self.score as f32 * 0.16).min(MAX_SPEED);
        self.distance += self.speed * dt;
        let new_score = (self.distance * 0.036) as u32;
        if new_score > self.score {
            self.score = new_score;
            if self.score > self.high_score {
                self.high_score = self.score;
                self.new_best = true;
            }
        }

        // Smooth midnight <-> plum dusk cycle every 700 points
        let cycle = self.score % 700;
        let target_dusk = if (460..700).contains(&cycle) && self.score >= 460 {
            1.0
        } else {
            0.0
        };
        let blend_step = dt * 1.1;
        if self.dusk_blend < target_dusk {
            self.dusk_blend = (self.dusk_blend + blend_step).min(1.0);
        } else if self.dusk_blend > target_dusk {
            self.dusk_blend = (self.dusk_blend - blend_step).max(0.0);
        }

        // Clouds
        for cloud in &mut self.clouds {
            cloud.x -= self.speed * cloud.speed_mul * dt;
            if cloud.x + CLOUD_W as f32 * cloud.scale < -10.0 {
                cloud.x = RUNNER_W as f32 + self.rng.range_f32(16.0, 75.0);
                cloud.y = self.rng.range_f32(44.0, 82.0);
            }
        }

        // Parallax skylines
        let far_speed = self.speed * 0.12 * dt;
        for b in &mut self.far_skyline {
            b.x -= far_speed;
            if b.x + b.w < -4.0 {
                b.x += 552.0;
            }
        }
        let near_speed = self.speed * 0.24 * dt;
        for b in &mut self.near_skyline {
            b.x -= near_speed;
            if b.x + b.w < -4.0 {
                b.x += 564.0;
            }
        }

        // Rooftop parapet mortar ticks
        for tick in &mut self.mortar_ticks {
            tick.x -= self.speed * dt;
            if tick.x + tick.w < 0.0 {
                tick.x = RUNNER_W as f32 + self.rng.range_f32(4.0, 48.0);
                tick.y = self.rng.range_f32(GROUND_Y + 6.0, RUNNER_H as f32 - 10.0);
            }
        }

        // Move & spawn obstacles
        for ob in &mut self.obstacles {
            let ob_speed = if ob.kind == ObstacleKind::Bird {
                self.speed * 1.12
            } else {
                self.speed
            };
            ob.x -= ob_speed * dt;
        }
        self.obstacles.retain(|ob| ob.x + ob.w > -24.0);

        let right_edge = self
            .obstacles
            .iter()
            .map(|o| o.x + o.w)
            .fold(0.0f32, f32::max);
        if self.obstacles.is_empty() || RUNNER_W as f32 - right_edge >= self.spawn_gap {
            self.spawn_obstacle();
        }

        // Collision check
        if self.check_collision() {
            self.state = RunnerState::GameOver;
            if self.score >= self.high_score {
                self.high_score = self.score;
            }
            self.save_requested = true;
        }
    }

    fn spawn_obstacle(&mut self) {
        let allow_bird = self.score >= 400;
        let roll = self.rng.range_u32(0, if allow_bird { 10 } else { 8 });
        let obs = match roll {
            0 | 1 => Obstacle {
                x: RUNNER_W as f32 + 12.0,
                y_bottom: GROUND_Y,
                w: 18.0,
                h: 24.0,
                kind: ObstacleKind::Planter,
            },
            2 | 3 => Obstacle {
                x: RUNNER_W as f32 + 12.0,
                y_bottom: GROUND_Y,
                w: 16.0,
                h: 30.0,
                kind: ObstacleKind::Chimney,
            },
            4 | 5 => Obstacle {
                x: RUNNER_W as f32 + 12.0,
                y_bottom: GROUND_Y,
                w: 26.0,
                h: 22.0,
                kind: ObstacleKind::AcUnit,
            },
            6 | 7 => Obstacle {
                x: RUNNER_W as f32 + 12.0,
                y_bottom: GROUND_Y,
                w: 36.0,
                h: 26.0,
                kind: ObstacleKind::Combo,
            },
            _ => {
                let lane = match self.rng.range_u32(0, 3) {
                    0 => GROUND_Y - 4.0,
                    1 => GROUND_Y - 26.0,
                    _ => GROUND_Y - 44.0,
                };
                Obstacle {
                    x: RUNNER_W as f32 + 12.0,
                    y_bottom: lane,
                    w: (BIRD_W as f32) * 2.0,
                    h: (BIRD_H as f32 - 3.0) * 2.0,
                    kind: ObstacleKind::Bird,
                }
            }
        };
        self.obstacles.push(obs);
        let min_gap = 160.0 + (self.speed - BASE_SPEED) * 0.38;
        let max_gap = min_gap + 145.0;
        self.spawn_gap = self.rng.range_f32(min_gap, max_gap);
    }

    fn cat_hitbox(&self) -> (f32, f32, f32, f32) {
        let is_ducking = self.duck_held && self.jump_y <= 0.5 && self.state == RunnerState::Playing;
        if is_ducking {
            // 48x22 prowl sprite with generous tail/ear margin
            (CAT_X + 10.0, GROUND_Y - 17.0, CAT_X + 42.0, GROUND_Y - 2.0)
        } else {
            let bottom = GROUND_Y - self.jump_y;
            (CAT_X + 12.0, bottom - 26.0, CAT_X + 34.0, bottom - 2.0)
        }
    }

    fn check_collision(&self) -> bool {
        let (dx0, dy0, dx1, dy1) = self.cat_hitbox();
        for ob in &self.obstacles {
            let ox0 = ob.x + 2.5;
            let oy0 = ob.y_bottom - ob.h + 2.5;
            let ox1 = ob.x + ob.w - 2.5;
            let oy1 = ob.y_bottom;
            if dx0 < ox1 && dx1 > ox0 && dy0 < oy1 && dy1 > oy0 {
                return true;
            }
        }
        false
    }

    fn draw_chimney(canvas: &mut Canvas, x: f32, y_bottom: f32, w: f32, h: f32, dusk: f32) {
        let y = y_bottom - h;
        let brick = lerp_rgb(0x00B8_5D43, 0x00C6_684C, dusk);
        let brick_shade = lerp_rgb(0x0093_4630, 0x009E_4D36, dusk);
        let cap = lerp_rgb(0x0049_526D, 0x005B_5876, dusk);
        canvas.fill_rect(x + 1.0, y + 4.0, w - 2.0, h - 4.0, brick);
        canvas.fill_rect(x + w - 4.0, y + 4.0, 3.0, h - 4.0, brick_shade);
        canvas.fill_rect(x + 3.0, y + 10.0, 5.0, 2.0, 0x00D8_7C5E);
        canvas.fill_rect(x + 6.0, y + 18.0, 5.0, 2.0, 0x00D8_7C5E);
        // Stone chimney cap
        canvas.fill_rect(x, y, w, 4.0, cap);
        canvas.fill_rect(x, y, w, 1.2, 0x006E_7A9C);
        // Tiny smoke pixel puffs
        canvas.fill_rect_alpha(x + w * 0.45, y - 5.0, 3.0, 3.0, 0x0098_A4C2, 110);
        canvas.fill_rect_alpha(x + w * 0.30, y - 10.0, 4.0, 3.0, 0x0098_A4C2, 70);
    }

    fn draw_planter(canvas: &mut Canvas, x: f32, y_bottom: f32, w: f32, h: f32) {
        let pot_h = (h * 0.56).round();
        let pot_y = y_bottom - pot_h;
        // Terracotta pot & rim
        canvas.fill_rect(x + 2.0, pot_y + 3.0, w - 4.0, pot_h - 3.0, 0x00B9_6345);
        canvas.fill_rect(x + w - 4.5, pot_y + 3.0, 2.5, pot_h - 3.0, 0x008F_4831);
        canvas.fill_rect(x, pot_y, w, 3.5, 0x00CF_7858);
        // Mint-emerald pixel cactus/succulent on top
        let top_y = y_bottom - h;
        let cx = x + w * 0.5;
        canvas.fill_rounded_rect(
            cx - 4.5,
            top_y + 1.0,
            9.0,
            h - pot_h + 1.0,
            3.5,
            0x0024_B48A,
        );
        canvas.fill_rounded_rect(cx - 2.0, top_y, 4.0, 4.0, 1.5, theme::ACCENT);
        canvas.fill_rect(cx - 7.0, top_y + 4.0, 3.0, 6.0, 0x001E_9C77);
        canvas.fill_rect(cx + 4.0, top_y + 5.0, 3.0, 5.0, 0x0024_B48A);
    }

    fn draw_ac_unit(canvas: &mut Canvas, x: f32, y_bottom: f32, w: f32, h: f32) {
        let y = y_bottom - h;
        canvas.fill_rounded_rect(x, y, w, h, 2.5, 0x0047_546E);
        canvas.fill_rect(x + 1.0, y + 1.0, w - 2.0, 2.0, 0x0064_7494);
        // Fan grille on left
        canvas.fill_circle(x + 9.5, y + h * 0.52, 6.0, 0x001C_2230);
        canvas.fill_rect(x + 5.0, y + h * 0.52 - 0.8, 9.0, 1.6, 0x0037_4259);
        canvas.fill_rect(x + 8.7, y + h * 0.52 - 4.5, 1.6, 9.0, 0x0037_4259);
        // Louver vents + mint indicator LED on right
        canvas.fill_rect(x + 18.0, y + 7.0, 5.5, 1.5, 0x0026_2E40);
        canvas.fill_rect(x + 18.0, y + 10.5, 5.5, 1.5, 0x0026_2E40);
        canvas.fill_rect(x + 18.0, y + 14.0, 5.5, 1.5, 0x0026_2E40);
        canvas.fill_rect(x + w - 4.0, y + 4.0, 2.0, 2.0, theme::ACCENT);
    }

    fn draw_obstacle(&self, canvas: &mut Canvas, ob: &Obstacle) {
        match ob.kind {
            ObstacleKind::Chimney => {
                Self::draw_chimney(canvas, ob.x, ob.y_bottom, ob.w, ob.h, self.dusk_blend);
            }
            ObstacleKind::Planter => {
                Self::draw_planter(canvas, ob.x, ob.y_bottom, ob.w, ob.h);
            }
            ObstacleKind::AcUnit => {
                Self::draw_ac_unit(canvas, ob.x, ob.y_bottom, ob.w, ob.h);
            }
            ObstacleKind::Combo => {
                Self::draw_chimney(canvas, ob.x, ob.y_bottom, 16.0, ob.h, self.dusk_blend);
                Self::draw_planter(canvas, ob.x + 18.0, ob.y_bottom, 18.0, ob.h - 4.0);
            }
            ObstacleKind::Bird => {
                let frame = if ((self.run_timer * 8.0) as u32).is_multiple_of(2) {
                    &BIRD_FRAME_1
                } else {
                    &BIRD_FRAME_2
                };
                let top = ob.y_bottom - (BIRD_H as f32 - 3.0) * 2.0;
                canvas.blit_sprite(ob.x, top, 2.0, BIRD_W, BIRD_H, &BIRD_PALETTE, frame);
            }
        }
    }

    #[cfg(debug_assertions)]
    pub fn debug_preset(&mut self, preset: RunnerState) {
        self.start_or_retry();
        match preset {
            RunnerState::Idle => {
                self.state = RunnerState::Idle;
                self.place_idle_preview_obstacle();
            }
            RunnerState::Playing => {
                self.state = RunnerState::Playing;
                self.score = 524;
                self.high_score = 840;
                self.dusk_blend = 0.85;
                self.jump_y = 32.0;
                self.obstacles = vec![
                    Obstacle {
                        x: 242.0,
                        y_bottom: GROUND_Y,
                        w: 36.0,
                        h: 26.0,
                        kind: ObstacleKind::Combo,
                    },
                    Obstacle {
                        x: 412.0,
                        y_bottom: GROUND_Y - 26.0,
                        w: 28.0,
                        h: 12.0,
                        kind: ObstacleKind::Bird,
                    },
                ];
            }
            RunnerState::Paused => {
                self.state = RunnerState::Paused;
                self.score = 186;
                self.high_score = 420;
                self.jump_y = 22.0;
                self.obstacles = vec![Obstacle {
                    x: 295.0,
                    y_bottom: GROUND_Y,
                    w: 26.0,
                    h: 22.0,
                    kind: ObstacleKind::AcUnit,
                }];
            }
            RunnerState::GameOver => {
                self.state = RunnerState::GameOver;
                self.score = 438;
                self.high_score = 438;
                self.new_best = true;
                self.obstacles = vec![Obstacle {
                    x: 72.0,
                    y_bottom: GROUND_Y,
                    w: 16.0,
                    h: 30.0,
                    kind: ObstacleKind::Chimney,
                }];
            }
        }
    }
}

impl Game for RunnerGame {
    #[cfg(debug_assertions)]
    fn id(&self) -> GameId {
        GameId::Runner
    }

    fn logical_size(&self) -> (u32, u32) {
        (RUNNER_W, RUNNER_H)
    }

    fn update(&mut self, dt: f32) {
        let clamped = dt.min(0.05);
        self.accum += clamped;
        while self.accum >= FIXED_DT {
            self.step_fixed(FIXED_DT);
            self.accum -= FIXED_DT;
        }
    }

    fn render(&self, canvas: &mut Canvas, text: &mut TextRenderer) {
        let w = canvas.logical_width();
        let h = canvas.logical_height();

        // Midnight indigo -> cozy plum dusk sky
        let sky = lerp_rgb(theme::BG, 0x0022_192A, self.dusk_blend);
        canvas.fill_rect(0.0, TITLEBAR_H + 1.0, w, h - TITLEBAR_H - 1.0, sky);
        let horizon = lerp_rgb(0x001A_2030, 0x0033_2238, self.dusk_blend);
        canvas.fill_rect_alpha(0.0, GROUND_Y - 38.0, w, 38.0, horizon, 120);

        // Stars + glowing crescent moon
        for &(sx, sy, a) in &[
            (84.0, 46.0, 145u8),
            (158.0, 56.0, 95),
            (226.0, 42.0, 165),
            (308.0, 52.0, 110),
            (388.0, 45.0, 150),
            (488.0, 62.0, 120),
        ] {
            canvas.fill_rect_alpha(sx, sy, 1.8, 1.8, 0x00D6_E4FF, a);
        }
        let moon_col = lerp_rgb(0x00DF_EBFF, 0x00FF_D28A, self.dusk_blend);
        canvas.fill_circle_alpha(464.0, 52.0, 7.5, moon_col, 210);
        canvas.fill_circle_alpha(468.0, 50.0, 6.5, sky, 255);

        // Soft clouds
        for c in &self.clouds {
            canvas.blit_sprite(
                c.x,
                c.y,
                c.scale,
                CLOUD_W,
                CLOUD_H,
                &CLOUD_PALETTE,
                &CLOUD_SPRITE,
            );
        }

        // Far parallax city rooftops
        let far_col = lerp_rgb(0x001B_2030, 0x0028_1F34, self.dusk_blend);
        for b in &self.far_skyline {
            canvas.fill_rect(b.x, GROUND_Y - b.h, b.w, b.h, far_col);
        }

        // Near parallax city rooftops + subtle warm window specks
        let near_col = lerp_rgb(0x0021_273A, 0x002F_243C, self.dusk_blend);
        for b in &self.near_skyline {
            let top = GROUND_Y - b.h;
            canvas.fill_rect(b.x, top, b.w, b.h, near_col);
            if b.lit_window {
                canvas.fill_rect_alpha(b.x + 12.0, top + 8.0, 4.0, 5.0, theme::BRAND_WARM, 115);
                canvas.fill_rect_alpha(b.x + 22.0, top + 8.0, 4.0, 5.0, theme::BRAND_WARM, 75);
            }
        }

        // Rooftop parapet ledge & masonry
        let parapet_wall = lerp_rgb(0x001E_2333, 0x0028_1E32, self.dusk_blend);
        let parapet_rail = lerp_rgb(0x0037_4059, 0x0048_3B58, self.dusk_blend);
        let parapet_highlight = lerp_rgb(0x004B_5778, 0x0060_4E74, self.dusk_blend);
        canvas.fill_rect(0.0, GROUND_Y, w, h - GROUND_Y, parapet_wall);
        canvas.fill_rect(0.0, GROUND_Y, w, 3.0, parapet_rail);
        canvas.fill_rect(0.0, GROUND_Y, w, 1.0, parapet_highlight);
        for tick in &self.mortar_ticks {
            canvas.fill_rect(tick.x, tick.y, tick.w, 1.5, parapet_rail);
        }

        // Obstacles
        for ob in &self.obstacles {
            self.draw_obstacle(canvas, ob);
        }

        // FloatPlay Cat mascot
        let is_ducking = self.duck_held && self.jump_y <= 0.5 && self.state == RunnerState::Playing;
        let sprite_idx = match self.state {
            RunnerState::Idle => {
                if self.idle_timer > 2.62 {
                    1
                } else {
                    0
                }
            }
            RunnerState::Playing => {
                if self.jump_y > 0.5 {
                    4
                } else if ((self.run_timer * 12.0) as u32).is_multiple_of(2) {
                    2
                } else {
                    3
                }
            }
            RunnerState::Paused => {
                if self.jump_y > 0.5 {
                    4
                } else {
                    0
                }
            }
            RunnerState::GameOver => 5,
        };
        sprites::draw_cat(canvas, CAT_X, GROUND_Y, self.jump_y, sprite_idx, is_ducking);

        // Overlays
        match self.state {
            RunnerState::Idle => {
                let pill_w = 194.0;
                let pill_h = 28.0;
                let px = (w - pill_w) * 0.5;
                let py = 80.0;
                canvas.fill_rounded_rect_alpha(px, py, pill_w, pill_h, 14.0, theme::SURFACE, 232);
                canvas.stroke_rounded_rect_alpha(
                    px,
                    py,
                    pill_w,
                    pill_h,
                    14.0,
                    1.0,
                    theme::ACCENT,
                    120,
                );
                text.draw_centered(
                    canvas,
                    "Press Space or click to leap",
                    w * 0.5,
                    py + pill_h * 0.5,
                    11.5,
                    FontWeight::Regular,
                    theme::TEXT,
                    255,
                );
            }
            RunnerState::Paused => {
                canvas.fill_rect_alpha(
                    0.0,
                    TITLEBAR_H + 1.0,
                    w,
                    h - TITLEBAR_H - 1.0,
                    0x000D_0F16,
                    150,
                );
                let card_w = 196.0;
                let card_h = 46.0;
                let cx = (w - card_w) * 0.5;
                let cy = 80.0;
                canvas.fill_rounded_rect_alpha(cx, cy, card_w, card_h, 10.0, theme::SURFACE, 244);
                canvas.stroke_rounded_rect_alpha(
                    cx,
                    cy,
                    card_w,
                    card_h,
                    10.0,
                    1.0,
                    theme::BORDER,
                    220,
                );
                text.draw_centered(
                    canvas,
                    "Paused",
                    w * 0.5,
                    cy + 16.0,
                    13.0,
                    FontWeight::SemiBold,
                    theme::TEXT,
                    255,
                );
                text.draw_centered(
                    canvas,
                    "Space or click to resume",
                    w * 0.5,
                    cy + 33.0,
                    10.5,
                    FontWeight::Regular,
                    theme::TEXT_DIM,
                    255,
                );
            }
            RunnerState::GameOver => {
                canvas.fill_rect_alpha(
                    0.0,
                    TITLEBAR_H + 1.0,
                    w,
                    h - TITLEBAR_H - 1.0,
                    0x000D_0F16,
                    158,
                );
                let card_w = 224.0;
                let card_h = 62.0;
                let cx = (w - card_w) * 0.5;
                let cy = 72.0;
                canvas.fill_rounded_rect_alpha(cx, cy, card_w, card_h, 10.0, theme::SURFACE, 248);
                canvas.stroke_rounded_rect_alpha(
                    cx,
                    cy,
                    card_w,
                    card_h,
                    10.0,
                    1.0,
                    theme::BORDER,
                    220,
                );
                text.draw_centered(
                    canvas,
                    if self.new_best {
                        "NEW BEST!"
                    } else {
                        "ROOFTOP BONK"
                    },
                    w * 0.5,
                    cy + 16.0,
                    12.5,
                    FontWeight::SemiBold,
                    if self.new_best {
                        theme::BRAND_WARM
                    } else {
                        theme::TEXT
                    },
                    255,
                );
                let score_line =
                    format!("Score {:05}   ·   Best {:05}", self.score, self.high_score);
                text.draw_centered(
                    canvas,
                    &score_line,
                    w * 0.5,
                    cy + 33.0,
                    11.0,
                    FontWeight::Regular,
                    theme::TEXT_DIM,
                    255,
                );
                text.draw_centered(
                    canvas,
                    "Space or click to retry",
                    w * 0.5,
                    cy + 49.0,
                    10.5,
                    FontWeight::Regular,
                    theme::MUTED,
                    255,
                );
            }
            RunnerState::Playing => {}
        }
    }

    fn input(&mut self, event: InputEvent) -> InputResult {
        let mut res = InputResult::default();
        match event {
            InputEvent::KeyDown { key, repeat: false } => match &key {
                Key::Named(NamedKey::Space | NamedKey::ArrowUp) => {
                    self.trigger_jump();
                    res.request_save = self.state == RunnerState::GameOver;
                }
                Key::Character(c) if c.eq_ignore_ascii_case("w") => {
                    self.trigger_jump();
                }
                Key::Named(NamedKey::ArrowDown) => {
                    self.duck_held = true;
                }
                Key::Character(c) if c.eq_ignore_ascii_case("s") => {
                    self.duck_held = true;
                }
                Key::Character(c) if c.eq_ignore_ascii_case("p") => {
                    if self.state == RunnerState::Playing {
                        self.pause();
                    } else if self.state == RunnerState::Paused {
                        self.resume();
                    }
                }
                _ => {}
            },
            InputEvent::KeyUp { key } => match &key {
                Key::Named(NamedKey::Space | NamedKey::ArrowUp) => self.release_jump(),
                Key::Character(c) if c.eq_ignore_ascii_case("w") => self.release_jump(),
                Key::Named(NamedKey::ArrowDown) => self.duck_held = false,
                Key::Character(c) if c.eq_ignore_ascii_case("s") => self.duck_held = false,
                _ => {}
            },
            InputEvent::MouseDown { y, .. } if y > TITLEBAR_H => {
                self.trigger_jump();
            }
            InputEvent::MouseUp => {
                self.release_jump();
            }
            InputEvent::MouseMove { y, .. } => {
                res.pointer_cursor = y > TITLEBAR_H && self.state != RunnerState::Playing;
            }
            _ => {}
        }
        res
    }

    fn animation_mode(&self) -> AnimationMode {
        match self.state {
            RunnerState::Playing => AnimationMode::Active,
            RunnerState::Idle => AnimationMode::Slow(Duration::from_millis(180)),
            RunnerState::Paused | RunnerState::GameOver => AnimationMode::None,
        }
    }

    fn pause(&mut self) {
        if self.state == RunnerState::Playing {
            self.state = RunnerState::Paused;
            self.jump_held = false;
            self.duck_held = false;
        }
    }

    fn resume(&mut self) {
        if self.state == RunnerState::Paused {
            self.state = RunnerState::Playing;
        }
    }

    fn is_paused(&self) -> bool {
        self.state == RunnerState::Paused
    }

    fn take_save_requested(&mut self) -> bool {
        std::mem::take(&mut self.save_requested)
    }

    fn header(&self) -> Header {
        Header {
            primary: format!("{:05}", self.score),
            secondary: if self.high_score > 0 {
                format!("HI {:05}", self.high_score)
            } else {
                String::new()
            },
        }
    }

    fn save(&self, w: &mut Writer) {
        let state_code = match self.state {
            RunnerState::Idle => 0u8,
            RunnerState::Playing | RunnerState::Paused => 1u8,
            RunnerState::GameOver => 2u8,
        };
        w.write_u8(state_code);
        w.write_f32(self.jump_y);
        w.write_f32(self.vy);
        w.write_f32(self.speed);
        w.write_f32(self.distance);
        w.write_u32(self.score);
        w.write_u32(self.high_score);
        w.write_f32(self.run_timer);
        w.write_f32(self.dusk_blend);
        w.write_f32(self.spawn_gap);
        w.write_bool(self.new_best);
        w.write_u32(self.obstacles.len() as u32);
        for ob in &self.obstacles {
            w.write_f32(ob.x);
            w.write_f32(ob.y_bottom);
            w.write_f32(ob.w);
            w.write_f32(ob.h);
            let k = match ob.kind {
                ObstacleKind::Planter => 0u8,
                ObstacleKind::Chimney => 1u8,
                ObstacleKind::AcUnit => 2u8,
                ObstacleKind::Combo => 3u8,
                ObstacleKind::Bird => 4u8,
            };
            w.write_u8(k);
        }
    }

    fn load(&mut self, r: &mut Reader<'_>) -> Result<(), SaveError> {
        let state_code = r.read_u8()?;
        let jump_y = r.read_f32()?.clamp(0.0, 140.0);
        let vy = r.read_f32()?.clamp(-1500.0, 1500.0);
        let speed = r.read_f32()?.clamp(BASE_SPEED, MAX_SPEED);
        let distance = r.read_f32()?.max(0.0);
        let score = r.read_u32()?;
        let high_score = r.read_u32()?;
        let run_timer = r.read_f32()?.max(0.0);
        let dusk_blend = r.read_f32()?.clamp(0.0, 1.0);
        let spawn_gap = r.read_f32()?.clamp(100.0, 450.0);
        let new_best = r.read_bool()?;
        let count = r.read_u32()? as usize;
        if count > 32 {
            return Err(SaveError::InvalidData);
        }
        let mut obstacles = Vec::with_capacity(count);
        for _ in 0..count {
            let x = r.read_f32()?;
            let y_bottom = r.read_f32()?;
            let w = r.read_f32()?;
            let h = r.read_f32()?;
            let kind = match r.read_u8()? {
                0 => ObstacleKind::Planter,
                1 => ObstacleKind::Chimney,
                2 => ObstacleKind::AcUnit,
                3 => ObstacleKind::Combo,
                4 => ObstacleKind::Bird,
                _ => return Err(SaveError::InvalidData),
            };
            obstacles.push(Obstacle {
                x,
                y_bottom,
                w,
                h,
                kind,
            });
        }

        // Never resume mid-run straight into an obstacle on app restart.
        self.state = match state_code {
            0 => RunnerState::Idle,
            1 => RunnerState::Paused,
            2 => RunnerState::GameOver,
            _ => return Err(SaveError::InvalidData),
        };
        self.jump_y = jump_y;
        self.vy = vy;
        self.speed = speed;
        self.distance = distance;
        self.score = score;
        self.high_score = high_score;
        self.run_timer = run_timer;
        self.dusk_blend = dusk_blend;
        self.spawn_gap = spawn_gap;
        self.new_best = new_best;
        self.obstacles = obstacles;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jump_physics_and_variable_hop() {
        let mut g_full = RunnerGame::new();
        g_full.input(InputEvent::MouseDown { x: 100.0, y: 100.0 });
        let mut peak_full = 0.0f32;
        for _ in 0..90 {
            g_full.update(1.0 / 60.0);
            peak_full = peak_full.max(g_full.jump_height());
        }
        assert!(
            peak_full > 70.0,
            "expected full jump peak > 70, got {peak_full}"
        );
        assert!(g_full.jump_height() <= 0.01, "expected cat back on rooftop");

        let mut g_short = RunnerGame::new();
        g_short.input(InputEvent::MouseDown { x: 100.0, y: 100.0 });
        g_short.update(1.0 / 60.0);
        g_short.input(InputEvent::MouseUp);
        let mut peak_short = 0.0f32;
        for _ in 0..90 {
            g_short.update(1.0 / 60.0);
            peak_short = peak_short.max(g_short.jump_height());
        }
        assert!(
            peak_short < peak_full - 15.0,
            "short hop {peak_short} should be lower than full {peak_full}"
        );
    }

    #[test]
    fn fast_fall_lands_sooner() {
        let mut normal = RunnerGame::new();
        let mut fast = RunnerGame::new();
        normal.input(InputEvent::MouseDown { x: 100.0, y: 100.0 });
        fast.input(InputEvent::MouseDown { x: 100.0, y: 100.0 });
        for _ in 0..10 {
            normal.update(1.0 / 60.0);
            fast.update(1.0 / 60.0);
        }
        fast.input(InputEvent::KeyDown {
            key: Key::Named(NamedKey::ArrowDown),
            repeat: false,
        });
        let mut normal_frames = 0;
        let mut fast_frames = 0;
        for f in 1..100 {
            normal.update(1.0 / 60.0);
            fast.update(1.0 / 60.0);
            if normal_frames == 0 && normal.jump_height() == 0.0 {
                normal_frames = f;
            }
            if fast_frames == 0 && fast.jump_height() == 0.0 {
                fast_frames = f;
            }
        }
        assert!(
            fast_frames < normal_frames,
            "fast={fast_frames} should land earlier than normal={normal_frames}"
        );
    }

    #[test]
    fn collision_is_fair_and_detects_direct_hit() {
        let mut g = RunnerGame::new();
        g.start_or_retry();
        // Direct overlap at cat center
        g.obstacles = vec![Obstacle {
            x: CAT_X + 18.0,
            y_bottom: GROUND_Y,
            w: 16.0,
            h: 24.0,
            kind: ObstacleKind::Planter,
        }];
        assert!(g.check_collision());

        // Grazing edge outside shrunken hitbox is forgiven
        g.obstacles = vec![Obstacle {
            x: CAT_X + 36.0,
            y_bottom: GROUND_Y,
            w: 16.0,
            h: 24.0,
            kind: ObstacleKind::Planter,
        }];
        assert!(!g.check_collision());
    }

    #[test]
    fn pause_freezes_progress_and_retry_keeps_high_score() {
        let mut g = RunnerGame::new();
        g.start_or_retry();
        for _ in 0..60 {
            g.update(1.0 / 60.0);
        }
        let s1 = g.score();
        assert!(s1 > 0);
        g.pause();
        assert!(g.is_paused());
        for _ in 0..60 {
            g.update(1.0 / 60.0);
        }
        assert_eq!(g.score(), s1, "score must freeze while paused");

        g.resume();
        g.obstacles = vec![Obstacle {
            x: CAT_X + 16.0,
            y_bottom: GROUND_Y,
            w: 16.0,
            h: 28.0,
            kind: ObstacleKind::Chimney,
        }];
        g.update(1.0 / 60.0);
        assert_eq!(g.state(), RunnerState::GameOver);
        let best = g.high_score();
        assert!(best >= s1);

        g.start_or_retry();
        assert_eq!(g.state(), RunnerState::Playing);
        assert_eq!(g.score(), 0);
        assert_eq!(g.high_score(), best);
    }
}
