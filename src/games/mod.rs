pub mod chess;
pub mod merge;
pub mod puzzle;
pub mod runner;

use std::time::Duration;

use winit::keyboard::Key;

use crate::gfx::canvas::Canvas;
use crate::gfx::text::TextRenderer;
use crate::save::{Reader, SaveError, Writer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameId {
    Runner = 0,
    Puzzle = 1,
    Merge = 2,
    Chess = 3,
}

impl GameId {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Runner),
            1 => Some(Self::Puzzle),
            2 => Some(Self::Merge),
            3 => Some(Self::Chess),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Runner => "Run",
            Self::Puzzle => "Puzzle",
            Self::Merge => "2048",
            Self::Chess => "Chess",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationMode {
    None,
    Slow(Duration),
    Active,
}

#[derive(Debug, Clone, Default)]
pub struct Header {
    pub primary: String,
    pub secondary: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct InputResult {
    pub request_save: bool,
    pub pointer_cursor: bool,
    pub request_pick_image: bool,
}

#[derive(Debug, Clone)]
pub enum InputEvent {
    KeyDown { key: Key, repeat: bool },
    KeyUp { key: Key },
    MouseDown { x: f32, y: f32 },
    MouseUp,
    MouseMove { x: f32, y: f32 },
    MouseLeave,
}

pub trait Game {
    #[cfg(debug_assertions)]
    fn id(&self) -> GameId;
    fn logical_size(&self) -> (u32, u32);
    fn update(&mut self, dt: f32);
    fn render(&self, canvas: &mut Canvas, text: &mut TextRenderer);
    fn input(&mut self, event: InputEvent) -> InputResult;
    fn animation_mode(&self) -> AnimationMode;
    fn pause(&mut self);
    fn resume(&mut self);
    fn is_paused(&self) -> bool;
    fn on_activate(&mut self) {}
    fn on_deactivate(&mut self) {}
    fn take_save_requested(&mut self) -> bool {
        false
    }
    fn header(&self) -> Header;
    fn save(&self, w: &mut Writer);
    fn load(&mut self, r: &mut Reader<'_>) -> Result<(), SaveError>;
}
