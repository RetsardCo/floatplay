use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::board::{Board, Color, Move, MoveList, PieceKind};

pub const MAX_PLY: usize = 64;
const INF: i32 = 30_000;
const MATE_SCORE: i32 = 29_000;
const TT_LEN: usize = 65_536; // 65536 * 16 B = 1.0 MB

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Difficulty {
    Easy = 0,
    Med = 1,
    Hard = 2,
}

impl Difficulty {
    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Easy,
            2 => Self::Hard,
            _ => Self::Med,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Easy => "Easy",
            Self::Med => "Med",
            Self::Hard => "Hard",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Easy => Self::Med,
            Self::Med => Self::Hard,
            Self::Hard => Self::Easy,
        }
    }

    const fn limits(self) -> (u8, Duration) {
        match self {
            Self::Easy => (2, Duration::from_millis(60)),
            Self::Med => (4, Duration::from_millis(180)),
            Self::Hard => (6, Duration::from_millis(450)),
        }
    }
}

const BOUND_NONE: u8 = 0;
const BOUND_EXACT: u8 = 1;
const BOUND_LOWER: u8 = 2;
const BOUND_UPPER: u8 = 3;

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct TtEntry {
    key: u64,
    mv: u16,
    score: i16,
    depth: u8,
    bound: u8,
    _pad: [u8; 2],
}

pub struct TranspositionTable {
    entries: Vec<TtEntry>,
}

impl TranspositionTable {
    pub fn new() -> Self {
        Self {
            entries: vec![TtEntry::default(); TT_LEN],
        }
    }

    #[inline]
    fn probe(&self, key: u64) -> Option<TtEntry> {
        let e = self.entries[(key as usize) & (TT_LEN - 1)];
        if e.key == key && e.bound != BOUND_NONE {
            Some(e)
        } else {
            None
        }
    }

    #[inline]
    fn store(&mut self, key: u64, mv: u16, score: i16, depth: u8, bound: u8) {
        let idx = (key as usize) & (TT_LEN - 1);
        let slot = &mut self.entries[idx];
        if slot.key != key || depth >= slot.depth || bound == BOUND_EXACT {
            *slot = TtEntry {
                key,
                mv,
                score,
                depth,
                bound,
                _pad: [0; 2],
            };
        }
    }
}

impl Default for TranspositionTable {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for TranspositionTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TranspositionTable")
            .field("len", &self.entries.len())
            .finish()
    }
}

// PeSTO middlegame & endgame piece values + PSTs (a8..h1 layout, mirrored via `sq ^ 56` for White).
const MG_VAL: [i32; 6] = [82, 337, 365, 477, 1025, 0];
const EG_VAL: [i32; 6] = [94, 281, 297, 512, 936, 0];
const PHASE_WEIGHT: [i32; 6] = [0, 1, 1, 2, 4, 0];

#[rustfmt::skip]
const MG_PST: [[i32; 64]; 6] = [
    [ // Pawn
         0,   0,   0,   0,   0,   0,   0,   0,
        98, 134,  61,  95,  68, 126,  34, -11,
        -6,   7,  26,  31,  65,  56,  25, -20,
       -14,  13,   6,  21,  23,  12,  17, -23,
       -27,  -2,  -5,  12,  17,   6,  10, -25,
       -26,  -4,  -4, -10,   3,   3,  33, -12,
       -35,  -1, -20, -23, -15,  24,  38, -22,
         0,   0,   0,   0,   0,   0,   0,   0,
    ],
    [ // Knight
      -167, -89, -34, -49,  61, -97, -15,-107,
       -73, -41,  72,  36,  23,  62,   7, -17,
       -47,  60,  37,  65,  84, 129,  73,  44,
        -9,  17,  19,  53,  37,  69,  18,  22,
       -13,   4,  16,  13,  28,  19,  21,  -8,
       -23,  -9,  12,  10,  19,  17,  25, -16,
       -29, -53, -12,  -3,  -1,  18, -14, -19,
      -105, -21, -58, -33, -17, -28, -19, -23,
    ],
    [ // Bishop
       -29,   4, -82, -37, -25, -42,   7,  -8,
       -26,  16, -18, -13,  30,  59,  18, -47,
       -16,  37,  43,  40,  35,  50,  37,  -2,
        -4,   5,  19,  50,  37,  37,   7,  -2,
        -6,  13,  13,  26,  34,  12,  10,   4,
         0,  15,  15,  15,  14,  27,  18,  10,
         4,  15,  16,   0,   7,  21,  33,   1,
       -33,  -3, -14, -21, -13, -12, -39, -21,
    ],
    [ // Rook
        32,  42,  32,  51,  63,   9,  31,  43,
        27,  32,  58,  62,  80,  67,  26,  44,
        -5,  19,  26,  36,  17,  45,  61,  16,
       -24, -11,   7,  26,  24,  35,  -8, -20,
       -36, -26, -12,  -1,   9,  -7,   6, -23,
       -45, -25, -16, -17,   3,   0,  -5, -33,
       -44, -16, -20,  -9,  -1,  11,  -6, -71,
       -19, -13,   1,  17,  16,   7, -37, -26,
    ],
    [ // Queen
       -28,   0,  29,  12,  59,  44,  43,  45,
       -24, -39,  -5,   1, -16,  57,  28,  54,
       -13, -17,   7,   8,  29,  56,  47,  57,
       -27, -27, -16, -16,  -1,  17,  -2,   1,
        -9, -26,  -9, -10,  -2,  -4,   3,  -3,
       -14,   2, -11,  -2,  -5,   2,  14,   5,
       -35,  -8,  11,   2,   8,  15,  -3,   1,
        -1, -18,  -9,  10, -15, -25, -31, -50,
    ],
    [ // King
       -65,  23,  16, -15, -56, -34,   2,  13,
        29,  -1, -20,  -7,  -8,  -4, -38, -29,
        -9,  24,   2, -16, -20,   6,  22, -22,
       -17, -20, -12, -27, -30, -25, -14, -36,
       -49,  -1, -27, -39, -46, -44, -33, -51,
       -14, -14, -22, -46, -44, -30, -15, -27,
         1,   7,  -8, -64, -43, -16,   9,   8,
       -15,  36,  12, -54,   8, -28,  24,  14,
    ],
];

#[rustfmt::skip]
const EG_PST: [[i32; 64]; 6] = [
    [ // Pawn
         0,   0,   0,   0,   0,   0,   0,   0,
       178, 173, 158, 134, 147, 132, 165, 187,
        94, 100,  85,  67,  56,  53,  82,  84,
        32,  24,  13,   5,  -2,   4,  17,  17,
        13,   9,  -3,  -7,  -7,  -8,   3,  -1,
         4,   7,  -6,   1,   0,  -5,  -1,  -8,
        13,   8,   8,  10,  13,   0,   2,  -7,
         0,   0,   0,   0,   0,   0,   0,   0,
    ],
    [ // Knight
       -58, -38, -13, -28, -31, -27, -63, -99,
       -25,  -8, -25,  -2,  -9, -25, -24, -52,
       -24, -20,  10,   9,  -1,  -9, -19, -41,
       -17,   3,  22,  22,  22,  11,   8, -18,
       -18,  -6,  16,  25,  16,  17,   4, -18,
       -23,  -3,  -1,  15,  10,  -3, -20, -22,
       -42, -20, -10,  -5,  -2, -20, -23, -44,
       -29, -51, -23, -15, -22, -18, -50, -64,
    ],
    [ // Bishop
       -14, -21, -11,  -8,  -7,  -9, -17, -24,
        -8,  -4,   7, -12,  -3, -13,  -4, -14,
         2,  -8,   0,  -1,  -2,   6,   0,   4,
        -3,   9,  12,   9,  14,  10,   3,   2,
        -6,   3,  13,  19,   7,  10,  -3,  -9,
       -12,  -3,   8,  10,  13,   3,  -7, -15,
       -14, -18,  -7,  -1,   4,  -9, -15, -27,
       -23,  -9, -23,  -5,  -9, -16,  -5, -17,
    ],
    [ // Rook
        13,  10,  18,  15,  12,  12,   8,   5,
        11,  13,  13,  11, -33,  38,  13,   7,
         7,   7,   7,   5,   4,  -3,  -5,  -3,
         4,   3,  13,   1,   2,   1,  -1,   2,
         3,   5,   8,   4,  -5,  -6,  -8, -11,
        -4,   0,  -5,  -1,  -7, -12,  -8, -16,
        -6,  -6,   0,   2,  -9,  -9, -11,  -3,
        -9,   2,   3,  -1,  -5, -13,   4, -20,
    ],
    [ // Queen
        -9,  22,  22,  27,  27,  19,  10,  20,
       -17,  20,  32,  41,  58,  25,  30,   0,
       -20,   6,   9,  49,  47,  35,  19,   9,
         3,  22,  24,  45,  57,  40,  57,  36,
       -18,  28,  19,  47,  31,  34,  39,  23,
       -16, -27,  15,   6,   9,  17,  10,   5,
       -22, -23, -30, -16, -16, -23, -36, -32,
       -33, -28, -22, -43,  -5, -32, -20, -41,
    ],
    [ // King
       -74, -35, -18, -18, -11,  15,   4, -17,
       -12,  17,  14,  17,  17,  38,  23,  11,
        10,  17,  23,  15,  20,  45,  44,  13,
        -8,  22,  24,  27,  26,  33,  26,   3,
       -18,  -4,  21,  24,  27,  23,   9, -11,
       -19,  -3,  11,  21,  23,  16,   7,  -9,
       -27, -11,   4,  13,  14,   4,  -5, -17,
       -53, -34, -21, -11, -28, -14, -24, -43,
    ],
];

pub fn evaluate(board: &Board) -> i32 {
    let mut mg = [0i32; 2];
    let mut eg = [0i32; 2];
    let mut phase = 0i32;

    for color in [Color::White, Color::Black] {
        let c_idx = color.idx();
        let base = c_idx * 6;
        for kind in 0..6 {
            let mut bb = board.pieces[base + kind];
            let count = bb.count_ones() as i32;
            phase += count * PHASE_WEIGHT[kind];
            while bb != 0 {
                let sq = bb.trailing_zeros() as usize;
                bb &= bb - 1;
                let pst_sq = if color == Color::White { sq ^ 56 } else { sq };
                mg[c_idx] += MG_VAL[kind] + MG_PST[kind][pst_sq];
                eg[c_idx] += EG_VAL[kind] + EG_PST[kind][pst_sq];
            }
        }
        // Bishop pair bonus
        if board.pieces[base + PieceKind::Bishop.idx()].count_ones() >= 2 {
            mg[c_idx] += 30;
            eg[c_idx] += 45;
        }
    }

    let us = board.side.idx();
    let them = board.side.flip().idx();
    let p = phase.clamp(0, 24);
    let mg_score = mg[us] - mg[them];
    let eg_score = eg[us] - eg[them];
    ((mg_score * p + eg_score * (24 - p)) / 24) + 10
}

#[inline]
fn score_to_tt(score: i32, ply: usize) -> i16 {
    if score >= MATE_SCORE - 256 {
        (score + ply as i32) as i16
    } else if score <= -MATE_SCORE + 256 {
        (score - ply as i32) as i16
    } else {
        score as i16
    }
}

#[inline]
fn score_from_tt(score: i16, ply: usize) -> i32 {
    let s = i32::from(score);
    if s >= MATE_SCORE - 256 {
        s - ply as i32
    } else if s <= -MATE_SCORE + 256 {
        s + ply as i32
    } else {
        s
    }
}

fn score_move(board: &Board, mv: Move, tt_mv: u16, killers: [Move; 2]) -> i32 {
    if mv.0 == tt_mv && tt_mv != 0 {
        return 1_000_000;
    }
    if mv.is_capture() {
        let victim = if mv.is_ep() {
            PieceKind::Pawn.idx()
        } else {
            board
                .piece_at(usize::from(mv.to_sq()))
                .map_or(0, |p| p.kind.idx())
        };
        let attacker = board
            .piece_at(usize::from(mv.src_sq()))
            .map_or(0, |p| p.kind.idx());
        let promo_bonus = mv.promotion().map_or(0, |p| (p.idx() as i32 + 1) * 50);
        return 100_000 + (victim as i32 + 1) * 16 - attacker as i32 + promo_bonus;
    }
    if let Some(promo) = mv.promotion() {
        return 90_000 + promo.idx() as i32 * 50;
    }
    if mv == killers[0] {
        return 80_000;
    }
    if mv == killers[1] {
        return 70_000;
    }
    0
}

fn sort_moves(board: &Board, list: &mut MoveList, tt_mv: u16, killers: [Move; 2]) {
    let n = list.len;
    let mut scores = [0i32; 256];
    for (i, slot) in scores.iter_mut().enumerate().take(n) {
        *slot = score_move(board, list.items[i], tt_mv, killers);
    }
    for i in 0..n {
        let mut best_i = i;
        let mut best_s = scores[i];
        for (j, &s) in scores.iter().enumerate().take(n).skip(i + 1) {
            if s > best_s {
                best_s = s;
                best_i = j;
            }
        }
        if best_i != i {
            list.items.swap(i, best_i);
            scores.swap(i, best_i);
        }
    }
}

struct Searcher<'a> {
    tt: &'a mut TranspositionTable,
    cancel: &'a AtomicBool,
    deadline: Instant,
    nodes: u64,
    stopped: bool,
    killers: [[Move; 2]; MAX_PLY],
    history: Vec<u64>,
}

impl<'a> Searcher<'a> {
    fn check_stop(&mut self) -> bool {
        if self.stopped {
            return true;
        }
        self.nodes += 1;
        if (self.nodes & 2047) == 0
            && (self.cancel.load(Ordering::Relaxed) || Instant::now() >= self.deadline)
        {
            self.stopped = true;
            return true;
        }
        false
    }

    fn qsearch(&mut self, board: &mut Board, mut alpha: i32, beta: i32, ply: usize) -> i32 {
        if self.check_stop() {
            return 0;
        }
        let stand_pat = evaluate(board);
        if stand_pat >= beta {
            return beta;
        }
        if stand_pat > alpha {
            alpha = stand_pat;
        }
        if ply >= MAX_PLY - 1 {
            return stand_pat;
        }

        let mut caps = board.pseudo_legal_moves(true);
        sort_moves(board, &mut caps, 0, [Move(0); 2]);
        let us = board.side;
        for i in 0..caps.len {
            let mv = caps.items[i];
            let undo = board.make_move(mv);
            if board.in_check(us) {
                board.unmake_move(mv, undo);
                continue;
            }
            let score = -self.qsearch(board, -beta, -alpha, ply + 1);
            board.unmake_move(mv, undo);
            if self.stopped {
                return 0;
            }
            if score >= beta {
                return beta;
            }
            if score > alpha {
                alpha = score;
            }
        }
        alpha
    }

    fn negamax(
        &mut self,
        board: &mut Board,
        depth: u8,
        mut alpha: i32,
        beta: i32,
        ply: usize,
    ) -> i32 {
        if self.check_stop() {
            return 0;
        }
        if ply > 0 {
            if board.halfmove >= 100 || board.is_insufficient_material() {
                return 0;
            }
            let reps = self.history.iter().filter(|&&h| h == board.hash).count();
            if reps >= 2 {
                return 0;
            }
        }

        let in_check = board.in_check(board.side);
        let eff_depth = if in_check && ply < MAX_PLY - 4 {
            depth.saturating_add(1)
        } else {
            depth
        };

        if eff_depth == 0 || ply >= MAX_PLY - 1 {
            return self.qsearch(board, alpha, beta, ply);
        }

        let alpha_orig = alpha;
        let mut tt_mv = 0u16;
        if let Some(entry) = self.tt.probe(board.hash) {
            tt_mv = entry.mv;
            if entry.depth >= eff_depth && ply > 0 {
                let s = score_from_tt(entry.score, ply);
                match entry.bound {
                    BOUND_EXACT => return s,
                    BOUND_LOWER if s >= beta => return s,
                    BOUND_UPPER if s <= alpha => return s,
                    _ => {}
                }
            }
        }

        let mut moves = board.pseudo_legal_moves(false);
        let killers = self.killers[ply];
        sort_moves(board, &mut moves, tt_mv, killers);

        let us = board.side;
        let mut legal_count = 0usize;
        let mut best_score = -INF;
        let mut best_mv = 0u16;

        self.history.push(board.hash);
        for i in 0..moves.len {
            let mv = moves.items[i];
            let undo = board.make_move(mv);
            if board.in_check(us) {
                board.unmake_move(mv, undo);
                continue;
            }
            legal_count += 1;
            let score = -self.negamax(board, eff_depth - 1, -beta, -alpha, ply + 1);
            board.unmake_move(mv, undo);
            if self.stopped {
                self.history.pop();
                return 0;
            }

            if score > best_score {
                best_score = score;
                best_mv = mv.0;
                if score > alpha {
                    alpha = score;
                }
                if alpha >= beta {
                    if !mv.is_capture() && self.killers[ply][0] != mv {
                        self.killers[ply][1] = self.killers[ply][0];
                        self.killers[ply][0] = mv;
                    }
                    break;
                }
            }
        }
        self.history.pop();

        if legal_count == 0 {
            return if in_check {
                -MATE_SCORE + ply as i32
            } else {
                0
            };
        }

        let bound = if best_score <= alpha_orig {
            BOUND_UPPER
        } else if best_score >= beta {
            BOUND_LOWER
        } else {
            BOUND_EXACT
        };
        self.tt.store(
            board.hash,
            best_mv,
            score_to_tt(best_score, ply),
            eff_depth,
            bound,
        );
        best_score
    }
}

fn seeded_rng(seed: u64) -> crate::rng::Rng {
    // Mix sequential seeds with SplitMix64 before feeding xorshift64*.
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    crate::rng::Rng::from_seed(z)
}

fn pick_root_candidate(
    root_scores: &[(Move, i32)],
    diff: Difficulty,
    fullmove: u16,
    rng: &mut crate::rng::Rng,
) -> Option<Move> {
    if root_scores.is_empty() {
        return None;
    }
    let top_score = root_scores.iter().map(|&(_, s)| s).max().unwrap_or(0);
    if top_score >= MATE_SCORE - 128 {
        return None;
    }
    let window = match diff {
        Difficulty::Easy => 85,
        Difficulty::Med if fullmove <= 8 => 18,
        Difficulty::Hard if fullmove <= 6 => 6,
        Difficulty::Med | Difficulty::Hard => 0,
    };
    if window <= 0 {
        return None;
    }
    let cands: Vec<Move> = root_scores
        .iter()
        .filter(|&&(_, s)| s >= top_score - window)
        .map(|&(m, _)| m)
        .collect();
    if cands.is_empty() {
        return None;
    }
    let idx = rng.range_u32(0, cands.len() as u32) as usize;
    Some(cands[idx])
}

/// Computes the AI's move using opening book (when seeded) + iterative deepening + alpha-beta + PeSTO eval.
pub fn choose_best_move(
    board: &mut Board,
    history_hashes: &[u64],
    diff: Difficulty,
    tt: &mut TranspositionTable,
    cancel: &Arc<AtomicBool>,
    seed: Option<u64>,
) -> Option<Move> {
    let legal = board.legal_moves();
    if legal.len == 0 {
        return None;
    }
    if legal.len == 1 {
        return Some(legal.items[0]);
    }

    let mut rng = seed.map(seeded_rng);
    if let Some(r) = rng.as_mut()
        && !cancel.load(Ordering::Relaxed)
    {
        let use_book = match diff {
            Difficulty::Hard => board.fullmove <= 6,
            Difficulty::Med => board.fullmove <= 5,
            Difficulty::Easy => board.fullmove <= 4 && r.range_u32(0, 100) < 50,
        };
        if use_book
            && let Some(book_mv) = super::book::probe_book(board, r)
            && legal.as_slice().contains(&book_mv)
        {
            return Some(book_mv);
        }
    }

    let (max_depth, time_budget) = diff.limits();
    let deadline = Instant::now() + time_budget;
    let mut searcher = Searcher {
        tt,
        cancel: cancel.as_ref(),
        deadline,
        nodes: 0,
        stopped: false,
        killers: [[Move(0); 2]; MAX_PLY],
        history: history_hashes.to_vec(),
    };

    let mut best_mv = legal.items[0];
    let mut root_scores: Vec<(Move, i32)> = Vec::with_capacity(legal.len);

    for depth in 1..=max_depth {
        let mut iter_best_mv = best_mv;
        let mut iter_best_score = -INF;
        let mut iter_scores = Vec::with_capacity(legal.len);

        let mut ordered = legal;
        sort_moves(board, &mut ordered, best_mv.0, [Move(0); 2]);

        let us = board.side;
        searcher.history.push(board.hash);
        for i in 0..ordered.len {
            let mv = ordered.items[i];
            let undo = board.make_move(mv);
            debug_assert!(!board.in_check(us));
            let score = -searcher.negamax(board, depth - 1, -INF, INF, 1);
            board.unmake_move(mv, undo);
            if searcher.stopped {
                break;
            }
            iter_scores.push((mv, score));
            if score > iter_best_score {
                iter_best_score = score;
                iter_best_mv = mv;
            }
        }
        searcher.history.pop();

        if searcher.stopped {
            break;
        }
        best_mv = iter_best_mv;
        root_scores = iter_scores;
        if iter_best_score >= MATE_SCORE - 32 {
            break;
        }
    }

    if let Some(r) = rng.as_mut()
        && let Some(varied) = pick_root_candidate(&root_scores, diff, board.fullmove, r)
    {
        return Some(varied);
    }

    Some(best_mv)
}

const MATE_TT_SALT: u64 = 0x5A3C_9D1E_7B2F_4081;

/// Budget tracker for bounded Mate-in-N solving (prevents UI lag on complex custom boards).
pub struct MateBudget<'a> {
    cancel: &'a AtomicBool,
    deadline: Instant,
    nodes: u64,
    max_nodes: u64,
    pub aborted: bool,
}

impl<'a> MateBudget<'a> {
    pub fn interactive(cancel: &'a AtomicBool) -> Self {
        Self {
            cancel,
            deadline: Instant::now() + Duration::from_millis(2500),
            nodes: 0,
            max_nodes: 4_000_000,
            aborted: false,
        }
    }

    #[cfg(test)]
    pub fn test_budget(cancel: &'a AtomicBool) -> Self {
        Self {
            cancel,
            deadline: Instant::now() + Duration::from_millis(10_000),
            nodes: 0,
            max_nodes: 10_000_000,
            aborted: false,
        }
    }

    #[inline]
    fn check_stop(&mut self) -> bool {
        if self.aborted {
            return true;
        }
        self.nodes += 1;
        if (self.nodes & 1023) == 0
            && (self.cancel.load(Ordering::Relaxed)
                || self.nodes >= self.max_nodes
                || Instant::now() >= self.deadline)
        {
            self.aborted = true;
            return true;
        }
        false
    }
}

fn chebyshev_dist(a: u8, b: u8) -> u8 {
    let df = (a % 8).abs_diff(b % 8);
    let dr = (a / 8).abs_diff(b / 8);
    df.max(dr)
}

fn sort_by_scores(list: &mut MoveList, scores: &mut [i32; 256]) {
    let n = list.len;
    for i in 0..n {
        let mut best_i = i;
        let mut best_s = scores[i];
        for (j, &s) in scores.iter().enumerate().take(n).skip(i + 1) {
            if s > best_s {
                best_s = s;
                best_i = j;
            }
        }
        if best_i != i {
            list.items.swap(i, best_i);
            scores.swap(i, best_i);
        }
    }
}

fn order_attacker_moves(board: &mut Board, moves: &mut MoveList) {
    let n = moves.len;
    if n <= 1 {
        return;
    }
    let enemy_king = board.king_sq(board.side.flip());
    let mut scores = [0i32; 256];
    for (i, slot) in scores.iter_mut().enumerate().take(n) {
        let mv = moves.items[i];
        let u = board.make_move(mv);
        let gives_check = board.in_check(board.side);
        board.unmake_move(mv, u);

        let mut sc = 0i32;
        let cap_or_promo = mv.is_capture() || mv.promotion().is_some();
        if gives_check && cap_or_promo {
            sc += 400;
        } else if gives_check {
            sc += 300;
        } else if cap_or_promo {
            sc += 150;
        }
        if let Some(ek) = enemy_king
            && chebyshev_dist(mv.to_sq(), ek) <= 2
        {
            sc += 50;
        }
        *slot = sc;
    }
    sort_by_scores(moves, &mut scores);
}

fn order_defender_moves(board: &mut Board, moves: &mut MoveList) {
    let n = moves.len;
    if n <= 1 {
        return;
    }
    let us = board.side;
    let own_king = board.king_sq(us);
    let mut scores = [0i32; 256];
    for (i, slot) in scores.iter_mut().enumerate().take(n) {
        let mv = moves.items[i];
        let mut sc = 0i32;
        if mv.is_capture() {
            let victim = if mv.is_ep() {
                0
            } else {
                board
                    .piece_at(usize::from(mv.to_sq()))
                    .map_or(0, |p| p.kind.idx() as i32)
            };
            sc += 120 + victim * 35;
        }
        if own_king == Some(mv.src_sq()) {
            sc += 180;
        }
        let u = board.make_move(mv);
        if board.in_check(board.side) {
            sc += 240;
        }
        board.unmake_move(mv, u);
        *slot = sc;
    }
    sort_by_scores(moves, &mut scores);
}

pub fn find_mate_in_1(board: &mut Board) -> Option<Move> {
    let moves = board.legal_moves();
    for &mv in moves.as_slice() {
        let undo = board.make_move(mv);
        let mate = board.is_checkmate();
        board.unmake_move(mv, undo);
        if mate {
            return Some(mv);
        }
    }
    None
}

fn can_force_mate_in(
    board: &mut Board,
    moves_left: u8,
    budget: &mut MateBudget<'_>,
    tt: &mut TranspositionTable,
) -> bool {
    if budget.check_stop() || moves_left == 0 {
        return false;
    }
    if moves_left == 1 {
        return find_mate_in_1(board).is_some();
    }

    let tt_key = board.hash ^ MATE_TT_SALT;
    if let Some(entry) = tt.probe(tt_key) {
        if entry.bound == BOUND_LOWER && entry.depth <= moves_left {
            return true;
        }
        if entry.bound == BOUND_UPPER && entry.depth >= moves_left {
            return false;
        }
    }

    let mut legal = board.legal_moves();
    if legal.len == 0 {
        return false;
    }
    order_attacker_moves(board, &mut legal);

    for i in 0..legal.len {
        let mv = legal.items[i];
        let u = board.make_move(mv);
        if board.is_checkmate() {
            board.unmake_move(mv, u);
            tt.store(tt_key, mv.0, MATE_SCORE as i16, 1, BOUND_LOWER);
            return true;
        }
        let forced = all_replies_mated_in(board, moves_left - 1, budget, tt);
        board.unmake_move(mv, u);
        if budget.aborted {
            return false;
        }
        if forced {
            tt.store(tt_key, mv.0, MATE_SCORE as i16, moves_left, BOUND_LOWER);
            return true;
        }
    }

    tt.store(tt_key, 0, 0, moves_left, BOUND_UPPER);
    false
}

fn all_replies_mated_in(
    board: &mut Board,
    attacker_moves_left: u8,
    budget: &mut MateBudget<'_>,
    tt: &mut TranspositionTable,
) -> bool {
    if budget.check_stop() {
        return false;
    }
    let mut replies = board.legal_moves();
    if replies.len == 0 {
        return board.in_check(board.side);
    }
    order_defender_moves(board, &mut replies);

    for i in 0..replies.len {
        let rep = replies.items[i];
        let u = board.make_move(rep);
        let mated = can_force_mate_in(board, attacker_moves_left, budget, tt);
        board.unmake_move(rep, u);
        if budget.aborted || !mated {
            return false;
        }
    }
    true
}

pub fn is_forced_mate_move(
    board: &mut Board,
    mv: Move,
    moves_left: u8,
    budget: &mut MateBudget<'_>,
    tt: &mut TranspositionTable,
) -> bool {
    let undo = board.make_move(mv);
    if board.is_checkmate() {
        board.unmake_move(mv, undo);
        return true;
    }
    if moves_left <= 1 {
        board.unmake_move(mv, undo);
        return false;
    }
    let forced = all_replies_mated_in(board, moves_left - 1, budget, tt);
    board.unmake_move(mv, undo);
    forced && !budget.aborted
}

pub fn find_forced_mate(
    board: &mut Board,
    moves_left: u8,
    budget: &mut MateBudget<'_>,
    tt: &mut TranspositionTable,
) -> Option<Move> {
    if moves_left == 0 {
        return None;
    }
    if moves_left == 1 {
        return find_mate_in_1(board);
    }
    let mut legal = board.legal_moves();
    order_attacker_moves(board, &mut legal);
    for i in 0..legal.len {
        let mv = legal.items[i];
        if is_forced_mate_move(board, mv, moves_left, budget, tt) {
            return Some(mv);
        }
        if budget.aborted {
            return None;
        }
    }
    None
}

/// Picks the stubbornest legal opponent reply after a forced mate move (`attacker_moves_left` >= 1).
#[cfg(test)]
pub fn best_delaying_reply(
    board: &mut Board,
    attacker_moves_left: u8,
    budget: &mut MateBudget<'_>,
    tt: &mut TranspositionTable,
) -> Option<Move> {
    if attacker_moves_left <= 1 {
        return best_delaying_reply_for_mate_in_1(board);
    }
    let replies = board.legal_moves();
    let mut best_rep = None;
    let mut best_rank = i32::MIN;
    for &rep in replies.as_slice() {
        let u = board.make_move(rep);
        let checks = board.in_check(board.side);
        let resists_shorter = !can_force_mate_in(board, attacker_moves_left - 1, budget, tt);
        let survives_target = !budget.aborted
            && (resists_shorter || can_force_mate_in(board, attacker_moves_left, budget, tt));
        board.unmake_move(rep, u);
        if budget.aborted {
            break;
        }
        if survives_target {
            let rank = (if resists_shorter { 500 } else { 0 })
                + (if checks { 100 } else { 0 })
                + (if rep.is_capture() { 20 } else { 0 });
            if rank > best_rank {
                best_rank = rank;
                best_rep = Some(rep);
            }
        }
    }
    best_rep.or_else(|| replies.as_slice().first().copied())
}

/// Picks the stubbornest legal opponent reply that still leaves a Mate-in-1.
#[cfg(test)]
pub fn best_delaying_reply_for_mate_in_1(board: &mut Board) -> Option<Move> {
    let replies = board.legal_moves();
    let mut best_rep = None;
    let mut best_rank = i32::MIN;
    for &rep in replies.as_slice() {
        let u = board.make_move(rep);
        let checks = board.in_check(board.side);
        let next_moves = board.legal_moves();
        let mut m1_count = 0i32;
        for &nm in next_moves.as_slice() {
            let u2 = board.make_move(nm);
            if board.is_checkmate() {
                m1_count += 1;
            }
            board.unmake_move(nm, u2);
        }
        board.unmake_move(rep, u);
        if m1_count > 0 {
            let rank = (if checks { 100 } else { 0 }) + (if rep.is_capture() { 20 } else { 0 })
                - m1_count * 5;
            if rank > best_rank {
                best_rank = rank;
                best_rep = Some(rep);
            }
        }
    }
    best_rep.or_else(|| replies.as_slice().first().copied())
}

/// Scores a candidate defender reply that already escaped forced mate (higher = better for defender).
/// Called right after `board.make_move(rep)`, so `board.side` is the attacker.
fn defender_escape_score(
    board: &mut Board,
    rep: Move,
    checks_attacker: bool,
    tt: &mut TranspositionTable,
    cancel: &AtomicBool,
) -> i32 {
    if board.is_checkmate() {
        return 100_000;
    }
    if board.legal_moves().len == 0 || board.is_insufficient_material() {
        return 0;
    }
    let stand_pat = evaluate(board);
    let mut searcher = Searcher {
        tt,
        cancel,
        deadline: Instant::now() + Duration::from_millis(4),
        nodes: 0,
        stopped: false,
        killers: [[Move(0); 2]; MAX_PLY],
        history: Vec::new(),
    };
    let q = searcher.qsearch(board, -INF, INF, 0);
    let att_eval = if searcher.stopped { stand_pat } else { q };
    -att_eval + (if checks_attacker { 45 } else { 0 }) + (if rep.is_capture() { 15 } else { 0 })
}

/// Picks the best defender reply after any legal human move in Mate mode:
/// escapes/punishes off-line moves first, otherwise delays as stubbornly as possible.
pub fn best_puzzle_reply(
    board: &mut Board,
    attacker_moves_left: u8,
    budget: &mut MateBudget<'_>,
    tt: &mut TranspositionTable,
) -> Option<Move> {
    let mut replies = board.legal_moves();
    if replies.len == 0 {
        return None;
    }
    order_defender_moves(board, &mut replies);

    let mut best_escape: Option<(Move, i32)> = None;
    let mut best_delay: Option<(Move, i32)> = None;
    let mut checked_escapes = 0usize;

    for i in 0..replies.len {
        let rep = replies.items[i];
        let u = board.make_move(rep);
        if board.is_checkmate() {
            board.unmake_move(rep, u);
            return Some(rep);
        }
        let checks_attacker = board.in_check(board.side);

        if attacker_moves_left <= 1 {
            let next_moves = board.legal_moves();
            let mut m1_count = 0i32;
            for &nm in next_moves.as_slice() {
                let u2 = board.make_move(nm);
                if board.is_checkmate() {
                    m1_count += 1;
                }
                board.unmake_move(nm, u2);
            }
            if m1_count == 0 {
                let sc = defender_escape_score(board, rep, checks_attacker, tt, budget.cancel);
                if best_escape.is_none_or(|(_, best_sc)| sc > best_sc) {
                    best_escape = Some((rep, sc));
                }
                checked_escapes += 1;
            } else if best_escape.is_none() {
                let rank = (if checks_attacker { 100 } else { 0 })
                    + (if rep.is_capture() { 20 } else { 0 })
                    - m1_count * 5;
                if best_delay.is_none_or(|(_, best_r)| rank > best_r) {
                    best_delay = Some((rep, rank));
                }
            }
        } else {
            let mated = if board.legal_moves().len == 0 || board.is_insufficient_material() {
                false
            } else {
                can_force_mate_in(board, attacker_moves_left, budget, tt)
            };
            if budget.aborted {
                board.unmake_move(rep, u);
                break;
            }
            if !mated {
                let sc = defender_escape_score(board, rep, checks_attacker, tt, budget.cancel);
                if best_escape.is_none_or(|(_, best_sc)| sc > best_sc) {
                    best_escape = Some((rep, sc));
                }
                checked_escapes += 1;
            } else if best_escape.is_none() {
                let resists_shorter =
                    !can_force_mate_in(board, attacker_moves_left - 1, budget, tt);
                if budget.aborted {
                    board.unmake_move(rep, u);
                    break;
                }
                let rank = (if resists_shorter { 500 } else { 0 })
                    + (if checks_attacker { 100 } else { 0 })
                    + (if rep.is_capture() { 20 } else { 0 });
                if best_delay.is_none_or(|(_, best_r)| rank > best_r) {
                    best_delay = Some((rep, rank));
                }
            }
        }

        board.unmake_move(rep, u);
        if attacker_moves_left >= 2
            && best_escape.is_some()
            && (checked_escapes >= 12 || budget.nodes >= budget.max_nodes / 3)
        {
            break;
        }
    }

    best_escape
        .map(|(m, _)| m)
        .or_else(|| best_delay.map(|(m, _)| m))
        .or_else(|| replies.as_slice().first().copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mate_solver_finds_m2_m3_and_delaying_reply() {
        let cancel = AtomicBool::new(false);
        let mut tt = TranspositionTable::new();

        // Forced M2 (Rook Roller)
        let mut b2 = Board::from_fen("7k/8/5K2/8/8/8/R7/1R6 w - - 0 1").unwrap();
        let mut bud2 = MateBudget::test_budget(&cancel);
        let mv2 = find_forced_mate(&mut b2, 2, &mut bud2, &mut tt).unwrap();
        assert!(is_forced_mate_move(&mut b2, mv2, 2, &mut bud2, &mut tt));

        // Forced M3 (Philidor Smother) -> must NOT have M2, must find 1. Nf5->h6+
        let mut b3 = Board::from_fen("5rk1/6pp/8/5N2/8/1Q6/8/6K1 w - - 0 1").unwrap();
        let mut bud3 = MateBudget::test_budget(&cancel);
        assert!(find_forced_mate(&mut b3, 2, &mut bud3, &mut tt).is_none());
        let mv3 = find_forced_mate(&mut b3, 3, &mut bud3, &mut tt).unwrap();
        assert_eq!(mv3.uci(), "f5h6");
        let _ = b3.make_move(mv3);
        let rep = best_delaying_reply(&mut b3, 2, &mut bud3, &mut tt).unwrap();
        assert_eq!(rep.uci(), "g8h8");
    }

    #[test]
    fn puzzle_reply_escapes_bad_move_and_delays_good_move() {
        let cancel = AtomicBool::new(false);
        let mut tt = TranspositionTable::new();

        // #94 Black Rook & King (M3): wrong 1... Rc1+ lets White escape M2; winning Move 1 keeps forced M2.
        let mut b_bad = Board::from_fen("8/8/8/8/2r5/4k3/8/6K1 b - - 0 1").unwrap();
        let rc1 = b_bad
            .legal_moves()
            .as_slice()
            .iter()
            .find(|m| m.uci() == "c4c1")
            .copied()
            .unwrap();
        let _ = b_bad.make_move(rc1);
        let mut bud_bad = MateBudget::test_budget(&cancel);
        let rep_bad = best_puzzle_reply(&mut b_bad, 2, &mut bud_bad, &mut tt).unwrap();
        let _ = b_bad.make_move(rep_bad);
        assert!(find_forced_mate(&mut b_bad, 2, &mut bud_bad, &mut tt).is_none());

        let mut b_good = Board::from_fen("8/8/8/8/2r5/4k3/8/6K1 b - - 0 1").unwrap();
        let mut bud_good = MateBudget::test_budget(&cancel);
        let win1 = find_forced_mate(&mut b_good, 3, &mut bud_good, &mut tt).unwrap();
        let _ = b_good.make_move(win1);
        let rep_good = best_puzzle_reply(&mut b_good, 2, &mut bud_good, &mut tt).unwrap();
        let _ = b_good.make_move(rep_good);
        assert!(find_forced_mate(&mut b_good, 2, &mut bud_good, &mut tt).is_some());

        // Defender captures hanging attacker Queen to escape M1 rather than sliding aside.
        let mut b_cap = Board::from_fen("6k1/5pQp/8/8/8/8/5PPP/6K1 b - - 0 1").unwrap();
        let mut bud_cap = MateBudget::test_budget(&cancel);
        let cap_rep = best_puzzle_reply(&mut b_cap, 1, &mut bud_cap, &mut tt).unwrap();
        assert_eq!(cap_rep.uci(), "g8g7");
    }

    #[test]
    fn ai_finds_mate_in_1_and_hanging_queen() {
        let mut tt = TranspositionTable::new();
        let cancel = Arc::new(AtomicBool::new(false));

        // White Qa4# or Qd8#? Back-rank mate: White Rook e1->e8#
        let mut m1 = Board::from_fen("6k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1").unwrap();
        let mv = choose_best_move(&mut m1, &[], Difficulty::Easy, &mut tt, &cancel, None).unwrap();
        assert_eq!(mv.uci(), "e1e8");
        let mv_seeded =
            choose_best_move(&mut m1, &[], Difficulty::Easy, &mut tt, &cancel, Some(42)).unwrap();
        assert_eq!(mv_seeded.uci(), "e1e8");

        // Free queen on d5 capture by White Knight c3xd5
        let mut cap =
            Board::from_fen("rnb1kbnr/ppp1pppp/8/3q4/8/2N5/PPPPPPPP/R1BQKBNR w KQkq - 0 1")
                .unwrap();
        let mv2 = choose_best_move(&mut cap, &[], Difficulty::Med, &mut tt, &cancel, None).unwrap();
        assert_eq!(mv2.to_sq(), 3 * 8 + 3 + 8); // d5 = file 3, rank 4 -> 4*8+3 = 35
        let _ = 35;
        assert_eq!(mv2.uci(), "c3d5");
        let mv2_seeded =
            choose_best_move(&mut cap, &[], Difficulty::Med, &mut tt, &cancel, Some(42)).unwrap();
        assert_eq!(mv2_seeded.uci(), "c3d5");
    }

    #[test]
    fn ai_respects_cancel_flag_and_returns_legal_move() {
        let mut b = Board::startpos();
        let mut tt = TranspositionTable::new();
        let cancel = Arc::new(AtomicBool::new(true));
        let mv = choose_best_move(&mut b, &[], Difficulty::Hard, &mut tt, &cancel, None).unwrap();
        let legal = b.legal_moves();
        assert!(legal.as_slice().contains(&mv));
    }

    #[test]
    fn opening_variety_across_all_difficulties() {
        let mut after_e4 = Board::startpos();
        let e4 = after_e4
            .legal_moves()
            .as_slice()
            .iter()
            .find(|m| m.uci() == "e2e4")
            .copied()
            .unwrap();
        let _ = after_e4.make_move(e4);

        let mut after_d4 = Board::startpos();
        let d4 = after_d4
            .legal_moves()
            .as_slice()
            .iter()
            .find(|m| m.uci() == "d2d4")
            .copied()
            .unwrap();
        let _ = after_d4.make_move(d4);

        let positions = [
            ("startpos", Board::startpos()),
            ("after_e4", after_e4),
            ("after_d4", after_d4),
        ];

        let cancel = Arc::new(AtomicBool::new(false));
        for (pos_name, base_board) in &positions {
            for diff in [Difficulty::Easy, Difficulty::Med, Difficulty::Hard] {
                let mut det_moves: Vec<u16> = Vec::new();
                for _ in 0..3 {
                    let mut b = base_board.clone();
                    let mut tt = TranspositionTable::new();
                    let mv = choose_best_move(&mut b, &[], diff, &mut tt, &cancel, None).unwrap();
                    if !det_moves.contains(&mv.0) {
                        det_moves.push(mv.0);
                    }
                }
                assert_eq!(
                    det_moves.len(),
                    1,
                    "{pos_name} {:?} with seed=None must be deterministic",
                    diff
                );

                let mut distinct: Vec<u16> = Vec::new();
                for seed in 1u64..=20 {
                    let mut b = base_board.clone();
                    let mut tt = TranspositionTable::new();
                    let mv =
                        choose_best_move(&mut b, &[], diff, &mut tt, &cancel, Some(seed)).unwrap();
                    assert!(
                        base_board.clone().legal_moves().as_slice().contains(&mv),
                        "{pos_name} {:?} returned illegal move {}",
                        diff,
                        mv.uci()
                    );
                    if !distinct.contains(&mv.0) {
                        distinct.push(mv.0);
                    }
                }
                println!(
                    "{pos_name} {:?}: deterministic={} seeded(20)={}",
                    diff,
                    det_moves.len(),
                    distinct.len()
                );
                assert!(
                    distinct.len() >= 3,
                    "{pos_name} {:?} produced only {} distinct moves across 20 seeds",
                    diff,
                    distinct.len()
                );
            }
        }
    }
}
