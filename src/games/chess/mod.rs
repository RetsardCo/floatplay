pub mod ai;
pub mod board;
pub mod book;
pub mod pieces;
pub mod puzzles;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use winit::event_loop::EventLoopProxy;
use winit::keyboard::{Key, NamedKey};

#[cfg(debug_assertions)]
use crate::games::GameId;
use crate::games::{AnimationMode, Game, Header, InputEvent, InputResult};
use crate::gfx::canvas::Canvas;
use crate::gfx::text::{FontWeight, TextRenderer};
use crate::platform::{AppEvent, ChessMateResult};
use crate::rng::Rng;
use crate::save::{Reader, SaveError, Writer};
use crate::ui::chrome::TITLEBAR_H;
use crate::ui::theme;

use self::ai::{Difficulty, MateBudget, TranspositionTable};
use self::board::{Board, Color, Move, PieceKind, START_FEN};
use self::puzzles::{CustomPuzzle, MATE_PUZZLES, load_custom_puzzles_from_path, puzzle_key};

pub const CHESS_W: u32 = 376;
pub const CHESS_H: u32 = 436;

const BOARD_X: f32 = 16.0;
const BOARD_Y: f32 = 38.0;
const BOARD_W: f32 = 344.0;
const SQUARE: f32 = 43.0; // 8 * 43 = 344
const BOARD_CX: f32 = BOARD_X + BOARD_W * 0.5;
const BOARD_CY: f32 = BOARD_Y + BOARD_W * 0.5;

const CTRL_Y: f32 = 403.0;
const CTRL_H: f32 = 26.0;

const LIGHT_SQ: u32 = 0x00CB_D5E6;
const DARK_SQ: u32 = 0x004E_627A;
const GLIDE_SECS: f32 = 0.12;
const TOAST_SECS: f32 = 1.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ChessMode {
    Ai = 0,
    Mate = 1,
}

impl ChessMode {
    fn from_u8(v: u8) -> Self {
        if v == 1 { Self::Mate } else { Self::Ai }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MateFailReason {
    OutOfMoves(u8),
    Stalemate,
    Checkmated,
    Draw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GameOutcome {
    Checkmate(Color), // winner
    Stalemate,
    FiftyMoveDraw,
    InsufficientMaterial,
    ThreefoldRepetition,
    MateSolved,
    MateFailed(MateFailReason),
}

impl GameOutcome {
    fn title(self, human: Color) -> &'static str {
        match self {
            Self::Checkmate(winner) => {
                if winner == human {
                    "Checkmate · You Win!"
                } else {
                    "Checkmate · AI Wins"
                }
            }
            Self::Stalemate => "Draw · Stalemate",
            Self::FiftyMoveDraw => "Draw · 50-Move Rule",
            Self::InsufficientMaterial => "Draw · Insufficient Material",
            Self::ThreefoldRepetition => "Draw · Repetition",
            Self::MateSolved => "Puzzle Solved!",
            Self::MateFailed(MateFailReason::OutOfMoves(_)) => "Not Mate",
            Self::MateFailed(MateFailReason::Stalemate) => "Stalemate",
            Self::MateFailed(MateFailReason::Checkmated) => "Checkmated",
            Self::MateFailed(MateFailReason::Draw) => "Draw",
        }
    }

    fn is_win(self, human: Color) -> bool {
        matches!(self, Self::MateSolved) || matches!(self, Self::Checkmate(w) if w == human)
    }
}

struct GlideAnim {
    from_sq: u8,
    to_sq: u8,
    color: Color,
    kind: PieceKind,
    elapsed: f32,
}

struct DragState {
    from_sq: u8,
    start_x: f32,
    start_y: f32,
    cur_x: f32,
    cur_y: f32,
    active_drag: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChessHover {
    Square(u8),
    ModeAi,
    ModeMate,
    Difficulty,
    FlipSide,
    PrevPuzzle,
    NextPuzzle,
    MateTier,
    Hint,
    Undo,
    NewOrNext,
    BannerSecondary,
    BannerPrimary,
    Promo(PieceKind),
}

#[derive(Debug, Clone, Copy)]
enum PendingMateJob {
    Reply { rem_after: u8 },
    Hint { rem_moves: u8 },
}

#[derive(Clone, Copy)]
struct PuzzleView<'a> {
    title: &'a str,
    fen: &'a str,
    mate_in: u8,
    is_custom: bool,
    key: u64,
}

pub struct ChessGame {
    mode: ChessMode,
    difficulty: Difficulty,
    player_is_white: bool,
    puzzle_idx: usize,
    puzzle_side: Color,
    solved_keys: Vec<u64>,
    custom_puzzles: Vec<CustomPuzzle>,
    custom_stamp: Option<(u64, Option<SystemTime>)>,
    mate_step: u8,

    start_fen: String,
    board: Board,
    moves: Vec<Move>,
    hash_history: Vec<u64>,
    last_move: Option<Move>,
    outcome: Option<GameOutcome>,

    selected: Option<u8>,
    legal_from_sel: Vec<Move>,
    hint: Option<(u8, u8)>,
    pending_promo: Option<(u8, u8)>,
    drag: Option<DragState>,
    glide: Option<GlideAnim>,
    toast: Option<(String, f32)>,
    hover: Option<ChessHover>,
    paused: bool,
    active: bool,

    tt: Option<Box<TranspositionTable>>,
    ai_cancel: Arc<AtomicBool>,
    ai_thinking: bool,
    pending_ai_spawn: bool,
    pending_mate_job: Option<PendingMateJob>,
    pending_mate_reply: Option<(Move, f32)>,
    generation: u64,
    rng: Rng,
    save_requested: bool,
}

impl ChessGame {
    pub fn new() -> Self {
        let mut g = Self {
            mode: ChessMode::Ai,
            difficulty: Difficulty::Med,
            player_is_white: true,
            puzzle_idx: 0,
            puzzle_side: Color::White,
            solved_keys: Vec::new(),
            custom_puzzles: Vec::new(),
            custom_stamp: None,
            mate_step: 0,
            start_fen: START_FEN.to_string(),
            board: Board::startpos(),
            moves: Vec::new(),
            hash_history: Vec::new(),
            last_move: None,
            outcome: None,
            selected: None,
            legal_from_sel: Vec::new(),
            hint: None,
            pending_promo: None,
            drag: None,
            glide: None,
            toast: None,
            hover: None,
            paused: false,
            active: false,
            tt: None,
            ai_cancel: Arc::new(AtomicBool::new(false)),
            ai_thinking: false,
            pending_ai_spawn: false,
            pending_mate_job: None,
            pending_mate_reply: None,
            generation: 1,
            rng: Rng::from_time(),
            save_requested: false,
        };
        g.hash_history.push(g.board.hash);
        if !cfg!(test) {
            g.refresh_custom_puzzles();
        }
        g
    }

    fn total_puzzles(&self) -> usize {
        MATE_PUZZLES.len() + self.custom_puzzles.len()
    }

    fn puzzle_at(&self, idx: usize) -> PuzzleView<'_> {
        let clamped = idx.min(self.total_puzzles().saturating_sub(1));
        if clamped < MATE_PUZZLES.len() {
            let p = &MATE_PUZZLES[clamped];
            PuzzleView {
                title: p.title,
                fen: p.fen,
                mate_in: p.mate_in,
                is_custom: false,
                key: puzzle_key(p.fen, p.mate_in),
            }
        } else {
            let cp = &self.custom_puzzles[clamped - MATE_PUZZLES.len()];
            PuzzleView {
                title: &cp.title,
                fen: &cp.fen,
                mate_in: cp.mate_in,
                is_custom: true,
                key: puzzle_key(&cp.fen, cp.mate_in),
            }
        }
    }

    fn is_solved(&self, key: u64) -> bool {
        self.solved_keys.binary_search(&key).is_ok()
    }

    fn mark_solved(&mut self, key: u64) {
        if let Err(pos) = self.solved_keys.binary_search(&key) {
            self.solved_keys.insert(pos, key);
        }
    }

    fn solved_count(&self) -> usize {
        let mut count = 0usize;
        for i in 0..self.total_puzzles() {
            if self.is_solved(self.puzzle_at(i).key) {
                count += 1;
            }
        }
        count
    }

    fn refresh_custom_puzzles(&mut self) {
        let Some(path) = crate::save::custom_puzzles_path() else {
            return;
        };
        let stamp = match std::fs::metadata(&path) {
            Ok(m) => Some((m.len(), m.modified().ok())),
            Err(_) => None,
        };
        if stamp == self.custom_stamp {
            return;
        }
        self.custom_stamp = stamp;
        let report = load_custom_puzzles_from_path(&path);
        self.custom_puzzles = report.puzzles;
        if self.puzzle_idx >= self.total_puzzles() {
            self.puzzle_idx = self.total_puzzles().saturating_sub(1);
        }
        if let Some(err) = report.error {
            self.show_toast(&err);
        } else if report.skipped > 0 {
            self.show_toast(&format!(
                "Skipped {} invalid puzzle line(s)",
                report.skipped
            ));
        }
    }

    fn jump_next_tier(&mut self) {
        let total = self.total_puzzles();
        let has_custom = !self.custom_puzzles.is_empty();
        let cur_tier = if self.puzzle_idx < 40 {
            0usize
        } else if self.puzzle_idx < 75 {
            1
        } else if self.puzzle_idx < MATE_PUZZLES.len() {
            2
        } else {
            3
        };
        let tier_count = if has_custom { 4 } else { 3 };
        let next_tier = (cur_tier + 1) % tier_count;
        let range = match next_tier {
            0 => 0..40,
            1 => 40..75,
            2 => 75..MATE_PUZZLES.len(),
            _ => MATE_PUZZLES.len()..total,
        };
        let mut target = range.start;
        for i in range.clone() {
            if !self.is_solved(self.puzzle_at(i).key) {
                target = i;
                break;
            }
        }
        self.load_mate_puzzle(target);
    }

    fn human_color(&self) -> Color {
        match self.mode {
            ChessMode::Ai => {
                if self.player_is_white {
                    Color::White
                } else {
                    Color::Black
                }
            }
            ChessMode::Mate => self.puzzle_side,
        }
    }

    fn is_flipped(&self) -> bool {
        self.human_color() == Color::Black
    }

    fn is_mate_failed(&self) -> bool {
        matches!(self.outcome, Some(GameOutcome::MateFailed(_)))
    }

    fn is_threefold(&self) -> bool {
        let cur = self.board.hash;
        self.hash_history.iter().filter(|&&h| h == cur).count() >= 3
    }

    fn mate_fail_toast(reason: MateFailReason) -> String {
        match reason {
            MateFailReason::OutOfMoves(n) => format!("Not mate in {n} · click Undo or Retry"),
            MateFailReason::Stalemate => "Stalemate · click Undo or Retry".to_string(),
            MateFailReason::Checkmated => "Checkmated · click Undo or Retry".to_string(),
            MateFailReason::Draw => "Draw · click Undo or Retry".to_string(),
        }
    }

    fn maybe_queue_mate_reply(&mut self) {
        if self.mode == ChessMode::Mate
            && self.outcome.is_none()
            && !self.paused
            && !self.ai_thinking
            && self.pending_mate_reply.is_none()
            && self.board.side != self.human_color()
        {
            let rem_after = self
                .puzzle_at(self.puzzle_idx)
                .mate_in
                .saturating_sub(self.mate_step)
                .max(1);
            self.pending_mate_job = Some(PendingMateJob::Reply { rem_after });
        }
    }

    fn cancel_ai(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.ai_cancel.store(true, Ordering::Relaxed);
        self.ai_thinking = false;
        self.pending_ai_spawn = false;
        self.pending_mate_job = None;
        self.pending_mate_reply = None;
    }

    pub fn reset_ai_game(&mut self) {
        self.cancel_ai();
        self.mode = ChessMode::Ai;
        self.start_fen = START_FEN.to_string();
        self.board = Board::startpos();
        self.moves.clear();
        self.hash_history.clear();
        self.hash_history.push(self.board.hash);
        self.last_move = None;
        self.outcome = None;
        self.selected = None;
        self.legal_from_sel.clear();
        self.hint = None;
        self.pending_promo = None;
        self.drag = None;
        self.glide = None;
        self.toast = None;
        self.paused = false;
        self.pending_ai_spawn = self.board.side != self.human_color();
        self.save_requested = true;
    }

    pub fn load_mate_puzzle(&mut self, idx: usize) {
        self.cancel_ai();
        let total = self.total_puzzles();
        let clamped = idx % total;
        let fen = self.puzzle_at(clamped).fen.to_string();
        let b = Board::from_fen(&fen).unwrap_or_else(|_| Board::startpos());
        self.mode = ChessMode::Mate;
        self.puzzle_idx = clamped;
        self.puzzle_side = b.side;
        self.mate_step = 0;
        self.start_fen = fen;
        self.board = b;
        self.moves.clear();
        self.hash_history.clear();
        self.hash_history.push(self.board.hash);
        self.last_move = None;
        self.outcome = None;
        self.selected = None;
        self.legal_from_sel.clear();
        self.hint = None;
        self.pending_promo = None;
        self.drag = None;
        self.glide = None;
        self.toast = None;
        self.paused = false;
        self.save_requested = true;
    }

    pub fn maybe_spawn_ai(&mut self, proxy: &EventLoopProxy<AppEvent>) {
        if !self.active
            || self.ai_thinking
            || self.paused
            || self.outcome.is_some()
            || self.pending_mate_reply.is_some()
        {
            self.pending_ai_spawn = false;
            self.pending_mate_job = None;
            return;
        }

        if self.mode == ChessMode::Mate {
            let Some(job) = self.pending_mate_job.take() else {
                return;
            };
            self.ai_thinking = true;
            let cancel = Arc::new(AtomicBool::new(false));
            self.ai_cancel = cancel.clone();
            let mut tt = self
                .tt
                .take()
                .unwrap_or_else(|| Box::new(TranspositionTable::new()));
            let mut board_copy = self.board.clone();
            let generation = self.generation;
            let proxy_clone = proxy.clone();

            let spawned = std::thread::Builder::new()
                .name("floatplay-chess-mate".into())
                .spawn(move || {
                    let mut budget = MateBudget::interactive(&cancel);
                    let result = match job {
                        PendingMateJob::Reply { rem_after } => {
                            let rep = ai::best_puzzle_reply(
                                &mut board_copy,
                                rem_after,
                                &mut budget,
                                &mut tt,
                            );
                            ChessMateResult::Reply {
                                reply: rep.map(|m| m.0),
                            }
                        }
                        PendingMateJob::Hint { rem_moves } => {
                            let found = ai::find_forced_mate(
                                &mut board_copy,
                                rem_moves,
                                &mut budget,
                                &mut tt,
                            );
                            ChessMateResult::Hint {
                                mv: found.map(|m| m.0),
                                timed_out: budget.aborted,
                            }
                        }
                    };
                    let aborted = cancel.load(Ordering::Relaxed);
                    let _ = proxy_clone.send_event(AppEvent::ChessMateResult {
                        generation,
                        result,
                        tt: if aborted { None } else { Some(tt) },
                    });
                });
            if spawned.is_err() {
                self.ai_thinking = false;
            }
            return;
        }

        if !self.pending_ai_spawn || self.board.side == self.human_color() {
            self.pending_ai_spawn = false;
            return;
        }
        self.pending_ai_spawn = false;
        self.ai_thinking = true;
        let cancel = Arc::new(AtomicBool::new(false));
        self.ai_cancel = cancel.clone();
        let mut tt = self
            .tt
            .take()
            .unwrap_or_else(|| Box::new(TranspositionTable::new()));
        let mut board_copy = self.board.clone();
        let history = self.hash_history.clone();
        let diff = self.difficulty;
        let generation = self.generation;
        let seed = self.rng.next_u64() ^ self.board.hash ^ generation.rotate_left(13);
        let proxy_clone = proxy.clone();

        let spawned = std::thread::Builder::new()
            .name("floatplay-chess-ai".into())
            .spawn(move || {
                let mv = ai::choose_best_move(
                    &mut board_copy,
                    &history,
                    diff,
                    &mut tt,
                    &cancel,
                    Some(seed),
                );
                let aborted = cancel.load(Ordering::Relaxed);
                let _ = proxy_clone.send_event(AppEvent::ChessAiResult {
                    generation,
                    best_move: mv.map(|m| m.0),
                    tt: if aborted { None } else { Some(tt) },
                });
            });
        if spawned.is_err() {
            self.ai_thinking = false;
        }
    }

    pub fn apply_mate_result(
        &mut self,
        generation: u64,
        result: ChessMateResult,
        tt: Option<Box<TranspositionTable>>,
    ) {
        if let Some(table) = tt
            && self.active
        {
            self.tt = Some(table);
        }
        if generation != self.generation
            || !self.ai_thinking
            || self.mode != ChessMode::Mate
            || self.outcome.is_some()
        {
            return;
        }
        self.ai_thinking = false;
        match result {
            ChessMateResult::Reply { reply } => {
                if self.board.side != self.human_color() {
                    let legal = self.board.legal_moves();
                    let rep = reply
                        .map(Move)
                        .filter(|m| legal.as_slice().contains(m))
                        .or_else(|| legal.as_slice().first().copied());
                    if let Some(m) = rep {
                        self.pending_mate_reply = Some((m, 0.05));
                    }
                }
            }
            ChessMateResult::Hint { mv, timed_out } => {
                if let Some(raw) = mv {
                    let m = Move(raw);
                    if self.board.legal_moves().as_slice().contains(&m) {
                        self.hint = Some((m.src_sq(), m.to_sq()));
                        self.select_square(m.src_sq());
                        return;
                    }
                }
                if timed_out {
                    self.show_toast("Hint timed out");
                } else if self.mate_step > 0 {
                    self.show_toast("Off mate line · Undo or Retry");
                } else {
                    self.show_toast("No forced mate found");
                }
            }
        }
    }

    pub fn apply_ai_result(
        &mut self,
        generation: u64,
        best_move: Option<u16>,
        tt: Option<Box<TranspositionTable>>,
    ) {
        if let Some(table) = tt
            && self.active
        {
            self.tt = Some(table);
        }
        if generation != self.generation
            || !self.ai_thinking
            || self.mode != ChessMode::Ai
            || self.outcome.is_some()
        {
            return;
        }
        self.ai_thinking = false;
        let Some(raw) = best_move else {
            self.evaluate_outcome();
            return;
        };
        let target = Move(raw);
        let legal = self.board.legal_moves();
        if legal.as_slice().contains(&target) {
            self.commit_ai_move(target);
            self.save_requested = true;
        } else {
            self.evaluate_outcome();
        }
    }

    fn show_toast(&mut self, msg: &str) {
        self.toast = Some((msg.to_string(), TOAST_SECS));
    }

    fn select_square(&mut self, sq: u8) {
        self.selected = Some(sq);
        self.legal_from_sel.clear();
        let legal = self.board.legal_moves();
        for &mv in legal.as_slice() {
            if mv.src_sq() == sq {
                self.legal_from_sel.push(mv);
            }
        }
    }

    fn commit_move_raw(&mut self, mv: Move, animate: bool) {
        let moved_piece = self.board.piece_at(usize::from(mv.src_sq()));
        self.board.make_move(mv);
        self.moves.push(mv);
        self.hash_history.push(self.board.hash);
        self.last_move = Some(mv);
        self.selected = None;
        self.legal_from_sel.clear();
        self.hint = None;
        self.pending_promo = None;
        if animate && let Some(p) = moved_piece {
            let final_kind = mv.promotion().unwrap_or(p.kind);
            self.glide = Some(GlideAnim {
                from_sq: mv.src_sq(),
                to_sq: mv.to_sq(),
                color: p.color,
                kind: final_kind,
                elapsed: 0.0,
            });
        }
    }

    fn evaluate_outcome(&mut self) {
        let legal = self.board.legal_moves();
        if legal.len == 0 {
            if self.board.in_check(self.board.side) {
                self.outcome = Some(GameOutcome::Checkmate(self.board.side.flip()));
            } else {
                self.outcome = Some(GameOutcome::Stalemate);
            }
            return;
        }
        if self.board.halfmove >= 100 {
            self.outcome = Some(GameOutcome::FiftyMoveDraw);
            return;
        }
        if self.board.is_insufficient_material() {
            self.outcome = Some(GameOutcome::InsufficientMaterial);
            return;
        }
        let cur_hash = self.board.hash;
        if self.hash_history.iter().filter(|&&h| h == cur_hash).count() >= 3 {
            self.outcome = Some(GameOutcome::ThreefoldRepetition);
            return;
        }
        self.outcome = None;
    }

    fn commit_ai_move(&mut self, mv: Move) {
        self.commit_move_raw(mv, true);
        self.evaluate_outcome();
    }

    fn try_human_move(
        &mut self,
        from: u8,
        to: u8,
        promo_override: Option<PieceKind>,
        animate: bool,
    ) {
        if self.board.side != self.human_color() {
            return;
        }
        let matching: Vec<Move> = self
            .board
            .legal_moves()
            .as_slice()
            .iter()
            .copied()
            .filter(|m| m.src_sq() == from && m.to_sq() == to)
            .collect();
        if matching.is_empty() {
            return;
        }

        let chosen = if matching.len() > 1 && matching[0].promotion().is_some() {
            if let Some(kind) = promo_override {
                matching.into_iter().find(|m| m.promotion() == Some(kind))
            } else {
                self.pending_promo = Some((from, to));
                self.drag = None;
                return;
            }
        } else {
            Some(matching[0])
        };

        let Some(mv) = chosen else {
            return;
        };

        match self.mode {
            ChessMode::Ai => {
                self.commit_move_raw(mv, animate);
                self.evaluate_outcome();
                if self.outcome.is_none() && self.board.side != self.human_color() {
                    self.pending_ai_spawn = true;
                }
                self.save_requested = true;
            }
            ChessMode::Mate => self.handle_mate_move(mv, animate),
        }
    }

    fn apply_defender_reply(&mut self, rep: Move) {
        if self.mode != ChessMode::Mate
            || self.outcome.is_some()
            || self.board.side == self.human_color()
        {
            return;
        }
        if !self.board.legal_moves().as_slice().contains(&rep) {
            return;
        }
        self.commit_move_raw(rep, true);
        let mate_in = self.puzzle_at(self.puzzle_idx).mate_in;
        if self.board.is_checkmate() {
            self.outcome = Some(GameOutcome::MateFailed(MateFailReason::Checkmated));
            self.show_toast("Checkmated · try again");
        } else if self.board.legal_moves().len == 0 {
            self.outcome = Some(GameOutcome::MateFailed(MateFailReason::Stalemate));
            self.show_toast(&format!("Stalemate · not mate in {mate_in}"));
        } else if self.board.is_insufficient_material()
            || self.board.halfmove >= 100
            || self.is_threefold()
        {
            self.outcome = Some(GameOutcome::MateFailed(MateFailReason::Draw));
            self.show_toast(&format!("Draw · not mate in {mate_in}"));
        }
        self.save_requested = true;
    }

    fn handle_mate_move(&mut self, mv: Move, animate: bool) {
        let p_view = self.puzzle_at(self.puzzle_idx);
        let mate_in = p_view.mate_in;
        let key = p_view.key;

        self.commit_move_raw(mv, animate);
        self.mate_step = self.mate_step.saturating_add(1);
        self.save_requested = true;

        if self.board.is_checkmate() {
            self.outcome = Some(GameOutcome::MateSolved);
            self.mark_solved(key);
            return;
        }
        if self.board.legal_moves().len == 0 {
            self.outcome = Some(GameOutcome::MateFailed(MateFailReason::Stalemate));
            self.show_toast(&format!("Stalemate · not mate in {mate_in}"));
            return;
        }
        if self.board.is_insufficient_material()
            || self.board.halfmove >= 100
            || self.is_threefold()
        {
            self.outcome = Some(GameOutcome::MateFailed(MateFailReason::Draw));
            self.show_toast(&format!("Draw · not mate in {mate_in}"));
            return;
        }
        if self.mate_step >= mate_in {
            self.outcome = Some(GameOutcome::MateFailed(MateFailReason::OutOfMoves(mate_in)));
            self.show_toast(&format!("Not mate in {mate_in} · try again"));
            return;
        }

        let rem_after = mate_in - self.mate_step;
        if rem_after == 1 {
            let cancel = AtomicBool::new(false);
            let mut tt = self
                .tt
                .take()
                .unwrap_or_else(|| Box::new(TranspositionTable::new()));
            let mut budget = MateBudget::interactive(&cancel);
            let rep = ai::best_puzzle_reply(&mut self.board, 1, &mut budget, &mut tt)
                .or_else(|| self.board.legal_moves().as_slice().first().copied());
            self.tt = Some(tt);
            if let Some(m) = rep {
                let delay = if animate { 0.04 } else { 0.06 };
                self.pending_mate_reply = Some((m, delay));
            }
        } else {
            self.pending_mate_job = Some(PendingMateJob::Reply { rem_after });
        }
    }

    pub fn undo(&mut self) -> bool {
        if self.moves.is_empty() {
            return false;
        }
        let plies_to_undo = if self.ai_thinking || self.pending_mate_reply.is_some() {
            self.cancel_ai();
            1
        } else if self.board.side == self.human_color() && self.moves.len() >= 2 {
            2
        } else {
            1
        };
        if self.moves.len() < plies_to_undo {
            return false;
        }
        self.generation = self.generation.wrapping_add(1);
        let new_len = self.moves.len() - plies_to_undo;
        let keep_moves = self.moves[..new_len].to_vec();
        self.replay_from_start(&keep_moves);
        self.toast = None;
        if self.mode == ChessMode::Mate {
            self.mate_step = (self.moves.len() / 2).min(usize::from(u8::MAX)) as u8;
            self.outcome = None;
            self.pending_ai_spawn = false;
        } else {
            self.pending_ai_spawn = self.outcome.is_none() && self.board.side != self.human_color();
        }
        self.save_requested = true;
        true
    }

    fn replay_from_start(&mut self, keep_moves: &[Move]) {
        let mut b = Board::from_fen(&self.start_fen).unwrap_or_else(|_| Board::startpos());
        let mut hist = vec![b.hash];
        let mut applied = Vec::with_capacity(keep_moves.len());
        let mut last = None;
        for &mv in keep_moves {
            let legal = b.legal_moves();
            if !legal.as_slice().contains(&mv) {
                break;
            }
            b.make_move(mv);
            hist.push(b.hash);
            applied.push(mv);
            last = Some(mv);
        }
        self.board = b;
        self.moves = applied;
        self.hash_history = hist;
        self.last_move = last;
        self.selected = None;
        self.legal_from_sel.clear();
        self.hint = None;
        self.pending_promo = None;
        self.pending_mate_reply = None;
        self.drag = None;
        self.glide = None;
        self.evaluate_outcome();
    }

    fn trigger_hint(&mut self) {
        if self.paused || self.ai_thinking || self.pending_mate_reply.is_some() {
            return;
        }
        match self.mode {
            ChessMode::Mate => {
                if matches!(self.outcome, Some(GameOutcome::MateSolved)) {
                    return;
                }
                if self.is_mate_failed() {
                    let plies = if self.board.side == self.human_color() && self.moves.len() >= 2 {
                        2
                    } else {
                        1
                    };
                    if self.moves.len() < plies {
                        return;
                    }
                    let prev_len = self.moves.len() - plies;
                    let mut b_prev =
                        Board::from_fen(&self.start_fen).unwrap_or_else(|_| Board::startpos());
                    for &m in &self.moves[..prev_len] {
                        let _ = b_prev.make_move(m);
                    }
                    let prev_step = (prev_len / 2).min(usize::from(u8::MAX)) as u8;
                    let rem_prev = self
                        .puzzle_at(self.puzzle_idx)
                        .mate_in
                        .saturating_sub(prev_step)
                        .max(1);
                    if prev_step == 0 {
                        self.undo();
                    } else if rem_prev == 1 {
                        if let Some(m) = ai::find_mate_in_1(&mut b_prev) {
                            self.undo();
                            self.hint = Some((m.src_sq(), m.to_sq()));
                            self.select_square(m.src_sq());
                        } else {
                            self.show_toast("Off mate line · Undo or Retry");
                        }
                        return;
                    } else {
                        let cancel = AtomicBool::new(false);
                        let mut tt = self
                            .tt
                            .take()
                            .unwrap_or_else(|| Box::new(TranspositionTable::new()));
                        let mut budget = MateBudget::interactive(&cancel);
                        let found = ai::find_forced_mate(&mut b_prev, 2, &mut budget, &mut tt);
                        self.tt = Some(tt);
                        if let Some(m) = found {
                            self.undo();
                            self.hint = Some((m.src_sq(), m.to_sq()));
                            self.select_square(m.src_sq());
                        } else {
                            self.show_toast("Off mate line · Undo or Retry");
                        }
                        return;
                    }
                }
                if self.outcome.is_some() || self.board.side != self.human_color() {
                    return;
                }
                let mut b = self.board.clone();
                let rem = self
                    .puzzle_at(self.puzzle_idx)
                    .mate_in
                    .saturating_sub(self.mate_step)
                    .max(1);
                let mv = if rem == 1 {
                    let found = ai::find_mate_in_1(&mut b);
                    if found.is_none() {
                        if self.mate_step > 0 {
                            self.show_toast("Off mate line · Undo or Retry");
                        } else {
                            self.show_toast("No forced mate found");
                        }
                    }
                    found
                } else if rem == 2 {
                    let cancel = AtomicBool::new(false);
                    let mut tt = self
                        .tt
                        .take()
                        .unwrap_or_else(|| Box::new(TranspositionTable::new()));
                    let mut budget = MateBudget::interactive(&cancel);
                    let found = ai::find_forced_mate(&mut b, 2, &mut budget, &mut tt);
                    self.tt = Some(tt);
                    if found.is_none() {
                        if self.mate_step > 0 {
                            self.show_toast("Off mate line · Undo or Retry");
                        } else {
                            self.show_toast("No forced mate found");
                        }
                    }
                    found
                } else {
                    self.pending_mate_job = Some(PendingMateJob::Hint { rem_moves: rem });
                    return;
                };
                if let Some(m) = mv {
                    self.hint = Some((m.src_sq(), m.to_sq()));
                    self.select_square(m.src_sq());
                }
            }
            ChessMode::Ai => {
                if self.outcome.is_some() || self.board.side != self.human_color() {
                    return;
                }
                let mut b = self.board.clone();
                let cancel = Arc::new(AtomicBool::new(false));
                let mut tt = self
                    .tt
                    .take()
                    .unwrap_or_else(|| Box::new(TranspositionTable::new()));
                let found = ai::choose_best_move(
                    &mut b,
                    &self.hash_history,
                    Difficulty::Med,
                    &mut tt,
                    &cancel,
                    None,
                );
                self.tt = Some(tt);
                if let Some(m) = found {
                    self.hint = Some((m.src_sq(), m.to_sq()));
                    self.select_square(m.src_sq());
                }
            }
        }
    }

    fn sq_to_xy(&self, sq: u8) -> (f32, f32) {
        let file = f32::from(sq % 8);
        let rank = f32::from(sq / 8);
        let (vc, vr) = if self.is_flipped() {
            (7.0 - file, rank)
        } else {
            (file, 7.0 - rank)
        };
        (BOARD_X + vc * SQUARE, BOARD_Y + vr * SQUARE)
    }

    fn xy_to_sq(&self, x: f32, y: f32) -> Option<u8> {
        if !(BOARD_X..BOARD_X + BOARD_W).contains(&x) || !(BOARD_Y..BOARD_Y + BOARD_W).contains(&y)
        {
            return None;
        }
        let vc = ((x - BOARD_X) / SQUARE).floor() as i32;
        let vr = ((y - BOARD_Y) / SQUARE).floor() as i32;
        if !(0..8).contains(&vc) || !(0..8).contains(&vr) {
            return None;
        }
        let (file, rank) = if self.is_flipped() {
            (7 - vc, vr)
        } else {
            (vc, 7 - vr)
        };
        Some((rank * 8 + file) as u8)
    }

    fn hit_test(&self, x: f32, y: f32) -> Option<ChessHover> {
        if self.pending_promo.is_some() {
            let py = BOARD_CY - 8.0;
            let px0 = BOARD_CX - 90.0;
            if (py..=py + 40.0).contains(&y) {
                for (i, kind) in [
                    PieceKind::Queen,
                    PieceKind::Rook,
                    PieceKind::Bishop,
                    PieceKind::Knight,
                ]
                .iter()
                .enumerate()
                {
                    let bx = px0 + i as f32 * 46.0;
                    if (bx..=bx + 40.0).contains(&x) {
                        return Some(ChessHover::Promo(*kind));
                    }
                }
            }
            return None;
        }

        if self.outcome.is_some() && !self.is_mate_failed() {
            let btn_y = BOARD_CY + 6.0;
            if (btn_y..=btn_y + 28.0).contains(&y) {
                if (BOARD_CX - 108.0..=BOARD_CX - 6.0).contains(&x) {
                    return Some(ChessHover::BannerSecondary);
                }
                if (BOARD_CX + 6.0..=BOARD_CX + 108.0).contains(&x) {
                    return Some(ChessHover::BannerPrimary);
                }
            }
        }

        if let Some(sq) = self.xy_to_sq(x, y) {
            return Some(ChessHover::Square(sq));
        }

        if !(CTRL_Y..=CTRL_Y + CTRL_H).contains(&y) {
            return None;
        }
        if (18.0..=56.0).contains(&x) {
            return Some(ChessHover::ModeAi);
        }
        if (58.0..=100.0).contains(&x) {
            return Some(ChessHover::ModeMate);
        }

        match self.mode {
            ChessMode::Ai => {
                if (108.0..=166.0).contains(&x) {
                    return Some(ChessHover::Difficulty);
                }
                if (172.0..=202.0).contains(&x) {
                    return Some(ChessHover::FlipSide);
                }
                if (262.0..=290.0).contains(&x) {
                    return Some(ChessHover::Hint);
                }
                if (296.0..=325.0).contains(&x) && !self.moves.is_empty() {
                    return Some(ChessHover::Undo);
                }
                if (331.0..=360.0).contains(&x) {
                    return Some(ChessHover::NewOrNext);
                }
            }
            ChessMode::Mate => {
                if (108.0..=132.0).contains(&x) {
                    return Some(ChessHover::PrevPuzzle);
                }
                if (202.0..=226.0).contains(&x) {
                    return Some(ChessHover::NextPuzzle);
                }
                if (232.0..=262.0).contains(&x) {
                    return Some(ChessHover::MateTier);
                }
                if (268.0..=295.0).contains(&x) {
                    return Some(ChessHover::Hint);
                }
                if (301.0..=328.0).contains(&x) && !self.moves.is_empty() {
                    return Some(ChessHover::Undo);
                }
                if (333.0..=360.0).contains(&x) {
                    return Some(ChessHover::NewOrNext);
                }
            }
        }
        None
    }

    fn material_diff(&self) -> i32 {
        const VALS: [i32; 5] = [1, 3, 3, 5, 9];
        let mut score = 0i32;
        for (kind, &val) in VALS.iter().enumerate() {
            let w = self.board.pieces[kind].count_ones() as i32;
            let b = self.board.pieces[6 + kind].count_ones() as i32;
            score += (w - b) * val;
        }
        if self.human_color() == Color::Black {
            -score
        } else {
            score
        }
    }

    fn render_board(&self, canvas: &mut Canvas, text: &mut TextRenderer) {
        // Outer midnight frame
        canvas.fill_rounded_rect(
            BOARD_X - 2.0,
            BOARD_Y - 2.0,
            BOARD_W + 4.0,
            BOARD_W + 4.0,
            8.0,
            theme::SURFACE,
        );
        canvas.stroke_rounded_rect_alpha(
            BOARD_X - 2.0,
            BOARD_Y - 2.0,
            BOARD_W + 4.0,
            BOARD_W + 4.0,
            8.0,
            1.0,
            theme::BORDER,
            210,
        );

        let check_sq = if self.board.in_check(self.board.side) {
            self.board.king_sq(self.board.side)
        } else {
            None
        };
        let flipped = self.is_flipped();

        for vr in 0..8usize {
            for vc in 0..8usize {
                let (file, rank) = if flipped { (7 - vc, vr) } else { (vc, 7 - vr) };
                let sq = (rank * 8 + file) as u8;
                let x = BOARD_X + vc as f32 * SQUARE;
                let y = BOARD_Y + vr as f32 * SQUARE;
                let is_light = (file + rank) % 2 == 1;
                let base_col = if is_light { LIGHT_SQ } else { DARK_SQ };
                canvas.fill_rect(x, y, SQUARE, SQUARE, base_col);

                if let Some(lm) = self.last_move
                    && (lm.src_sq() == sq || lm.to_sq() == sq)
                {
                    canvas.fill_rect_alpha(x, y, SQUARE, SQUARE, theme::BRAND_WARM, 95);
                }
                if self.selected == Some(sq) {
                    canvas.fill_rect_alpha(x, y, SQUARE, SQUARE, theme::ACCENT, 120);
                }
                if check_sq == Some(sq) {
                    canvas.fill_rect_alpha(x, y, SQUARE, SQUARE, theme::RED, 145);
                }
                if let Some((hf, ht)) = self.hint
                    && (hf == sq || ht == sq)
                {
                    canvas.fill_rect_alpha(x, y, SQUARE, SQUARE, theme::YELLOW, 75);
                    canvas.stroke_rounded_rect_alpha(
                        x + 1.5,
                        y + 1.5,
                        SQUARE - 3.0,
                        SQUARE - 3.0,
                        2.0,
                        2.0,
                        theme::YELLOW,
                        230,
                    );
                }

                // Subtle rank & file labels in corners
                let label_col = if is_light { DARK_SQ } else { LIGHT_SQ };
                if vc == 0 {
                    let r_lbl = format!("{}", (b'1' + rank as u8) as char);
                    text.draw(
                        canvas,
                        &r_lbl,
                        x + 2.5,
                        y + 1.5,
                        8.0,
                        FontWeight::SemiBold,
                        label_col,
                        215,
                    );
                }
                if vr == 7 {
                    let f_lbl = format!("{}", (b'a' + file as u8) as char);
                    text.draw_right(
                        canvas,
                        &f_lbl,
                        x + SQUARE - 2.5,
                        y + SQUARE - 7.0,
                        8.0,
                        FontWeight::SemiBold,
                        label_col,
                        215,
                    );
                }
            }
        }

        // Legal move indicators
        for &mv in &self.legal_from_sel {
            let to = mv.to_sq();
            let (tx, ty) = self.sq_to_xy(to);
            let cx = tx + SQUARE * 0.5;
            let cy = ty + SQUARE * 0.5;
            let is_occ = self.board.piece_at(usize::from(to)).is_some() || mv.is_ep();
            if is_occ {
                canvas.stroke_circle_alpha(cx, cy, 18.0, 2.5, theme::ACCENT, 215);
            } else {
                canvas.fill_circle_alpha(cx, cy, 6.0, 0x0015_1822, 70);
                canvas.fill_circle_alpha(cx, cy, 4.6, theme::ACCENT, 215);
            }
        }

        // Static pieces (skip moving/dragged piece)
        let dragging_sq = self
            .drag
            .as_ref()
            .filter(|d| d.active_drag)
            .map(|d| d.from_sq);
        let gliding_sq = self.glide.as_ref().map(|g| g.to_sq);
        let piece_off = (SQUARE - 36.0) * 0.5;

        for sq in 0..64u8 {
            if Some(sq) == dragging_sq || Some(sq) == gliding_sq {
                continue;
            }
            if let Some(p) = self.board.piece_at(usize::from(sq)) {
                let (x, y) = self.sq_to_xy(sq);
                pieces::draw_piece(canvas, x + piece_off, y + piece_off, 2.0, p.color, p.kind);
            }
        }

        // Gliding piece
        if let Some(g) = &self.glide {
            let t = (g.elapsed / GLIDE_SECS).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t).powi(3);
            let (x0, y0) = self.sq_to_xy(g.from_sq);
            let (x1, y1) = self.sq_to_xy(g.to_sq);
            let x = x0 + (x1 - x0) * ease;
            let y = y0 + (y1 - y0) * ease;
            pieces::draw_piece(canvas, x + piece_off, y + piece_off, 2.0, g.color, g.kind);
        }

        // Actively dragged piece under cursor
        if let Some(d) = &self.drag
            && d.active_drag
            && let Some(p) = self.board.piece_at(usize::from(d.from_sq))
        {
            pieces::draw_piece(canvas, d.cur_x - 18.0, d.cur_y - 18.0, 2.0, p.color, p.kind);
        }
    }

    fn render_overlays(&self, canvas: &mut Canvas, text: &mut TextRenderer) {
        // Mate title caption cleanly tucked below the board (never covering any square)
        if self.mode == ChessMode::Mate {
            let p = self.puzzle_at(self.puzzle_idx);
            let side_tag = if self.puzzle_side == Color::White {
                "White"
            } else {
                "Black"
            };
            let (caption, cap_col) = if self.ai_thinking || self.pending_mate_reply.is_some() {
                (format!("{} · Thinking...", p.title), theme::ACCENT)
            } else if let Some(GameOutcome::MateFailed(reason)) = self.outcome {
                let txt = match reason {
                    MateFailReason::OutOfMoves(n) => format!("Not mate in {n} · Undo or Retry"),
                    MateFailReason::Stalemate => "Stalemate · Undo or Retry".to_string(),
                    MateFailReason::Checkmated => "Checkmated · Undo or Retry".to_string(),
                    MateFailReason::Draw => "Draw · Undo or Retry".to_string(),
                };
                (txt, theme::BRAND_WARM)
            } else if self.mate_step > 0 && self.outcome.is_none() {
                let left = p.mate_in.saturating_sub(self.mate_step).max(1);
                let unit = if left == 1 { "move left" } else { "moves left" };
                (format!("{} · {} {}", p.title, left, unit), theme::TEXT)
            } else if p.is_custom {
                (
                    format!(
                        "{} (Custom) · {} to mate in {}",
                        p.title, side_tag, p.mate_in
                    ),
                    theme::TEXT_DIM,
                )
            } else {
                (
                    format!("{} · {} to mate in {}", p.title, side_tag, p.mate_in),
                    theme::TEXT_DIM,
                )
            };
            text.draw_centered(
                canvas,
                &caption,
                BOARD_CX,
                BOARD_Y + BOARD_W + 11.5,
                10.0,
                FontWeight::SemiBold,
                cap_col,
                255,
            );
        }

        if self.paused {
            let pw = 184.0;
            let ph = 50.0;
            let px = BOARD_CX - pw * 0.5;
            let py = BOARD_CY - ph * 0.5;
            canvas.fill_rounded_rect_alpha(
                BOARD_X,
                BOARD_Y,
                BOARD_W,
                BOARD_W,
                6.0,
                0x0010_131C,
                175,
            );
            canvas.fill_rounded_rect_alpha(px, py, pw, ph, 10.0, theme::SURFACE, 245);
            canvas.stroke_rounded_rect_alpha(px, py, pw, ph, 10.0, 1.0, theme::BORDER, 220);
            text.draw_centered(
                canvas,
                "Paused",
                BOARD_CX,
                py + 17.0,
                13.0,
                FontWeight::SemiBold,
                theme::TEXT,
                255,
            );
            text.draw_centered(
                canvas,
                "Click or yellow button to resume",
                BOARD_CX,
                py + 35.0,
                10.0,
                FontWeight::Regular,
                theme::TEXT_DIM,
                255,
            );
        } else if self.pending_promo.is_some() {
            let mw = 200.0;
            let mh = 78.0;
            let mx = BOARD_CX - mw * 0.5;
            let my = BOARD_CY - mh * 0.5;
            canvas.fill_rounded_rect_alpha(
                BOARD_X,
                BOARD_Y,
                BOARD_W,
                BOARD_W,
                6.0,
                0x0010_131C,
                165,
            );
            canvas.fill_rounded_rect_alpha(mx, my, mw, mh, 10.0, theme::BG, 248);
            canvas.stroke_rounded_rect_alpha(mx, my, mw, mh, 10.0, 1.2, theme::ACCENT, 220);
            text.draw_centered(
                canvas,
                "Promote Pawn",
                BOARD_CX,
                my + 15.0,
                11.0,
                FontWeight::SemiBold,
                theme::TEXT,
                255,
            );
            let py = BOARD_CY - 8.0;
            let px0 = BOARD_CX - 90.0;
            let color = self.human_color();
            for (i, kind) in [
                PieceKind::Queen,
                PieceKind::Rook,
                PieceKind::Bishop,
                PieceKind::Knight,
            ]
            .iter()
            .enumerate()
            {
                let bx = px0 + i as f32 * 46.0;
                let hovered = self.hover == Some(ChessHover::Promo(*kind));
                canvas.fill_rounded_rect(
                    bx,
                    py,
                    40.0,
                    40.0,
                    7.0,
                    if hovered {
                        theme::SURFACE_ELEVATED
                    } else {
                        theme::SURFACE
                    },
                );
                canvas.stroke_rounded_rect_alpha(
                    bx,
                    py,
                    40.0,
                    40.0,
                    7.0,
                    1.0,
                    if hovered {
                        theme::ACCENT
                    } else {
                        theme::BORDER
                    },
                    210,
                );
                pieces::draw_piece(canvas, bx + 4.0, py + 4.0, 1.8, color, *kind);
            }
        } else if let Some(outcome) = self.outcome
            && !matches!(outcome, GameOutcome::MateFailed(_))
        {
            let bw = 248.0;
            let bh = 96.0;
            let bx = BOARD_CX - bw * 0.5;
            let by = BOARD_CY - bh * 0.5;
            canvas.fill_rounded_rect_alpha(
                BOARD_X,
                BOARD_Y,
                BOARD_W,
                BOARD_W,
                6.0,
                0x0010_131C,
                185,
            );
            canvas.fill_rounded_rect_alpha(bx, by, bw, bh, 12.0, theme::BG, 245);
            canvas.stroke_rounded_rect_alpha(bx, by, bw, bh, 12.0, 1.0, theme::BORDER, 230);

            let human = self.human_color();
            let title_col = if outcome.is_win(human) {
                theme::ACCENT
            } else {
                theme::TEXT
            };
            text.draw_centered(
                canvas,
                outcome.title(human),
                BOARD_CX,
                by + 20.0,
                14.0,
                FontWeight::SemiBold,
                title_col,
                255,
            );
            let sub = if self.mode == ChessMode::Mate {
                self.puzzle_at(self.puzzle_idx).title.to_string()
            } else {
                format!("{} plies played", self.moves.len())
            };
            text.draw_centered(
                canvas,
                &sub,
                BOARD_CX,
                by + 39.0,
                11.0,
                FontWeight::Regular,
                theme::TEXT_DIM,
                255,
            );

            let btn_y = BOARD_CY + 6.0;
            let sec_label = if self.mode == ChessMode::Mate {
                "Retry"
            } else if !self.moves.is_empty() {
                "Undo"
            } else {
                "AI Mode"
            };
            let pri_label = if self.mode == ChessMode::Mate {
                "Next ▶"
            } else {
                "New Game"
            };

            let s_bg = if self.hover == Some(ChessHover::BannerSecondary) {
                theme::SURFACE_ELEVATED
            } else {
                theme::SURFACE
            };
            canvas.fill_rounded_rect(BOARD_CX - 108.0, btn_y, 102.0, 28.0, 7.0, s_bg);
            canvas.stroke_rounded_rect_alpha(
                BOARD_CX - 108.0,
                btn_y,
                102.0,
                28.0,
                7.0,
                1.0,
                theme::BORDER,
                200,
            );
            text.draw_centered(
                canvas,
                sec_label,
                BOARD_CX - 57.0,
                btn_y + 14.0,
                11.0,
                FontWeight::SemiBold,
                theme::TEXT,
                255,
            );

            let p_bg = if self.hover == Some(ChessHover::BannerPrimary) {
                theme::ACCENT_HOVER
            } else {
                theme::ACCENT
            };
            canvas.fill_rounded_rect(BOARD_CX + 6.0, btn_y, 102.0, 28.0, 7.0, p_bg);
            text.draw_centered(
                canvas,
                pri_label,
                BOARD_CX + 57.0,
                btn_y + 14.0,
                11.0,
                FontWeight::SemiBold,
                theme::ACCENT_FG,
                255,
            );
        }

        if let Some((msg, rem)) = &self.toast {
            let alpha = if *rem < 0.35 {
                ((*rem / 0.35).clamp(0.0, 1.0) * 235.0) as u8
            } else {
                235
            };
            let pw = (msg.len() as f32 * 6.2 + 24.0).clamp(130.0, 280.0);
            let px = BOARD_CX - pw * 0.5;
            let py = BOARD_Y + BOARD_W - 28.0;
            canvas.fill_rounded_rect_alpha(px, py, pw, 22.0, 11.0, theme::BG, alpha);
            canvas.stroke_rounded_rect_alpha(px, py, pw, 22.0, 11.0, 1.0, theme::BRAND_WARM, alpha);
            text.draw_centered(
                canvas,
                msg,
                BOARD_CX,
                py + 11.0,
                10.5,
                FontWeight::SemiBold,
                theme::BRAND_WARM,
                alpha,
            );
        }
    }

    fn render_controls(&self, canvas: &mut Canvas, text: &mut TextRenderer) {
        // Mode switch pill [AI | Mate]
        canvas.fill_rounded_rect(16.0, CTRL_Y, 86.0, CTRL_H, 6.0, theme::SURFACE);
        canvas.stroke_rounded_rect_alpha(16.0, CTRL_Y, 86.0, CTRL_H, 6.0, 1.0, theme::BORDER, 180);

        for (hit, bx, bw, active, label) in [
            (
                ChessHover::ModeAi,
                18.0,
                38.0,
                self.mode == ChessMode::Ai,
                "AI",
            ),
            (
                ChessHover::ModeMate,
                58.0,
                42.0,
                self.mode == ChessMode::Mate,
                "Mate",
            ),
        ] {
            if active {
                canvas.fill_rounded_rect(bx, CTRL_Y + 2.0, bw, CTRL_H - 4.0, 4.5, theme::ACCENT);
            } else if self.hover == Some(hit) {
                canvas.fill_rounded_rect(
                    bx,
                    CTRL_Y + 2.0,
                    bw,
                    CTRL_H - 4.0,
                    4.5,
                    theme::SURFACE_ELEVATED,
                );
            }
            text.draw_centered(
                canvas,
                label,
                bx + bw * 0.5,
                CTRL_Y + CTRL_H * 0.5,
                10.5,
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

        match self.mode {
            ChessMode::Ai => {
                // Difficulty pill
                let dbg = if self.hover == Some(ChessHover::Difficulty) {
                    theme::SURFACE_ELEVATED
                } else {
                    theme::SURFACE
                };
                canvas.fill_rounded_rect(108.0, CTRL_Y, 58.0, CTRL_H, 6.0, dbg);
                canvas.stroke_rounded_rect_alpha(
                    108.0,
                    CTRL_Y,
                    58.0,
                    CTRL_H,
                    6.0,
                    1.0,
                    theme::BORDER,
                    180,
                );
                text.draw_centered(
                    canvas,
                    self.difficulty.label(),
                    137.0,
                    CTRL_Y + CTRL_H * 0.5,
                    10.5,
                    FontWeight::SemiBold,
                    theme::TEXT,
                    255,
                );

                // Side toggle pill [W / B]
                let sbg = if self.hover == Some(ChessHover::FlipSide) {
                    theme::SURFACE_ELEVATED
                } else {
                    theme::SURFACE
                };
                canvas.fill_rounded_rect(172.0, CTRL_Y, 30.0, CTRL_H, 6.0, sbg);
                canvas.stroke_rounded_rect_alpha(
                    172.0,
                    CTRL_Y,
                    30.0,
                    CTRL_H,
                    6.0,
                    1.0,
                    theme::BORDER,
                    180,
                );
                text.draw_centered(
                    canvas,
                    if self.player_is_white { "W" } else { "B" },
                    187.0,
                    CTRL_Y + CTRL_H * 0.5,
                    10.5,
                    FontWeight::SemiBold,
                    if self.player_is_white {
                        theme::TEXT
                    } else {
                        theme::ACCENT
                    },
                    255,
                );

                // Status / material readout
                let (status_txt, status_col) = if self.ai_thinking {
                    ("AI...".to_string(), theme::ACCENT)
                } else {
                    let diff = self.material_diff();
                    if diff > 0 {
                        (format!("+{diff}"), theme::ACCENT)
                    } else if diff < 0 {
                        (format!("{diff}"), theme::BRAND_WARM)
                    } else {
                        ("Even".to_string(), theme::MUTED)
                    }
                };
                text.draw_centered(
                    canvas,
                    &status_txt,
                    232.0,
                    CTRL_Y + CTRL_H * 0.5,
                    10.0,
                    FontWeight::SemiBold,
                    status_col,
                    255,
                );

                draw_small_btn(
                    canvas,
                    text,
                    BtnStyle {
                        x: 262.0,
                        w: 28.0,
                        glyph: "?",
                        hovered: self.hover == Some(ChessHover::Hint),
                        fg: theme::TEXT_DIM,
                        border: theme::BORDER,
                        alpha: 255,
                    },
                );
                let can_undo = !self.moves.is_empty();
                draw_small_btn(
                    canvas,
                    text,
                    BtnStyle {
                        x: 296.0,
                        w: 29.0,
                        glyph: "↺",
                        hovered: self.hover == Some(ChessHover::Undo) && can_undo,
                        fg: if can_undo { theme::TEXT } else { theme::MUTED },
                        border: theme::BORDER,
                        alpha: if can_undo { 255 } else { 110 },
                    },
                );
                draw_small_btn(
                    canvas,
                    text,
                    BtnStyle {
                        x: 331.0,
                        w: 29.0,
                        glyph: "↻",
                        hovered: self.hover == Some(ChessHover::NewOrNext),
                        fg: theme::TEXT_DIM,
                        border: theme::BORDER,
                        alpha: 255,
                    },
                );
            }
            ChessMode::Mate => {
                let total = self.total_puzzles();
                let p = self.puzzle_at(self.puzzle_idx);
                let solved = self.is_solved(p.key);
                // Navigator [◀ #01/100 ▶]
                canvas.fill_rounded_rect(108.0, CTRL_Y, 118.0, CTRL_H, 6.0, theme::SURFACE);
                canvas.stroke_rounded_rect_alpha(
                    108.0,
                    CTRL_Y,
                    118.0,
                    CTRL_H,
                    6.0,
                    1.0,
                    theme::BORDER,
                    180,
                );
                if self.hover == Some(ChessHover::PrevPuzzle) {
                    canvas.fill_rounded_rect(
                        109.0,
                        CTRL_Y + 1.0,
                        21.0,
                        CTRL_H - 2.0,
                        5.0,
                        theme::SURFACE_ELEVATED,
                    );
                }
                if self.hover == Some(ChessHover::NextPuzzle) {
                    canvas.fill_rounded_rect(
                        204.0,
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
                    119.5,
                    CTRL_Y + CTRL_H * 0.5,
                    9.5,
                    FontWeight::Regular,
                    theme::TEXT_DIM,
                    255,
                );
                let nav_lbl = if solved {
                    format!("#{}/{} ✓", self.puzzle_idx + 1, total)
                } else {
                    format!("#{}/{}", self.puzzle_idx + 1, total)
                };
                let nav_sz = if total >= 100 { 9.0 } else { 10.0 };
                text.draw_centered(
                    canvas,
                    &nav_lbl,
                    167.0,
                    CTRL_Y + CTRL_H * 0.5,
                    nav_sz,
                    FontWeight::SemiBold,
                    if solved { theme::ACCENT } else { theme::TEXT },
                    255,
                );
                text.draw_centered(
                    canvas,
                    "▶",
                    214.5,
                    CTRL_Y + CTRL_H * 0.5,
                    9.5,
                    FontWeight::Regular,
                    theme::TEXT_DIM,
                    255,
                );

                // Clickable Mate tier badge [M1] / [M2] / [M3] (jumps to next tier)
                let mate_lbl = format!("M{}", p.mate_in);
                let tier_hovered = self.hover == Some(ChessHover::MateTier);
                canvas.fill_rounded_rect(
                    232.0,
                    CTRL_Y,
                    30.0,
                    CTRL_H,
                    6.0,
                    if solved {
                        if tier_hovered {
                            theme::ACCENT_HOVER
                        } else {
                            theme::ACCENT
                        }
                    } else if tier_hovered {
                        theme::SURFACE_ELEVATED
                    } else {
                        theme::SURFACE
                    },
                );
                if !solved {
                    canvas.stroke_rounded_rect_alpha(
                        232.0,
                        CTRL_Y,
                        30.0,
                        CTRL_H,
                        6.0,
                        1.0,
                        theme::BORDER,
                        180,
                    );
                }
                text.draw_centered(
                    canvas,
                    &mate_lbl,
                    247.0,
                    CTRL_Y + CTRL_H * 0.5,
                    10.5,
                    FontWeight::SemiBold,
                    if solved {
                        theme::ACCENT_FG
                    } else {
                        theme::TEXT_DIM
                    },
                    255,
                );

                let failed = self.is_mate_failed();
                let can_undo = !self.moves.is_empty();
                draw_small_btn(
                    canvas,
                    text,
                    BtnStyle {
                        x: 268.0,
                        w: 27.0,
                        glyph: "?",
                        hovered: self.hover == Some(ChessHover::Hint),
                        fg: theme::TEXT_DIM,
                        border: theme::BORDER,
                        alpha: 255,
                    },
                );
                draw_small_btn(
                    canvas,
                    text,
                    BtnStyle {
                        x: 301.0,
                        w: 27.0,
                        glyph: "↺",
                        hovered: self.hover == Some(ChessHover::Undo) && can_undo,
                        fg: if failed && can_undo {
                            theme::BRAND_WARM
                        } else if can_undo {
                            theme::TEXT
                        } else {
                            theme::MUTED
                        },
                        border: if failed && can_undo {
                            theme::BRAND_WARM
                        } else {
                            theme::BORDER
                        },
                        alpha: if can_undo { 255 } else { 110 },
                    },
                );
                draw_small_btn(
                    canvas,
                    text,
                    BtnStyle {
                        x: 333.0,
                        w: 27.0,
                        glyph: "↻",
                        hovered: self.hover == Some(ChessHover::NewOrNext),
                        fg: if failed {
                            theme::BRAND_WARM
                        } else {
                            theme::TEXT_DIM
                        },
                        border: if failed {
                            theme::BRAND_WARM
                        } else {
                            theme::BORDER
                        },
                        alpha: 255,
                    },
                );
            }
        }
    }

    #[cfg(debug_assertions)]
    pub fn debug_preset_ai(&mut self) {
        self.reset_ai_game();
        for uci in [
            (12, 28, board::FLAG_DOUBLE_PUSH), // e2e4
            (52, 36, board::FLAG_DOUBLE_PUSH), // e7e5
            (6, 21, board::FLAG_QUIET),        // Nf3
            (57, 42, board::FLAG_QUIET),       // Nc6
            (5, 26, board::FLAG_QUIET),        // Bc4
        ] {
            let mv = Move::new(uci.0, uci.1, uci.2);
            self.commit_move_raw(mv, false);
        }
        self.select_square(21);
    }

    #[cfg(debug_assertions)]
    pub fn debug_preset_promo(&mut self) {
        self.cancel_ai();
        self.mode = ChessMode::Ai;
        self.player_is_white = true;
        self.start_fen = "4k3/3P4/8/8/8/8/8/4K3 w - - 0 1".to_string();
        self.board = Board::from_fen(&self.start_fen).unwrap();
        self.moves.clear();
        self.hash_history = vec![self.board.hash];
        self.outcome = None;
        self.pending_promo = Some((51, 59)); // d7 -> d8
        self.hover = Some(ChessHover::Promo(PieceKind::Queen));
    }

    #[cfg(debug_assertions)]
    pub fn debug_preset_mate(&mut self, idx: usize) {
        self.load_mate_puzzle(idx);
    }
}

struct BtnStyle {
    x: f32,
    w: f32,
    glyph: &'static str,
    hovered: bool,
    fg: u32,
    border: u32,
    alpha: u8,
}

fn draw_small_btn(canvas: &mut Canvas, text: &mut TextRenderer, s: BtnStyle) {
    let bg = if s.hovered {
        theme::SURFACE_ELEVATED
    } else {
        theme::SURFACE
    };
    canvas.fill_rounded_rect(s.x, CTRL_Y, s.w, CTRL_H, 6.0, bg);
    canvas.stroke_rounded_rect_alpha(s.x, CTRL_Y, s.w, CTRL_H, 6.0, 1.0, s.border, 180);
    text.draw_centered(
        canvas,
        s.glyph,
        s.x + s.w * 0.5,
        CTRL_Y + CTRL_H * 0.5,
        12.0,
        FontWeight::SemiBold,
        s.fg,
        s.alpha,
    );
}

impl Default for ChessGame {
    fn default() -> Self {
        Self::new()
    }
}

impl Game for ChessGame {
    #[cfg(debug_assertions)]
    fn id(&self) -> GameId {
        GameId::Chess
    }

    fn logical_size(&self) -> (u32, u32) {
        (CHESS_W, CHESS_H)
    }

    fn update(&mut self, dt: f32) {
        let clamped = dt.min(0.05);
        if let Some(g) = &mut self.glide {
            g.elapsed += clamped;
            if g.elapsed >= GLIDE_SECS {
                self.glide = None;
            }
        }
        if self.glide.is_none()
            && !self.paused
            && let Some((_, rem)) = &mut self.pending_mate_reply
        {
            *rem -= clamped;
            if *rem <= 0.0
                && let Some((mv, _)) = self.pending_mate_reply.take()
            {
                self.apply_defender_reply(mv);
            }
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

        self.render_board(canvas, text);
        self.render_overlays(canvas, text);
        self.render_controls(canvas, text);
    }

    fn input(&mut self, event: InputEvent) -> InputResult {
        let mut res = InputResult::default();
        match event {
            InputEvent::KeyDown { key, repeat: false } => match &key {
                Key::Character(c) if c.eq_ignore_ascii_case("p") => {
                    if self.paused {
                        self.resume();
                    } else {
                        self.pause();
                    }
                }
                _ if self.paused => {
                    self.resume();
                }
                Key::Character(c) if c.eq_ignore_ascii_case("z") => {
                    self.undo();
                }
                Key::Character(c) if c.eq_ignore_ascii_case("r") => {
                    match self.mode {
                        ChessMode::Ai => self.reset_ai_game(),
                        ChessMode::Mate => self.load_mate_puzzle(self.puzzle_idx),
                    }
                    res.request_save = true;
                }
                Key::Character(c) if c.eq_ignore_ascii_case("h") => {
                    self.trigger_hint();
                }
                Key::Named(NamedKey::Escape) if self.pending_promo.is_some() => {
                    self.pending_promo = None;
                }
                Key::Character(c) if self.pending_promo.is_some() => {
                    let kind = match c.as_str() {
                        "1" => Some(PieceKind::Queen),
                        "2" => Some(PieceKind::Rook),
                        "3" => Some(PieceKind::Bishop),
                        "4" => Some(PieceKind::Knight),
                        _ => None,
                    };
                    if let (Some(k), Some((from, to))) = (kind, self.pending_promo) {
                        self.try_human_move(from, to, Some(k), false);
                        res.request_save = true;
                    }
                }
                Key::Character(c)
                    if c.eq_ignore_ascii_case("m") && self.mode == ChessMode::Mate =>
                {
                    self.jump_next_tier();
                    res.request_save = true;
                }
                Key::Named(NamedKey::ArrowLeft) if self.mode == ChessMode::Mate => {
                    let total = self.total_puzzles();
                    let next = (self.puzzle_idx + total - 1) % total;
                    self.load_mate_puzzle(next);
                    res.request_save = true;
                }
                Key::Named(NamedKey::ArrowRight) if self.mode == ChessMode::Mate => {
                    let total = self.total_puzzles();
                    let next = (self.puzzle_idx + 1) % total;
                    self.load_mate_puzzle(next);
                    res.request_save = true;
                }
                _ => {}
            },
            InputEvent::MouseMove { x, y } => {
                if let Some(d) = &mut self.drag {
                    d.cur_x = x;
                    d.cur_y = y;
                    if (x - d.start_x).hypot(y - d.start_y) >= 5.0 {
                        d.active_drag = true;
                    }
                }
                self.hover = self.hit_test(x, y);
                res.pointer_cursor = self.hover.is_some_and(|h| match h {
                    ChessHover::Square(sq) => {
                        self.outcome.is_none()
                            && !self.ai_thinking
                            && self.pending_mate_reply.is_none()
                            && (self.selected.is_some_and(|_| {
                                self.legal_from_sel.iter().any(|m| m.to_sq() == sq)
                            }) || self.board.piece_at(usize::from(sq)).is_some_and(|p| {
                                p.color == self.human_color()
                                    && self.board.side == self.human_color()
                            }))
                    }
                    _ => true,
                });
            }
            InputEvent::MouseLeave => {
                self.hover = None;
            }
            InputEvent::MouseDown { x, y } => {
                if self.paused && y > TITLEBAR_H && y < CTRL_Y {
                    self.resume();
                    return res;
                }
                let hit = self.hit_test(x, y);
                if self.pending_promo.is_some() {
                    if let Some(ChessHover::Promo(kind)) = hit
                        && let Some((from, to)) = self.pending_promo
                    {
                        self.try_human_move(from, to, Some(kind), false);
                        res.request_save = true;
                    } else {
                        self.pending_promo = None;
                    }
                    return res;
                }

                match hit {
                    Some(ChessHover::ModeAi) => {
                        if self.mode != ChessMode::Ai {
                            self.reset_ai_game();
                            res.request_save = true;
                        }
                    }
                    Some(ChessHover::ModeMate) => {
                        if self.mode != ChessMode::Mate {
                            self.refresh_custom_puzzles();
                            self.load_mate_puzzle(self.puzzle_idx);
                            res.request_save = true;
                        }
                    }
                    Some(ChessHover::Difficulty) => {
                        self.difficulty = self.difficulty.next();
                        res.request_save = true;
                    }
                    Some(ChessHover::FlipSide) => {
                        self.player_is_white = !self.player_is_white;
                        self.reset_ai_game();
                        res.request_save = true;
                    }
                    Some(ChessHover::PrevPuzzle) => {
                        let total = self.total_puzzles();
                        let next = (self.puzzle_idx + total - 1) % total;
                        self.load_mate_puzzle(next);
                        res.request_save = true;
                    }
                    Some(ChessHover::NextPuzzle) => {
                        let total = self.total_puzzles();
                        let next = (self.puzzle_idx + 1) % total;
                        self.load_mate_puzzle(next);
                        res.request_save = true;
                    }
                    Some(ChessHover::MateTier) => {
                        self.jump_next_tier();
                        res.request_save = true;
                    }
                    Some(ChessHover::Hint) => self.trigger_hint(),
                    Some(ChessHover::Undo) => {
                        if self.undo() {
                            res.request_save = true;
                        }
                    }
                    Some(ChessHover::NewOrNext) => {
                        match self.mode {
                            ChessMode::Ai => self.reset_ai_game(),
                            ChessMode::Mate => self.load_mate_puzzle(self.puzzle_idx),
                        }
                        res.request_save = true;
                    }
                    Some(ChessHover::BannerSecondary) => {
                        match self.mode {
                            ChessMode::Mate => self.load_mate_puzzle(self.puzzle_idx),
                            ChessMode::Ai => {
                                if !self.undo() {
                                    self.reset_ai_game();
                                }
                            }
                        }
                        res.request_save = true;
                    }
                    Some(ChessHover::BannerPrimary) => {
                        match self.mode {
                            ChessMode::Mate => {
                                let total = self.total_puzzles();
                                let next = (self.puzzle_idx + 1) % total;
                                self.load_mate_puzzle(next);
                            }
                            ChessMode::Ai => self.reset_ai_game(),
                        }
                        res.request_save = true;
                    }
                    Some(ChessHover::Square(_))
                        if matches!(self.outcome, Some(GameOutcome::MateFailed(_))) =>
                    {
                        if let Some(GameOutcome::MateFailed(reason)) = self.outcome {
                            let msg = Self::mate_fail_toast(reason);
                            self.show_toast(&msg);
                        }
                    }
                    Some(ChessHover::Square(sq))
                        if self.outcome.is_none()
                            && !self.ai_thinking
                            && self.pending_mate_reply.is_none()
                            && self.board.side == self.human_color() =>
                    {
                        if let Some(sel) = self.selected
                            && self.legal_from_sel.iter().any(|m| m.to_sq() == sq)
                        {
                            self.try_human_move(sel, sq, None, true);
                            res.request_save = true;
                            return res;
                        }
                        if let Some(p) = self.board.piece_at(usize::from(sq))
                            && p.color == self.human_color()
                        {
                            self.select_square(sq);
                            self.drag = Some(DragState {
                                from_sq: sq,
                                start_x: x,
                                start_y: y,
                                cur_x: x,
                                cur_y: y,
                                active_drag: false,
                            });
                        } else {
                            self.selected = None;
                            self.legal_from_sel.clear();
                        }
                    }
                    _ => {}
                }
            }
            InputEvent::MouseUp => {
                if let Some(d) = self.drag.take()
                    && d.active_drag
                    && self.outcome.is_none()
                    && !self.ai_thinking
                    && self.pending_mate_reply.is_none()
                    && self.board.side == self.human_color()
                    && let Some(target_sq) = self.xy_to_sq(d.cur_x, d.cur_y)
                    && target_sq != d.from_sq
                    && self.legal_from_sel.iter().any(|m| m.to_sq() == target_sq)
                {
                    self.try_human_move(d.from_sq, target_sq, None, false);
                    res.request_save = true;
                }
            }
            _ => {}
        }
        res
    }

    fn animation_mode(&self) -> AnimationMode {
        if self.glide.is_some() || (self.pending_mate_reply.is_some() && !self.paused) {
            AnimationMode::Active
        } else if self.toast.is_some() {
            AnimationMode::Slow(Duration::from_millis(120))
        } else {
            AnimationMode::None
        }
    }

    fn pause(&mut self) {
        self.paused = true;
        self.drag = None;
    }

    fn resume(&mut self) {
        self.paused = false;
        if self.mode == ChessMode::Ai
            && self.outcome.is_none()
            && self.board.side != self.human_color()
        {
            self.pending_ai_spawn = true;
        } else {
            self.maybe_queue_mate_reply();
        }
    }

    fn is_paused(&self) -> bool {
        self.paused
    }

    fn on_activate(&mut self) {
        self.active = true;
        if self.mode == ChessMode::Ai
            && self.outcome.is_none()
            && !self.paused
            && self.board.side != self.human_color()
        {
            self.pending_ai_spawn = true;
        } else {
            self.maybe_queue_mate_reply();
        }
    }

    fn on_deactivate(&mut self) {
        self.active = false;
        self.cancel_ai();
        // Drop 1.0 MB transposition table when hidden or on another tab.
        self.tt = None;
        self.drag = None;
    }

    fn take_save_requested(&mut self) -> bool {
        std::mem::take(&mut self.save_requested)
    }

    fn header(&self) -> Header {
        match self.mode {
            ChessMode::Ai => {
                let primary = if self.outcome.is_some() {
                    if self.outcome.is_some_and(|o| o.is_win(self.human_color())) {
                        "Win".to_string()
                    } else if matches!(self.outcome, Some(GameOutcome::Checkmate(_))) {
                        "Loss".to_string()
                    } else {
                        "Draw".to_string()
                    }
                } else if self.ai_thinking {
                    "AI...".to_string()
                } else if self.board.in_check(self.board.side) {
                    "Check".to_string()
                } else if self.board.side == Color::White {
                    "White".to_string()
                } else {
                    "Black".to_string()
                };
                let sec = if self.moves.is_empty() {
                    String::new()
                } else {
                    format!("M{}", self.board.fullmove)
                };
                Header {
                    primary,
                    secondary: sec,
                }
            }
            ChessMode::Mate => {
                let total = self.total_puzzles();
                let solved_cnt = self.solved_count();
                Header {
                    primary: format!("#{}/{}", self.puzzle_idx + 1, total),
                    secondary: format!("{solved_cnt} ✓"),
                }
            }
        }
    }

    fn save(&self, w: &mut Writer) {
        w.write_u8(self.mode as u8);
        w.write_u8(self.difficulty as u8);
        w.write_bool(self.player_is_white);
        w.write_bytes(self.start_fen.as_bytes());
        let len = self.moves.len().min(u16::MAX as usize) as u16;
        w.write_u16(len);
        for &mv in self.moves.iter().take(usize::from(len)) {
            w.write_u16(mv.0);
        }
        w.write_u16(self.puzzle_idx.min(u16::MAX as usize) as u16);
        let key_cnt = self.solved_keys.len().min(2048);
        w.write_u16(key_cnt as u16);
        for &key in self.solved_keys.iter().take(key_cnt) {
            w.write_u64(key);
        }
    }

    fn load(&mut self, r: &mut Reader<'_>) -> Result<(), SaveError> {
        self.load_versioned(r, crate::save::SAVE_VERSION)
    }
}

impl ChessGame {
    pub fn load_versioned(
        &mut self,
        r: &mut Reader<'_>,
        save_version: u16,
    ) -> Result<(), SaveError> {
        let mode = ChessMode::from_u8(r.read_u8()?);
        let diff = Difficulty::from_u8(r.read_u8()?);
        let player_is_white = r.read_bool()?;
        let fen_bytes = r.read_bytes(160)?;
        let start_fen = std::str::from_utf8(fen_bytes)
            .map_err(|_| SaveError::InvalidData)?
            .to_string();
        let parsed_board = Board::from_fen(&start_fen).map_err(|_| SaveError::InvalidData)?;

        let move_count = usize::from(r.read_u16()?);
        if move_count > 1024 {
            return Err(SaveError::InvalidData);
        }
        let mut loaded_moves = Vec::with_capacity(move_count);
        for _ in 0..move_count {
            loaded_moves.push(Move(r.read_u16()?));
        }

        let total = self.total_puzzles();
        let (puzzle_idx, solved_keys) = if save_version <= 3 {
            let raw_idx = r.read_u8()? as usize;
            let mapped_idx = if raw_idx < 18 {
                raw_idx
            } else if raw_idx < 30 {
                40 + (raw_idx - 18)
            } else {
                0
            };
            let mask = r.read_u64()?;
            let mut keys = Vec::new();
            for bit in 0..30usize {
                if (mask & (1u64 << bit)) != 0 {
                    let v4_idx = if bit < 18 { bit } else { 40 + (bit - 18) };
                    let p = &MATE_PUZZLES[v4_idx];
                    keys.push(puzzle_key(p.fen, p.mate_in));
                }
            }
            keys.sort_unstable();
            keys.dedup();
            (mapped_idx.min(total.saturating_sub(1)), keys)
        } else {
            let idx = usize::from(r.read_u16()?).min(total.saturating_sub(1));
            let cnt = usize::from(r.read_u16()?);
            if cnt > 2048 {
                return Err(SaveError::InvalidData);
            }
            let mut keys = Vec::with_capacity(cnt);
            for _ in 0..cnt {
                keys.push(r.read_u64()?);
            }
            keys.sort_unstable();
            keys.dedup();
            (idx, keys)
        };

        self.cancel_ai();
        self.mode = mode;
        self.difficulty = diff;
        self.player_is_white = player_is_white;
        self.puzzle_idx = puzzle_idx;
        self.puzzle_side = parsed_board.side;
        self.solved_keys = solved_keys;
        self.start_fen = start_fen;
        self.replay_from_start(&loaded_moves);
        self.mate_step = if self.mode == ChessMode::Mate {
            self.moves.len().div_ceil(2).min(usize::from(u8::MAX)) as u8
        } else {
            0
        };
        if self.mode == ChessMode::Mate {
            let mate_in = self.puzzle_at(self.puzzle_idx).mate_in;
            self.outcome = if self.board.is_checkmate() {
                if self.board.side != self.human_color() {
                    Some(GameOutcome::MateSolved)
                } else {
                    Some(GameOutcome::MateFailed(MateFailReason::Checkmated))
                }
            } else if self.board.legal_moves().len == 0 {
                Some(GameOutcome::MateFailed(MateFailReason::Stalemate))
            } else if self.board.is_insufficient_material()
                || self.board.halfmove >= 100
                || self.is_threefold()
            {
                Some(GameOutcome::MateFailed(MateFailReason::Draw))
            } else if self.board.side != self.human_color() && self.mate_step >= mate_in {
                Some(GameOutcome::MateFailed(MateFailReason::OutOfMoves(mate_in)))
            } else {
                None
            };
        }
        self.paused = false;
        self.tt = None;
        Ok(())
    }

    pub fn takes_pending_ai(&self) -> bool {
        self.pending_ai_spawn || self.pending_mate_job.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deactivate_drops_tt_and_undo_restores_board() {
        let mut g = ChessGame::new();
        g.on_activate();
        g.tt = Some(Box::new(TranspositionTable::new()));
        assert!(g.tt.is_some());
        g.on_deactivate();
        assert!(g.tt.is_none());

        g.on_activate();
        g.try_human_move(12, 28, None, false); // e2e4
        assert_eq!(g.moves.len(), 1);
        assert_eq!(g.board.side, Color::Black);
        assert!(g.undo());
        assert_eq!(g.moves.len(), 0);
        assert_eq!(g.board.to_fen(), START_FEN);
    }

    #[test]
    fn chess_save_load_roundtrip_preserves_state() {
        let mut g = ChessGame::new();
        g.difficulty = Difficulty::Hard;
        g.player_is_white = false;
        let k1 = g.puzzle_at(0).key;
        let k85 = g.puzzle_at(85).key;
        g.mark_solved(k1);
        g.mark_solved(k85);
        g.puzzle_idx = 85;
        g.commit_move_raw(Move::new(12, 28, board::FLAG_DOUBLE_PUSH), false);
        g.commit_move_raw(Move::new(52, 36, board::FLAG_DOUBLE_PUSH), false);
        let expected_fen = g.board.to_fen();

        let mut w = Writer::new();
        g.save(&mut w);
        let bytes = w.into_bytes();

        let mut g2 = ChessGame::new();
        let mut r = Reader::new(&bytes);
        g2.load(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(g2.difficulty, Difficulty::Hard);
        assert!(!g2.player_is_white);
        assert_eq!(g2.puzzle_idx, 85);
        assert!(g2.is_solved(k1));
        assert!(g2.is_solved(k85));
        assert_eq!(g2.solved_count(), 2);
        assert_eq!(g2.moves.len(), 2);
        assert_eq!(g2.board.to_fen(), expected_fen);
    }

    #[test]
    fn chess_v3_save_migrates_solved_mask_and_index() {
        let mut w = Writer::new();
        w.write_u8(ChessMode::Mate as u8);
        w.write_u8(Difficulty::Med as u8);
        w.write_bool(true);
        let v3_m2_fen = MATE_PUZZLES[42].fen; // legacy index 20 (18 + 2)
        w.write_bytes(v3_m2_fen.as_bytes());
        w.write_u16(0);
        w.write_u8(20);
        // Solved bits 1 (M1 #1) and 19 (legacy M2 #1 -> v4 #41)
        w.write_u64((1u64 << 1) | (1u64 << 19));
        let bytes = w.into_bytes();

        let mut g = ChessGame::new();
        let mut r = Reader::new(&bytes);
        g.load_versioned(&mut r, 3).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(g.puzzle_idx, 42);
        assert!(g.is_solved(puzzle_key(MATE_PUZZLES[1].fen, MATE_PUZZLES[1].mate_in)));
        assert!(g.is_solved(puzzle_key(MATE_PUZZLES[41].fen, MATE_PUZZLES[41].mate_in)));
        assert_eq!(g.solved_count(), 2);
    }

    #[test]
    fn tier_jump_cycles_m1_m2_m3_and_custom() {
        let mut g = ChessGame::new();
        g.load_mate_puzzle(0);
        g.jump_next_tier();
        assert_eq!(g.puzzle_idx, 40);
        g.jump_next_tier();
        assert_eq!(g.puzzle_idx, 75);
        g.jump_next_tier();
        assert_eq!(g.puzzle_idx, 0);

        g.custom_puzzles.push(CustomPuzzle {
            title: "My Custom".to_string(),
            fen: MATE_PUZZLES[0].fen.to_string(),
            mate_in: 1,
        });
        g.load_mate_puzzle(75);
        g.jump_next_tier();
        assert_eq!(g.puzzle_idx, 100);
        assert!(g.puzzle_at(100).is_custom);
        g.jump_next_tier();
        assert_eq!(g.puzzle_idx, 0);
    }

    #[test]
    fn mate_mode_allows_playing_out_wrong_line_then_fails_and_undos() {
        let mut g = ChessGame::new();
        g.on_activate();
        g.load_mate_puzzle(93);
        assert_eq!(g.puzzle_at(93).title, "Black Rook & King");
        assert_eq!(g.puzzle_at(93).mate_in, 3);

        // User's wrong Move 1 from screenshot (Ke3-f3): accepted, queues defender reply for M2 left.
        let kf3 = g
            .board
            .legal_moves()
            .as_slice()
            .iter()
            .find(|m| m.uci() == "e3f3")
            .copied()
            .unwrap();
        g.try_human_move(kf3.src_sq(), kf3.to_sq(), None, false);
        assert!(g.outcome.is_none());
        assert_eq!(g.mate_step, 1);
        assert!(g.toast.is_none());
        assert!(matches!(
            g.pending_mate_job,
            Some(PendingMateJob::Reply { rem_after: 2 })
        ));

        // Simulate async worker reply -> pending_mate_reply -> defender moves after short delay.
        let cancel = AtomicBool::new(false);
        let mut tt = TranspositionTable::new();
        let mut b_copy = g.board.clone();
        let mut budget = MateBudget::test_budget(&cancel);
        let rep = ai::best_puzzle_reply(&mut b_copy, 2, &mut budget, &mut tt).unwrap();
        g.pending_mate_job = None;
        g.ai_thinking = true;
        g.apply_mate_result(
            g.generation,
            ChessMateResult::Reply { reply: Some(rep.0) },
            Some(Box::new(tt)),
        );
        assert!(g.pending_mate_reply.is_some());
        for _ in 0..4 {
            g.update(0.05);
        }
        assert!(g.outcome.is_none());
        assert_eq!(g.board.side, Color::Black);

        // Move 2 (non-mate): accepted, defender replies synchronously for rem_after == 1.
        let mv2 = g
            .board
            .legal_moves()
            .as_slice()
            .iter()
            .copied()
            .find(|&m| {
                let mut tmp = g.board.clone();
                let _ = tmp.make_move(m);
                !tmp.is_checkmate()
            })
            .unwrap();
        g.try_human_move(mv2.src_sq(), mv2.to_sq(), None, false);
        assert!(g.outcome.is_none());
        assert_eq!(g.mate_step, 2);
        assert!(g.toast.is_none());
        assert!(g.pending_mate_reply.is_some());
        for _ in 0..4 {
            g.update(0.05);
        }
        assert!(g.outcome.is_none());
        assert_eq!(g.board.side, Color::Black);

        // Move 3 (non-mate): now runs out of moves and reports MateFailed(OutOfMoves(3)).
        let mv3 = g
            .board
            .legal_moves()
            .as_slice()
            .iter()
            .copied()
            .find(|&m| {
                let mut tmp = g.board.clone();
                let _ = tmp.make_move(m);
                !tmp.is_checkmate()
            })
            .unwrap();
        g.try_human_move(mv3.src_sq(), mv3.to_sq(), None, false);
        assert!(matches!(
            g.outcome,
            Some(GameOutcome::MateFailed(MateFailReason::OutOfMoves(3)))
        ));
        assert!(
            g.toast
                .as_ref()
                .is_some_and(|(msg, _)| msg.contains("Not mate in 3"))
        );

        // Undo 3 -> 2 -> 1 -> start restores exact step and board.
        assert!(g.undo());
        assert!(g.outcome.is_none());
        assert_eq!(g.mate_step, 2);
        assert_eq!(g.moves.len(), 4);
        assert_eq!(g.board.side, Color::Black);

        assert!(g.undo());
        assert!(g.outcome.is_none());
        assert_eq!(g.mate_step, 1);
        assert_eq!(g.moves.len(), 2);

        assert!(g.undo());
        assert!(g.outcome.is_none());
        assert_eq!(g.mate_step, 0);
        assert!(g.moves.is_empty());
        assert_eq!(g.board.to_fen(), g.puzzle_at(93).fen);
    }

    #[test]
    fn mate_mode_solves_m2_handles_hint_offline_and_stalemate() {
        let cancel = AtomicBool::new(false);
        let mut tt = TranspositionTable::new();

        // Part A: Solve M2 puzzle (#40 Rook Roller) cleanly across 2 moves.
        let mut g = ChessGame::new();
        g.on_activate();
        g.load_mate_puzzle(40);
        assert_eq!(g.puzzle_at(40).mate_in, 2);

        let mut bud = MateBudget::test_budget(&cancel);
        let m1 = ai::find_forced_mate(&mut g.board.clone(), 2, &mut bud, &mut tt).unwrap();
        g.try_human_move(m1.src_sq(), m1.to_sq(), None, false);
        assert!(g.outcome.is_none());
        assert_eq!(g.mate_step, 1);
        assert!(g.pending_mate_reply.is_some());
        for _ in 0..6 {
            g.update(0.05);
        }
        assert!(g.outcome.is_none());
        assert_eq!(g.board.side, g.human_color());

        let m2 = ai::find_mate_in_1(&mut g.board.clone()).unwrap();
        g.try_human_move(m2.src_sq(), m2.to_sq(), None, false);
        assert_eq!(g.outcome, Some(GameOutcome::MateSolved));
        assert!(g.is_solved(g.puzzle_at(40).key));

        // Part B: Hint when off mate line on Move 2 informs user to Undo/Retry.
        g.load_mate_puzzle(40);
        let bad_m1 = g
            .board
            .legal_moves()
            .as_slice()
            .iter()
            .copied()
            .find(|&m| !ai::is_forced_mate_move(&mut g.board.clone(), m, 2, &mut bud, &mut tt))
            .unwrap();
        g.try_human_move(bad_m1.src_sq(), bad_m1.to_sq(), None, false);
        for _ in 0..6 {
            g.update(0.05);
        }
        g.trigger_hint();
        assert!(g.hint.is_none());
        assert!(
            g.toast
                .as_ref()
                .is_some_and(|(msg, _)| msg.contains("Undo"))
        );

        // Part C: Hint after failing M1 auto-undoes back to Move 1 and highlights solution.
        g.load_mate_puzzle(0);
        let bad_m1_0 = g
            .board
            .legal_moves()
            .as_slice()
            .iter()
            .copied()
            .find(|&m| {
                let mut tmp = g.board.clone();
                let _ = tmp.make_move(m);
                !tmp.is_checkmate()
            })
            .unwrap();
        g.try_human_move(bad_m1_0.src_sq(), bad_m1_0.to_sq(), None, false);
        assert!(matches!(
            g.outcome,
            Some(GameOutcome::MateFailed(MateFailReason::OutOfMoves(1)))
        ));
        g.trigger_hint();
        assert!(g.outcome.is_none());
        assert!(g.moves.is_empty());
        assert!(g.hint.is_some());

        // Part D: Stalemate detection + SAVE_VERSION = 4 roundtrip of MateFailed.
        g.custom_puzzles.push(CustomPuzzle {
            title: "Stalemate Test".to_string(),
            fen: "7k/8/5K2/6Q1/8/8/8/8 w - - 0 1".to_string(),
            mate_in: 2,
        });
        g.load_mate_puzzle(100);
        // Qg5-g6 (38 -> 46) stalemates Kh8.
        g.try_human_move(38, 46, None, false);
        assert!(matches!(
            g.outcome,
            Some(GameOutcome::MateFailed(MateFailReason::Stalemate))
        ));

        let mut w = Writer::new();
        g.save(&mut w);
        let bytes = w.into_bytes();
        let mut g2 = ChessGame::new();
        g2.custom_puzzles.push(CustomPuzzle {
            title: "Stalemate Test".to_string(),
            fen: "7k/8/5K2/6Q1/8/8/8/8 w - - 0 1".to_string(),
            mate_in: 2,
        });
        let mut r = Reader::new(&bytes);
        g2.load(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(g2.mate_step, 1);
        assert!(matches!(
            g2.outcome,
            Some(GameOutcome::MateFailed(MateFailReason::Stalemate))
        ));
    }
}
