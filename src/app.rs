use std::num::NonZeroU32;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::platform::windows::{Color, CornerPreference, WindowAttributesExtWindows};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{CursorIcon, Window, WindowId, WindowLevel};

use crate::games::chess::ChessGame;
use crate::games::merge::MergeGame;
use crate::games::puzzle::PuzzleGame;
use crate::games::runner::RunnerGame;
use crate::games::{AnimationMode, Game, GameId, InputEvent, InputResult};
use crate::gfx::canvas::Canvas;
use crate::gfx::text::TextRenderer;
use crate::platform::win::{self, TrayMenuState, WinPlatform};
use crate::platform::{AppEvent, CustomImageOutcome};
use crate::save::{self, Reader, SaveError, Writer};
use crate::ui::chrome::{self, ChromeHit};
use crate::ui::theme;

#[cfg(debug_assertions)]
use crate::gfx::text::FontWeight;

pub struct App {
    launch_instant: Instant,
    start_hidden: bool,
    visible: bool,
    pinned: bool,
    ghost_mode: bool,
    opacity_pct: u8,
    autostart: bool,
    startup_logged: bool,
    dump_written: bool,
    perf_log_path: Option<String>,
    frame_times_ms: Vec<f32>,
    last_frame_start: Option<Instant>,
    last_tick: Instant,
    next_slow_tick: Instant,
    used_dwm_poll: bool,
    cursor_x: f32,
    cursor_y: f32,
    hover_chrome: Option<ChromeHit>,
    modifiers: ModifiersState,
    scale: f64,
    saved_pos: Option<(i32, i32)>,
    active_game: GameId,
    runner: RunnerGame,
    puzzle: PuzzleGame,
    merge: MergeGame,
    chess: ChessGame,
    canvas: Canvas,
    text: TextRenderer,
    window: Option<Rc<Window>>,
    _sb_ctx: Option<Context<Rc<Window>>>,
    surface: Option<Surface<Rc<Window>, Rc<Window>>>,
    platform: Option<WinPlatform>,
    menu_state: Arc<TrayMenuState>,
    import_in_progress: Arc<AtomicBool>,
    proxy: EventLoopProxy<AppEvent>,
    #[cfg(debug_assertions)]
    show_debug: bool,
}

impl App {
    pub fn new(
        launch_instant: Instant,
        start_hidden: bool,
        proxy: EventLoopProxy<AppEvent>,
    ) -> Self {
        let menu_state = Arc::new(TrayMenuState::default());
        let perf_log_path = std::env::var("FLOATPLAY_PERF_LOG").ok();

        let mut app = Self {
            launch_instant,
            start_hidden,
            visible: !start_hidden,
            pinned: true,
            ghost_mode: false,
            opacity_pct: 100,
            autostart: true,
            startup_logged: false,
            dump_written: false,
            perf_log_path,
            frame_times_ms: Vec::with_capacity(2048),
            last_frame_start: None,
            last_tick: Instant::now(),
            next_slow_tick: Instant::now() + Duration::from_millis(200),
            used_dwm_poll: false,
            cursor_x: 0.0,
            cursor_y: 0.0,
            hover_chrome: None,
            modifiers: ModifiersState::empty(),
            scale: 1.0,
            saved_pos: None,
            active_game: GameId::Runner,
            runner: RunnerGame::new(),
            puzzle: PuzzleGame::new(),
            merge: MergeGame::new(),
            chess: ChessGame::new(),
            canvas: Canvas::new(520, 180, 1.0),
            text: TextRenderer::new(),
            window: None,
            _sb_ctx: None,
            surface: None,
            platform: None,
            menu_state,
            import_in_progress: Arc::new(AtomicBool::new(false)),
            proxy,
            #[cfg(debug_assertions)]
            show_debug: false,
        };

        if let Some(path) = save::default_save_path()
            && path.exists()
            && let Err(err) = app.load_from_path(&path)
        {
            eprintln!("FloatPlay: ignoring invalid/old save ({err:?}), starting fresh.");
        }
        if app.autostart && should_sync_autostart() {
            let _ = win::ensure_autostart_enabled();
        }
        app.sync_menu_state();
        app
    }

    fn sync_menu_state(&self) {
        self.menu_state
            .visible
            .store(self.visible, Ordering::Relaxed);
        self.menu_state.pinned.store(self.pinned, Ordering::Relaxed);
        self.menu_state
            .ghost_mode
            .store(self.ghost_mode, Ordering::Relaxed);
        self.menu_state
            .opacity_pct
            .store(self.opacity_pct, Ordering::Relaxed);
        self.menu_state
            .active_game
            .store(self.active_game as u8, Ordering::Relaxed);
    }

    fn main_hwnd_raw(&self) -> isize {
        if let Some(w) = &self.window
            && let Ok(handle) = w.window_handle()
            && let RawWindowHandle::Win32(h) = handle.as_raw()
        {
            return h.hwnd.get();
        }
        0
    }

    fn sync_transparency(&self) {
        let hwnd = self.main_hwnd_raw();
        if hwnd != 0 {
            win::apply_transparency(hwnd, self.opacity_pct, self.ghost_mode);
        }
    }

    fn launch_image_worker(&self, mode_flag: &'static str, arg: String) {
        if self.import_in_progress.swap(true, Ordering::SeqCst) {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            self.import_in_progress.store(false, Ordering::SeqCst);
            let _ = self
                .proxy
                .send_event(AppEvent::CustomImageResult(CustomImageOutcome::Failed));
            return;
        };
        let busy = self.import_in_progress.clone();
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new()
            .name("floatplay-img-pick".into())
            .spawn(move || {
                let code = std::process::Command::new(exe)
                    .arg(mode_flag)
                    .arg(arg)
                    .status()
                    .ok()
                    .and_then(|s| s.code());
                busy.store(false, Ordering::SeqCst);
                let outcome = match code {
                    Some(0) => CustomImageOutcome::Loaded,
                    Some(2) => CustomImageOutcome::Cancelled,
                    _ => CustomImageOutcome::Failed,
                };
                let _ = proxy.send_event(AppEvent::CustomImageResult(outcome));
            });
        if spawned.is_err() {
            self.import_in_progress.store(false, Ordering::SeqCst);
        }
    }

    fn maybe_kick_chess_ai(&mut self) {
        if self.visible && self.active_game == GameId::Chess && self.chess.takes_pending_ai() {
            self.chess.maybe_spawn_ai(&self.proxy);
        }
    }

    fn handle_game_input_result(&mut self, res: InputResult) {
        if res.request_pick_image {
            self.launch_image_worker("--pick-image", self.main_hwnd_raw().to_string());
        }
        if res.request_save || self.active_game_mut().take_save_requested() {
            self.save_to_disk();
        }
        self.maybe_kick_chess_ai();
    }

    fn active_game_ref(&self) -> &dyn Game {
        match self.active_game {
            GameId::Runner => &self.runner,
            GameId::Puzzle => &self.puzzle,
            GameId::Merge => &self.merge,
            GameId::Chess => &self.chess,
        }
    }

    fn active_game_mut(&mut self) -> &mut dyn Game {
        match self.active_game {
            GameId::Runner => &mut self.runner,
            GameId::Puzzle => &mut self.puzzle,
            GameId::Merge => &mut self.merge,
            GameId::Chess => &mut self.chess,
        }
    }

    fn save_to_disk(&self) {
        if let Some(path) = save::default_save_path() {
            let _ = self.save_to_path(&path);
        }
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), SaveError> {
        let mut w = Writer::new();
        w.write_u8(self.active_game as u8);
        w.write_bool(self.pinned);
        if let Some((px, py)) = self.saved_pos {
            w.write_bool(true);
            w.write_i32(px);
            w.write_i32(py);
        } else {
            w.write_bool(false);
        }
        self.runner.save(&mut w);
        self.puzzle.save(&mut w);
        self.merge.save(&mut w);
        w.write_u8(self.opacity_pct);
        w.write_bool(self.ghost_mode);
        self.chess.save(&mut w);
        w.write_bool(self.autostart);
        save::save_atomic(path, &w.into_bytes())
    }

    pub fn load_from_path(&mut self, path: &Path) -> Result<(), SaveError> {
        let (version, payload) = save::load_file(path)?;
        let mut r = Reader::new(&payload);
        let game_byte = r.read_u8()?;
        let active_game = GameId::from_u8(game_byte).ok_or(SaveError::InvalidData)?;
        let pinned = r.read_bool()?;
        let has_pos = r.read_bool()?;
        let saved_pos = if has_pos {
            Some((r.read_i32()?, r.read_i32()?))
        } else {
            None
        };
        self.runner.load(&mut r)?;
        self.puzzle.load(&mut r)?;
        self.merge.load(&mut r)?;
        let (opacity_pct, ghost_mode) = if version >= 2 {
            let op = r.read_u8()?;
            let gh = r.read_bool()?;
            (op.clamp(20, 100), gh)
        } else {
            (100, false)
        };
        if version >= 3 {
            self.chess.load_versioned(&mut r, version)?;
        }
        let autostart = decode_autostart_flag(version, &mut r)?;
        self.active_game = active_game;
        self.pinned = pinned;
        self.saved_pos = saved_pos;
        self.opacity_pct = opacity_pct;
        self.ghost_mode = ghost_mode;
        self.autostart = autostart;
        Ok(())
    }

    fn set_visible(&mut self, show: bool) {
        if self.visible == show {
            if show && let Some(w) = &self.window {
                w.focus_window();
            }
            return;
        }
        self.visible = show;
        self.sync_menu_state();
        if show {
            self.active_game_mut().on_activate();
            self.maybe_kick_chess_ai();
            self.last_tick = Instant::now();
            self.render_current();
            if let Some(w) = &self.window {
                w.set_visible(true);
                if !self.ghost_mode {
                    w.focus_window();
                }
            }
            if self.ghost_mode || self.opacity_pct < 100 {
                self.sync_transparency();
            }
        } else {
            self.runner.pause();
            self.puzzle.pause();
            self.puzzle.on_deactivate();
            self.chess.on_deactivate();
            self.save_to_disk();
            if let Some(w) = &self.window {
                w.set_visible(false);
            }
        }
    }

    fn switch_game(&mut self, next: GameId) {
        if self.active_game == next {
            return;
        }
        self.active_game_mut().pause();
        self.active_game_mut().on_deactivate();
        self.active_game = next;
        self.active_game_mut().on_activate();
        self.maybe_kick_chess_ai();
        self.sync_menu_state();

        let (lw, lh) = self.active_game_ref().logical_size();
        if let Some(w) = &self.window {
            let _ = w.request_inner_size(LogicalSize::new(f64::from(lw), f64::from(lh)));
            clamp_window_to_monitor(w, lw, lh, self.scale);
        }
        self.last_tick = Instant::now();
        self.render_current();
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn toggle_pin(&mut self) {
        self.pinned = !self.pinned;
        self.sync_menu_state();
        if let Some(w) = &self.window {
            w.set_window_level(if self.pinned {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            });
            w.request_redraw();
        }
        if self.ghost_mode || self.opacity_pct < 100 {
            self.sync_transparency();
        }
    }

    fn update_cursor(&self, pointer: bool) {
        if let Some(w) = &self.window {
            w.set_cursor(if pointer {
                CursorIcon::Pointer
            } else {
                CursorIcon::Default
            });
        }
    }

    fn render_into_canvas(&mut self) {
        let header = self.active_game_ref().header();
        let paused = self.active_game_ref().is_paused();
        let active_game = self.active_game;
        let pinned = self.pinned;
        let ghost_mode = self.ghost_mode;
        let opacity_pct = self.opacity_pct;
        let hover = self.hover_chrome;

        self.canvas.clear(theme::BG);
        match active_game {
            GameId::Runner => self.runner.render(&mut self.canvas, &mut self.text),
            GameId::Puzzle => self.puzzle.render(&mut self.canvas, &mut self.text),
            GameId::Merge => self.merge.render(&mut self.canvas, &mut self.text),
            GameId::Chess => self.chess.render(&mut self.canvas, &mut self.text),
        }
        chrome::render_chrome(
            &mut self.canvas,
            &mut self.text,
            active_game,
            pinned,
            paused,
            ghost_mode,
            opacity_pct,
            hover,
            &header,
        );

        #[cfg(debug_assertions)]
        if self.show_debug {
            self.render_debug_overlay();
        }
    }

    #[cfg(debug_assertions)]
    fn render_debug_overlay(&mut self) {
        let ram_mb = win::private_memory_bytes() as f64 / (1024.0 * 1024.0);
        let (p50, p99, fps) = compute_frame_stats(&self.frame_times_ms);
        let msg = format!("{fps:.0}fps p50:{p50:.1}ms p99:{p99:.1}ms {ram_mb:.1}MB");
        self.canvas
            .fill_rounded_rect_alpha(8.0, 36.0, 210.0, 18.0, 4.0, 0x000A_0A0C, 215);
        self.text.draw(
            &mut self.canvas,
            &msg,
            12.0,
            39.0,
            9.5,
            FontWeight::Regular,
            theme::GREEN,
            255,
        );
    }

    fn render_current(&mut self) {
        let Some(w) = self.window.clone() else {
            return;
        };
        let phys = w.inner_size();
        if phys.width == 0 || phys.height == 0 {
            return;
        }
        let (Some(nw), Some(nh)) = (NonZeroU32::new(phys.width), NonZeroU32::new(phys.height))
        else {
            return;
        };

        self.canvas
            .resize(phys.width, phys.height, self.scale as f32);
        self.render_into_canvas();

        if !self.dump_written {
            self.dump_written = true;
            if let Ok(path) = std::env::var("FLOATPLAY_DUMP") {
                let _ = self.canvas.write_bmp(Path::new(&path));
            }
        }

        if let Some(surface) = &mut self.surface
            && surface.resize(nw, nh).is_ok()
            && let Ok(mut buf) = surface.buffer_mut()
        {
            let src = self.canvas.pixels();
            if buf.len() == src.len() {
                buf.copy_from_slice(src);
            }
            let _ = buf.present();
        }
    }

    fn write_perf_log(&self) {
        if let Some(path) = &self.perf_log_path {
            let (p50, p99, fps) = compute_frame_stats(&self.frame_times_ms);
            let line = format!(
                "frames={} fps={:.1} p50_ms={:.2} p99_ms={:.2}\n",
                self.frame_times_ms.len(),
                fps,
                p50,
                p99
            );
            let _ = std::fs::write(path, line);
        }
    }
}

fn compute_frame_stats(samples: &[f32]) -> (f32, f32, f32) {
    if samples.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let p50 = sorted[sorted.len() / 2];
    let p99_idx = ((sorted.len() as f32 * 0.99).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    let p99 = sorted[p99_idx];
    let avg = sorted.iter().sum::<f32>() / sorted.len() as f32;
    let fps = if avg > 0.0 { 1000.0 / avg } else { 0.0 };
    (p50, p99, fps)
}

fn clamp_window_to_monitor(window: &Window, logical_w: u32, logical_h: u32, scale: f64) {
    let Some(monitor) = window
        .current_monitor()
        .or_else(|| window.primary_monitor())
    else {
        return;
    };
    let mpos = monitor.position();
    let msize = monitor.size();
    let w_phys = (f64::from(logical_w) * scale).round() as i32;
    let h_phys = (f64::from(logical_h) * scale).round() as i32;
    let Ok(cur) = window.outer_position() else {
        return;
    };
    let max_x = mpos.x + (msize.width as i32 - w_phys).max(0);
    let max_y = mpos.y + (msize.height as i32 - h_phys).max(0);
    let nx = cur.x.clamp(mpos.x, max_x);
    let ny = cur.y.clamp(mpos.y, max_y);
    if nx != cur.x || ny != cur.y {
        window.set_outer_position(PhysicalPosition::new(nx, ny));
    }
}

fn clamp_saved_position(
    window: &Window,
    pos: (i32, i32),
    size: PhysicalSize<u32>,
) -> PhysicalPosition<i32> {
    if let Some(monitor) = window.primary_monitor() {
        let mpos = monitor.position();
        let msize = monitor.size();
        let max_x = mpos.x + (msize.width as i32 - size.width as i32).max(0);
        let max_y = mpos.y + (msize.height as i32 - size.height as i32).max(0);
        PhysicalPosition::new(pos.0.clamp(mpos.x, max_x), pos.1.clamp(mpos.y, max_y))
    } else {
        PhysicalPosition::new(pos.0, pos.1)
    }
}

impl ApplicationHandler<AppEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let (lw, lh) = self.active_game_ref().logical_size();
        let level = if self.pinned {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };

        let attrs = Window::default_attributes()
            .with_title("FloatPlay")
            .with_decorations(false)
            .with_resizable(false)
            .with_window_level(level)
            .with_skip_taskbar(true)
            .with_drag_and_drop(true)
            .with_undecorated_shadow(false)
            .with_corner_preference(CornerPreference::Round)
            .with_border_color(Some(Color::from_rgb(0x33, 0x3B, 0x52)))
            .with_inner_size(LogicalSize::new(f64::from(lw), f64::from(lh)))
            .with_visible(false);

        let window = Rc::new(event_loop.create_window(attrs).expect("create window"));
        self.scale = window.scale_factor();

        let wsize = window.outer_size();
        if let Some(pos) = self.saved_pos {
            window.set_outer_position(clamp_saved_position(&window, pos, wsize));
        } else if let Some(monitor) = window
            .current_monitor()
            .or_else(|| window.primary_monitor())
        {
            let mpos = monitor.position();
            let msize = monitor.size();
            let x = mpos.x + (msize.width as i32 - wsize.width as i32) / 2;
            let y = mpos.y + (msize.height as i32 - wsize.height as i32) / 2;
            window.set_outer_position(PhysicalPosition::new(x, y));
        }

        if let Ok(handle) = window.window_handle()
            && let RawWindowHandle::Win32(h) = handle.as_raw()
        {
            win::apply_window_style(h.hwnd.get());
        }

        let ctx = Context::new(window.clone()).expect("softbuffer context");
        let surface = Surface::new(&ctx, window.clone()).expect("softbuffer surface");
        let platform = WinPlatform::new(self.proxy.clone(), self.menu_state.clone()).ok();

        self.window = Some(window.clone());
        self._sb_ctx = Some(ctx);
        self.surface = Some(surface);
        self.platform = platform;

        if !self.start_hidden {
            self.active_game_mut().on_activate();
            self.maybe_kick_chess_ai();
            self.render_current();
            window.set_visible(true);
            if self.ghost_mode || self.opacity_pct < 100 {
                self.sync_transparency();
            }
            if !self.startup_logged {
                self.startup_logged = true;
                if let Ok(path) = std::env::var("FLOATPLAY_STARTUP_LOG") {
                    let ms = self.launch_instant.elapsed().as_secs_f64() * 1000.0;
                    let _ = std::fs::write(path, format!("{ms:.2}\n"));
                }
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::ToggleVisible => {
                let next = !self.visible;
                self.set_visible(next);
            }
            AppEvent::ShowWindow => {
                self.set_visible(true);
            }
            AppEvent::SelectGame(idx) => {
                if let Some(id) = GameId::from_u8(idx) {
                    self.switch_game(id);
                    self.set_visible(true);
                }
            }
            AppEvent::TogglePin => {
                self.toggle_pin();
            }
            AppEvent::ToggleGhostMode => {
                self.ghost_mode = !self.ghost_mode;
                self.sync_menu_state();
                self.sync_transparency();
                self.save_to_disk();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            AppEvent::SetOpacity(pct) => {
                self.opacity_pct = pct.clamp(20, 100);
                self.sync_menu_state();
                self.sync_transparency();
                self.save_to_disk();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            AppEvent::ToggleAutostart => {
                let next = !win::is_autostart_enabled();
                if win::set_autostart(next).is_ok() {
                    self.autostart = next;
                    self.save_to_disk();
                }
            }
            AppEvent::ChoosePuzzleImage => {
                self.launch_image_worker("--pick-image", self.main_hwnd_raw().to_string());
            }
            AppEvent::CustomImageResult(outcome) => match outcome {
                CustomImageOutcome::Loaded => {
                    self.switch_game(GameId::Puzzle);
                    self.puzzle.on_custom_image_loaded();
                    if !self.visible {
                        self.set_visible(true);
                    }
                    self.save_to_disk();
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
                CustomImageOutcome::Cancelled => {
                    if self.visible
                        && let Some(w) = &self.window
                    {
                        w.request_redraw();
                    }
                }
                CustomImageOutcome::Failed => {
                    self.switch_game(GameId::Puzzle);
                    self.puzzle.show_toast("Could not load image");
                    if !self.visible {
                        self.set_visible(true);
                    }
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            },
            AppEvent::ChessAiResult {
                generation,
                best_move,
                tt,
            } => {
                self.chess.apply_ai_result(generation, best_move, tt);
                if self.chess.take_save_requested() {
                    self.save_to_disk();
                }
                if self.visible
                    && let Some(w) = &self.window
                {
                    w.request_redraw();
                }
            }
            AppEvent::ChessMateResult {
                generation,
                result,
                tt,
            } => {
                self.chess.apply_mate_result(generation, result, tt);
                if self.chess.take_save_requested() {
                    self.save_to_disk();
                }
                if self.visible
                    && let Some(w) = &self.window
                {
                    w.request_redraw();
                }
            }
            AppEvent::SaveAndQuit => {
                self.save_to_disk();
                self.write_perf_log();
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                self.set_visible(false);
            }
            WindowEvent::Resized(_) => {
                if self.visible {
                    self.render_current();
                }
            }
            WindowEvent::Moved(pos) => {
                self.saved_pos = Some((pos.x, pos.y));
            }
            WindowEvent::Focused(false) => {
                self.runner.pause();
                self.puzzle.pause();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale = scale_factor;
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                if !self.visible {
                    return;
                }
                let frame_start = Instant::now();
                let dt = (frame_start - self.last_tick).as_secs_f32();
                self.last_tick = frame_start;

                let anim = self.active_game_ref().animation_mode();
                if anim != AnimationMode::None {
                    self.active_game_mut().update(dt);
                }
                if self.active_game_mut().take_save_requested() {
                    self.save_to_disk();
                }

                self.render_current();

                if self.active_game_ref().animation_mode() == AnimationMode::Active {
                    if let Some(prev) = self.last_frame_start {
                        let ms = (frame_start - prev).as_secs_f32() * 1000.0;
                        if self.frame_times_ms.len() < 4096 {
                            self.frame_times_ms.push(ms);
                        }
                    }
                    self.last_frame_start = Some(frame_start);
                    let flushed = win::dwm_flush();
                    let elapsed = frame_start.elapsed();
                    self.used_dwm_poll = flushed && elapsed >= Duration::from_millis(4);
                } else {
                    self.last_frame_start = None;
                    self.used_dwm_poll = false;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_x = (position.x / self.scale) as f32;
                self.cursor_y = (position.y / self.scale) as f32;
                let hit = chrome::hit_test(self.cursor_x, self.cursor_y);
                let prev_hover = self.hover_chrome;
                self.hover_chrome = if hit == ChromeHit::Content {
                    None
                } else {
                    Some(hit)
                };

                let (cx, cy) = (self.cursor_x, self.cursor_y);
                let pointer = if chrome::is_interactive_hit(hit) {
                    self.active_game_mut().input(InputEvent::MouseLeave);
                    true
                } else {
                    let res = self
                        .active_game_mut()
                        .input(InputEvent::MouseMove { x: cx, y: cy });
                    res.pointer_cursor
                };
                self.update_cursor(pointer);

                if (prev_hover != self.hover_chrome
                    || self.active_game_ref().animation_mode() == AnimationMode::None)
                    && let Some(w) = &self.window
                {
                    w.request_redraw();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.hover_chrome = None;
                self.active_game_mut().input(InputEvent::MouseLeave);
                self.update_cursor(false);
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => {
                    let hit = chrome::hit_test(self.cursor_x, self.cursor_y);
                    match hit {
                        ChromeHit::Red => self.set_visible(false),
                        ChromeHit::Yellow => {
                            if self.active_game_ref().is_paused() {
                                self.active_game_mut().resume();
                                self.maybe_kick_chess_ai();
                            } else {
                                self.active_game_mut().pause();
                            }
                            self.last_tick = Instant::now();
                            if let Some(w) = &self.window {
                                w.request_redraw();
                            }
                        }
                        ChromeHit::Green => self.toggle_pin(),
                        ChromeHit::Tab(id) => self.switch_game(id),
                        ChromeHit::DragBar => {
                            if let Some(w) = &self.window {
                                let _ = w.drag_window();
                            }
                        }
                        ChromeHit::Content => {
                            let (cx, cy) = (self.cursor_x, self.cursor_y);
                            let res = self
                                .active_game_mut()
                                .input(InputEvent::MouseDown { x: cx, y: cy });
                            self.handle_game_input_result(res);
                            self.last_tick = Instant::now();
                            if let Some(w) = &self.window {
                                w.request_redraw();
                            }
                        }
                    }
                }
                ElementState::Released => {
                    let res = self.active_game_mut().input(InputEvent::MouseUp);
                    self.handle_game_input_result(res);
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            },
            WindowEvent::HoveredFile(_) => {
                if self.visible && self.active_game == GameId::Puzzle {
                    self.puzzle.set_drop_hover(true);
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::HoveredFileCancelled => {
                self.puzzle.set_drop_hover(false);
                if self.visible
                    && self.active_game == GameId::Puzzle
                    && let Some(w) = &self.window
                {
                    w.request_redraw();
                }
            }
            WindowEvent::DroppedFile(path) => {
                self.puzzle.set_drop_hover(false);
                if self.visible {
                    self.launch_image_worker("--import-image", path.to_string_lossy().into_owned());
                }
            }
            WindowEvent::KeyboardInput { event, .. } => match event.state {
                ElementState::Pressed => {
                    if self.modifiers.control_key()
                        && matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("q"))
                    {
                        self.save_to_disk();
                        self.write_perf_log();
                        event_loop.exit();
                        return;
                    }
                    match &event.logical_key {
                        Key::Named(NamedKey::Escape) => {
                            self.set_visible(false);
                            return;
                        }
                        Key::Character(c) if c == "1" && !event.repeat => {
                            self.switch_game(GameId::Runner);
                            return;
                        }
                        Key::Character(c) if c == "2" && !event.repeat => {
                            self.switch_game(GameId::Puzzle);
                            return;
                        }
                        Key::Character(c) if c == "3" && !event.repeat => {
                            self.switch_game(GameId::Merge);
                            return;
                        }
                        Key::Character(c) if c == "4" && !event.repeat => {
                            self.switch_game(GameId::Chess);
                            return;
                        }
                        #[cfg(debug_assertions)]
                        Key::Named(NamedKey::F3) if !event.repeat => {
                            self.show_debug = !self.show_debug;
                            if let Some(w) = &self.window {
                                w.request_redraw();
                            }
                            return;
                        }
                        _ => {}
                    }
                    let res = self.active_game_mut().input(InputEvent::KeyDown {
                        key: event.logical_key,
                        repeat: event.repeat,
                    });
                    self.handle_game_input_result(res);
                    self.last_tick = Instant::now();
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
                ElementState::Released => {
                    self.active_game_mut().input(InputEvent::KeyUp {
                        key: event.logical_key,
                    });
                }
            },
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !self.visible {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        match self.active_game_ref().animation_mode() {
            AnimationMode::None => {
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            AnimationMode::Slow(interval) => {
                let now = Instant::now();
                if now >= self.next_slow_tick {
                    self.next_slow_tick = now + interval;
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
                event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_slow_tick));
            }
            AnimationMode::Active => {
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
                if self.used_dwm_poll {
                    event_loop.set_control_flow(ControlFlow::Poll);
                } else {
                    event_loop.set_control_flow(ControlFlow::WaitUntil(
                        Instant::now() + Duration::from_millis(16),
                    ));
                }
            }
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.save_to_disk();
        self.write_perf_log();
    }
}

#[cfg(debug_assertions)]
pub fn dump_all_states(dir: &Path) -> std::io::Result<()> {
    use crate::games::runner::RunnerState;
    std::fs::create_dir_all(dir)?;
    let mut text = TextRenderer::new();

    for &(scale, tag) in &[(1.0f32, "100"), (1.5f32, "150")] {
        // 1. Runner states
        for (name, st) in [
            ("runner_idle", RunnerState::Idle),
            ("runner_play", RunnerState::Playing),
            ("runner_paused", RunnerState::Paused),
            ("runner_gameover", RunnerState::GameOver),
        ] {
            let mut g = RunnerGame::new();
            g.debug_preset(st);
            render_one_dump(
                &g,
                true,
                false,
                100,
                Some(ChromeHit::Tab(GameId::Runner)),
                scale,
                &mut text,
                &dir.join(format!("{name}_{tag}.bmp")),
            )?;
        }

        let mut g_ghost = RunnerGame::new();
        g_ghost.debug_preset(RunnerState::Playing);
        render_one_dump(
            &g_ghost,
            true,
            true,
            45,
            None,
            scale,
            &mut text,
            &dir.join(format!("runner_ghost_{tag}.bmp")),
        )?;

        // 2. Puzzle states
        let mut p_play = PuzzleGame::new();
        p_play.debug_preset(false, false, 4);
        render_one_dump(
            &p_play,
            true,
            false,
            100,
            None,
            scale,
            &mut text,
            &dir.join(format!("puzzle_4x4_{tag}.bmp")),
        )?;

        let mut p_peek = PuzzleGame::new();
        p_peek.debug_preset(false, true, 4);
        render_one_dump(
            &p_peek,
            true,
            false,
            100,
            None,
            scale,
            &mut text,
            &dir.join(format!("puzzle_peek_{tag}.bmp")),
        )?;

        let mut p_solved = PuzzleGame::new();
        p_solved.debug_preset(true, false, 4);
        render_one_dump(
            &p_solved,
            true,
            false,
            100,
            None,
            scale,
            &mut text,
            &dir.join(format!("puzzle_solved_{tag}.bmp")),
        )?;

        let mut p_custom = PuzzleGame::new();
        p_custom.debug_preset_custom();
        render_one_dump(
            &p_custom,
            true,
            false,
            100,
            None,
            scale,
            &mut text,
            &dir.join(format!("puzzle_custom_{tag}.bmp")),
        )?;

        let mut p_drop = PuzzleGame::new();
        p_drop.debug_preset(false, false, 4);
        p_drop.debug_set_drop_hover(true);
        render_one_dump(
            &p_drop,
            true,
            false,
            100,
            None,
            scale,
            &mut text,
            &dir.join(format!("puzzle_drop_{tag}.bmp")),
        )?;

        // 3. Merge states
        let mut m_play = MergeGame::new();
        m_play.debug_preset(false, false);
        render_one_dump(
            &m_play,
            true,
            false,
            100,
            Some(ChromeHit::Red),
            scale,
            &mut text,
            &dir.join(format!("merge_play_{tag}.bmp")),
        )?;

        let mut m_won = MergeGame::new();
        m_won.debug_preset(true, false);
        render_one_dump(
            &m_won,
            true,
            false,
            100,
            None,
            scale,
            &mut text,
            &dir.join(format!("merge_2048_{tag}.bmp")),
        )?;

        let mut m_over = MergeGame::new();
        m_over.debug_preset(false, true);
        render_one_dump(
            &m_over,
            false,
            false,
            100,
            None,
            scale,
            &mut text,
            &dir.join(format!("merge_gameover_{tag}.bmp")),
        )?;

        // 4. Chess states
        let mut c_ai = ChessGame::new();
        c_ai.debug_preset_ai();
        render_one_dump(
            &c_ai,
            true,
            false,
            100,
            None,
            scale,
            &mut text,
            &dir.join(format!("chess_ai_{tag}.bmp")),
        )?;

        let mut c_promo = ChessGame::new();
        c_promo.debug_preset_promo();
        render_one_dump(
            &c_promo,
            true,
            false,
            100,
            None,
            scale,
            &mut text,
            &dir.join(format!("chess_promo_{tag}.bmp")),
        )?;

        let mut c_mate = ChessGame::new();
        c_mate.debug_preset_mate(1);
        render_one_dump(
            &c_mate,
            true,
            false,
            100,
            None,
            scale,
            &mut text,
            &dir.join(format!("chess_mate_{tag}.bmp")),
        )?;
    }
    Ok(())
}

#[cfg(debug_assertions)]
#[allow(clippy::too_many_arguments)]
fn render_one_dump(
    game: &dyn Game,
    pinned: bool,
    ghost_mode: bool,
    opacity_pct: u8,
    hover: Option<ChromeHit>,
    scale: f32,
    text: &mut TextRenderer,
    path: &Path,
) -> std::io::Result<()> {
    let (lw, lh) = game.logical_size();
    let pw = (lw as f32 * scale).round() as u32;
    let ph = (lh as f32 * scale).round() as u32;
    let mut canvas = Canvas::new(pw, ph, scale);
    canvas.clear(theme::BG);
    game.render(&mut canvas, text);
    let header = game.header();
    chrome::render_chrome(
        &mut canvas,
        text,
        game.id(),
        pinned,
        game.is_paused(),
        ghost_mode,
        opacity_pct,
        hover,
        &header,
    );
    canvas.write_bmp(path)
}

fn should_sync_autostart() -> bool {
    !cfg!(test)
        && std::env::var_os("FLOATPLAY_NO_AUTOSTART").is_none()
        && std::env::var_os("FLOATPLAY_PERF_LOG").is_none()
        && std::env::var_os("FLOATPLAY_STARTUP_LOG").is_none()
        && std::env::var_os("FLOATPLAY_DUMP").is_none()
}

fn decode_autostart_flag(version: u16, r: &mut Reader<'_>) -> Result<bool, SaveError> {
    if version >= 5 {
        r.read_bool()
    } else {
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::event_loop::EventLoop;

    #[test]
    fn app_state_save_load_roundtrip_and_corrupt_fallback() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("floatplay_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let save_path = dir.join("state.bin");

        // Save modified states without needing an event loop
        let mut r = RunnerGame::new();
        r.start_or_retry();
        for _ in 0..45 {
            r.update(1.0 / 60.0);
        }
        let r_score = r.score();

        let mut p = PuzzleGame::new();
        p.input(InputEvent::MouseDown { x: 40.0, y: 80.0 }); // initializes & may slide
        p.slide_at_index(14);
        let p_board = {
            let mut w = Writer::new();
            p.save(&mut w);
            w.into_bytes()
        };

        let mut m = MergeGame::new();
        m.make_move(crate::games::merge::Dir::Left);
        m.make_move(crate::games::merge::Dir::Down);
        let m_board = *m.board();
        let m_score = m.score();

        let mut c = ChessGame::new();
        c.load_mate_puzzle(3);
        let c_bytes = {
            let mut cw = Writer::new();
            c.save(&mut cw);
            cw.into_bytes()
        };

        let mut w = Writer::new();
        w.write_u8(GameId::Chess as u8);
        w.write_bool(false);
        w.write_bool(true);
        w.write_i32(120);
        w.write_i32(240);
        r.save(&mut w);
        p.save(&mut w);
        m.save(&mut w);
        w.write_u8(50);
        w.write_bool(true);
        c.save(&mut w);
        w.write_bool(false);
        save::save_atomic(&save_path, &w.into_bytes()).unwrap();

        // Read back into fresh game instances via Reader
        let (ver, payload) = save::load_file(&save_path).unwrap();
        assert_eq!(ver, save::SAVE_VERSION);
        let mut rd = Reader::new(&payload);
        assert_eq!(GameId::from_u8(rd.read_u8().unwrap()), Some(GameId::Chess));
        assert!(!rd.read_bool().unwrap());
        assert!(rd.read_bool().unwrap());
        assert_eq!(rd.read_i32().unwrap(), 120);
        assert_eq!(rd.read_i32().unwrap(), 240);

        let mut r2 = RunnerGame::new();
        r2.load(&mut rd).unwrap();
        assert_eq!(r2.score(), r_score);
        // Must reload into Paused state so cat never auto-runs into an obstacle
        assert!(r2.is_paused());

        let mut p2 = PuzzleGame::new();
        p2.load(&mut rd).unwrap();
        let mut w2 = Writer::new();
        p2.save(&mut w2);
        assert_eq!(w2.into_bytes(), p_board);

        let mut m2 = MergeGame::new();
        m2.load(&mut rd).unwrap();
        assert_eq!(*m2.board(), m_board);
        assert_eq!(m2.score(), m_score);
        assert_eq!(rd.read_u8().unwrap(), 50);
        assert!(rd.read_bool().unwrap());

        let mut c2 = ChessGame::new();
        c2.load(&mut rd).unwrap();
        let mut cw2 = Writer::new();
        c2.save(&mut cw2);
        assert_eq!(cw2.into_bytes(), c_bytes);
        assert!(!decode_autostart_flag(ver, &mut rd).unwrap());
        assert_eq!(rd.remaining(), 0);

        // Corrupt file on disk -> load_file fails safely
        let mut raw = std::fs::read(&save_path).unwrap();
        raw[12] ^= 0x55;
        std::fs::write(&save_path, &raw).unwrap();
        assert_eq!(
            save::load_file(&save_path),
            Err(SaveError::ChecksumMismatch)
        );

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::marker::PhantomData::<EventLoop<AppEvent>>;
    }

    #[test]
    fn v4_save_defaults_autostart_to_true_and_v5_persists_opt_out() {
        // Legacy v4 envelope (no trailing autostart bool) defaults autostart to true.
        let payload_v4 = [42u8];
        let mut raw_v4 = Vec::new();
        raw_v4.extend_from_slice(b"FPLY");
        raw_v4.extend_from_slice(&4u16.to_le_bytes());
        raw_v4.extend_from_slice(&(payload_v4.len() as u32).to_le_bytes());
        raw_v4.extend_from_slice(&payload_v4);
        let mut hash: u32 = 0x811C_9DC5;
        for &b in &raw_v4[4..] {
            hash ^= u32::from(b);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        raw_v4.extend_from_slice(&hash.to_le_bytes());

        let (ver4, dec4) = save::decode_envelope(&raw_v4).unwrap();
        assert_eq!(ver4, 4);
        let mut r4 = Reader::new(dec4);
        assert_eq!(r4.read_u8().unwrap(), 42);
        assert!(decode_autostart_flag(ver4, &mut r4).unwrap());
        assert_eq!(r4.remaining(), 0);

        // Current v5 envelope persists user opt-out (false).
        let mut w5 = Writer::new();
        w5.write_u8(42);
        w5.write_bool(false);
        let raw_v5 = save::encode_envelope(&w5.into_bytes());
        let (ver5, dec5) = save::decode_envelope(&raw_v5).unwrap();
        assert_eq!(ver5, 5);
        let mut r5 = Reader::new(dec5);
        assert_eq!(r5.read_u8().unwrap(), 42);
        assert!(!decode_autostart_flag(ver5, &mut r5).unwrap());
        assert_eq!(r5.remaining(), 0);
    }
}
