use std::fmt;

pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Color {
    White = 0,
    Black = 1,
}

impl Color {
    #[inline]
    pub const fn flip(self) -> Self {
        match self {
            Self::White => Self::Black,
            Self::Black => Self::White,
        }
    }

    #[inline]
    pub const fn idx(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PieceKind {
    Pawn = 0,
    Knight = 1,
    Bishop = 2,
    Rook = 3,
    Queen = 4,
    King = 5,
}

impl PieceKind {
    #[inline]
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Pawn),
            1 => Some(Self::Knight),
            2 => Some(Self::Bishop),
            3 => Some(Self::Rook),
            4 => Some(Self::Queen),
            5 => Some(Self::King),
            _ => None,
        }
    }

    #[inline]
    pub const fn idx(self) -> usize {
        self as usize
    }

    pub const fn letter(self) -> char {
        match self {
            Self::Pawn => 'P',
            Self::Knight => 'N',
            Self::Bishop => 'B',
            Self::Rook => 'R',
            Self::Queen => 'Q',
            Self::King => 'K',
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub color: Color,
    pub kind: PieceKind,
}

impl Piece {
    #[inline]
    pub const fn code(self) -> usize {
        self.color.idx() * 6 + self.kind.idx()
    }

    #[inline]
    pub const fn from_code(code: u8) -> Option<Self> {
        if code >= 12 {
            None
        } else {
            let color = if code < 6 { Color::White } else { Color::Black };
            let Some(kind) = PieceKind::from_u8(code % 6) else {
                return None;
            };
            Some(Self { color, kind })
        }
    }
}

pub const FLAG_QUIET: u16 = 0;
pub const FLAG_DOUBLE_PUSH: u16 = 1;
pub const FLAG_CASTLE_K: u16 = 2;
pub const FLAG_CASTLE_Q: u16 = 3;
pub const FLAG_CAPTURE: u16 = 4;
pub const FLAG_EP: u16 = 5;
pub const FLAG_PROMO_N: u16 = 8;
pub const FLAG_PROMO_B: u16 = 9;
pub const FLAG_PROMO_R: u16 = 10;
pub const FLAG_PROMO_Q: u16 = 11;
pub const FLAG_PROMO_CAP_N: u16 = 12;
pub const FLAG_PROMO_CAP_B: u16 = 13;
pub const FLAG_PROMO_CAP_R: u16 = 14;
pub const FLAG_PROMO_CAP_Q: u16 = 15;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Move(pub u16);

impl Move {
    #[inline]
    pub const fn new(from: u8, to: u8, flag: u16) -> Self {
        Self((from as u16) | ((to as u16) << 6) | (flag << 12))
    }

    #[inline]
    pub const fn src_sq(self) -> u8 {
        (self.0 & 0x3F) as u8
    }

    #[inline]
    pub const fn to_sq(self) -> u8 {
        ((self.0 >> 6) & 0x3F) as u8
    }

    #[inline]
    pub const fn flag(self) -> u16 {
        (self.0 >> 12) & 0xF
    }

    #[inline]
    pub const fn is_capture(self) -> bool {
        let f = self.flag();
        (f & 0b0100) != 0 || f == FLAG_EP
    }

    #[inline]
    pub const fn is_ep(self) -> bool {
        self.flag() == FLAG_EP
    }

    #[inline]
    pub const fn promotion(self) -> Option<PieceKind> {
        let f = self.flag();
        if (f & 0b1000) == 0 {
            return None;
        }
        match f & 0b0011 {
            0 => Some(PieceKind::Knight),
            1 => Some(PieceKind::Bishop),
            2 => Some(PieceKind::Rook),
            _ => Some(PieceKind::Queen),
        }
    }

    #[inline]
    pub fn uci(self) -> String {
        let f = self.src_sq();
        let t = self.to_sq();
        let mut s = format!(
            "{}{}{}{}",
            (b'a' + (f % 8)) as char,
            (b'1' + (f / 8)) as char,
            (b'a' + (t % 8)) as char,
            (b'1' + (t / 8)) as char,
        );
        if let Some(p) = self.promotion() {
            s.push(p.letter().to_ascii_lowercase());
        }
        s
    }
}

impl fmt::Debug for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.uci())
    }
}

#[derive(Clone, Copy)]
pub struct UndoInfo {
    captured: u8,
    castling: u8,
    ep_sq: u8,
    halfmove: u16,
    hash: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct MoveList {
    pub items: [Move; 256],
    pub len: usize,
}

impl Default for MoveList {
    fn default() -> Self {
        Self::new()
    }
}

impl MoveList {
    #[inline]
    pub const fn new() -> Self {
        Self {
            items: [Move(0); 256],
            len: 0,
        }
    }

    #[inline]
    pub fn push(&mut self, mv: Move) {
        self.items[self.len] = mv;
        self.len += 1;
    }

    #[inline]
    pub fn as_slice(&self) -> &[Move] {
        &self.items[..self.len]
    }
}

const CASTLE_MASK: [u8; 64] = {
    let mut m = [0x0Fu8; 64];
    m[0] = 0x0F & !2; // a1 removes WQ
    m[4] = 0x0F & !3; // e1 removes WK + WQ
    m[7] = 0x0F & !1; // h1 removes WK
    m[56] = 0x0F & !8; // a8 removes BQ
    m[60] = 0x0F & !12; // e8 removes BK + BQ
    m[63] = 0x0F & !4; // h8 removes BK
    m
};

const NOT_A_FILE: u64 = 0xFEFE_FEFE_FEFE_FEFE;
const NOT_H_FILE: u64 = 0x7F7F_7F7F_7F7F_7F7F;
const NOT_AB_FILE: u64 = 0xFCFC_FCFC_FCFC_FCFC;
const NOT_GH_FILE: u64 = 0x3F3F_3F3F_3F3F_3F3F;

const KNIGHT_ATT: [u64; 64] = {
    let mut table = [0u64; 64];
    let mut sq = 0;
    while sq < 64 {
        let b = 1u64 << sq;
        let mut att = 0u64;
        att |= (b & NOT_H_FILE) << 17;
        att |= (b & NOT_A_FILE) << 15;
        att |= (b & NOT_GH_FILE) << 10;
        att |= (b & NOT_AB_FILE) << 6;
        att |= (b & NOT_A_FILE) >> 17;
        att |= (b & NOT_H_FILE) >> 15;
        att |= (b & NOT_AB_FILE) >> 10;
        att |= (b & NOT_GH_FILE) >> 6;
        table[sq] = att;
        sq += 1;
    }
    table
};

const KING_ATT: [u64; 64] = {
    let mut table = [0u64; 64];
    let mut sq = 0;
    while sq < 64 {
        let b = 1u64 << sq;
        let mut att = 0u64;
        att |= b << 8;
        att |= b >> 8;
        att |= (b & NOT_H_FILE) << 1;
        att |= (b & NOT_A_FILE) >> 1;
        att |= (b & NOT_H_FILE) << 9;
        att |= (b & NOT_A_FILE) << 7;
        att |= (b & NOT_H_FILE) >> 7;
        att |= (b & NOT_A_FILE) >> 9;
        table[sq] = att;
        sq += 1;
    }
    table
};

const PAWN_ATT: [[u64; 64]; 2] = {
    let mut table = [[0u64; 64]; 2];
    let mut sq = 0;
    while sq < 64 {
        let b = 1u64 << sq;
        table[0][sq] = ((b & NOT_H_FILE) << 9) | ((b & NOT_A_FILE) << 7);
        table[1][sq] = ((b & NOT_H_FILE) >> 7) | ((b & NOT_A_FILE) >> 9);
        sq += 1;
    }
    table
};

// Direction order: 0=N(+8), 1=E(+1), 2=NE(+9), 3=NW(+7), 4=S(-8), 5=W(-1), 6=SE(-7), 7=SW(-9)
const RAYS: [[u64; 64]; 8] = {
    let deltas: [(i32, i32); 8] = [
        (0, 1),   // N
        (1, 0),   // E
        (1, 1),   // NE
        (-1, 1),  // NW
        (0, -1),  // S
        (-1, 0),  // W
        (1, -1),  // SE
        (-1, -1), // SW
    ];
    let mut table = [[0u64; 64]; 8];
    let mut dir = 0;
    while dir < 8 {
        let (df, dr) = deltas[dir];
        let mut sq = 0;
        while sq < 64 {
            let mut f = (sq % 8) as i32 + df;
            let mut r = (sq / 8) as i32 + dr;
            let mut mask = 0u64;
            while f >= 0 && f < 8 && r >= 0 && r < 8 {
                mask |= 1u64 << (r * 8 + f);
                f += df;
                r += dr;
            }
            table[dir][sq] = mask;
            sq += 1;
        }
        dir += 1;
    }
    table
};

#[inline]
const fn pos_ray_attacks(dir: usize, sq: usize, occ: u64) -> u64 {
    let mut att = RAYS[dir][sq];
    let blockers = att & occ;
    if blockers != 0 {
        let blocker = blockers.trailing_zeros() as usize;
        att ^= RAYS[dir][blocker];
    }
    att
}

#[inline]
const fn neg_ray_attacks(dir: usize, sq: usize, occ: u64) -> u64 {
    let mut att = RAYS[dir][sq];
    let blockers = att & occ;
    if blockers != 0 {
        let blocker = 63 - blockers.leading_zeros() as usize;
        att ^= RAYS[dir][blocker];
    }
    att
}

#[inline]
pub const fn rook_attacks(sq: usize, occ: u64) -> u64 {
    pos_ray_attacks(0, sq, occ)
        | pos_ray_attacks(1, sq, occ)
        | neg_ray_attacks(4, sq, occ)
        | neg_ray_attacks(5, sq, occ)
}

#[inline]
pub const fn bishop_attacks(sq: usize, occ: u64) -> u64 {
    pos_ray_attacks(2, sq, occ)
        | pos_ray_attacks(3, sq, occ)
        | neg_ray_attacks(6, sq, occ)
        | neg_ray_attacks(7, sq, occ)
}

const fn splitmix64(x: u64) -> (u64, u64) {
    let next = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = next;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (next, z ^ (z >> 31))
}

struct ZobristKeys {
    pieces: [[u64; 64]; 12],
    side: u64,
    castle: [u64; 16],
    ep: [u64; 8],
}

const ZOBRIST: ZobristKeys = {
    let mut seed = 0x4650_4C59_4348_4553u64;
    let mut pieces = [[0u64; 64]; 12];
    let mut p = 0;
    while p < 12 {
        let mut sq = 0;
        while sq < 64 {
            let (ns, val) = splitmix64(seed);
            seed = ns;
            pieces[p][sq] = val;
            sq += 1;
        }
        p += 1;
    }
    let (ns, side) = splitmix64(seed);
    seed = ns;
    let mut castle = [0u64; 16];
    let mut c = 0;
    while c < 16 {
        let (ns2, val) = splitmix64(seed);
        seed = ns2;
        castle[c] = val;
        c += 1;
    }
    let mut ep = [0u64; 8];
    let mut f = 0;
    while f < 8 {
        let (ns3, val) = splitmix64(seed);
        seed = ns3;
        ep[f] = val;
        f += 1;
    }
    ZobristKeys {
        pieces,
        side,
        castle,
        ep,
    }
};

const EMPTY_CELL: u8 = 255;
const NO_EP: u8 = 255;

#[derive(Clone)]
pub struct Board {
    pub pieces: [u64; 12],
    pub occ: [u64; 2],
    pub all_occ: u64,
    mailbox: [u8; 64],
    pub side: Color,
    pub castling: u8,
    ep_sq: u8,
    pub halfmove: u16,
    pub fullmove: u16,
    pub hash: u64,
}

impl Default for Board {
    fn default() -> Self {
        Self::startpos()
    }
}

impl Board {
    pub fn empty() -> Self {
        Self {
            pieces: [0; 12],
            occ: [0; 2],
            all_occ: 0,
            mailbox: [EMPTY_CELL; 64],
            side: Color::White,
            castling: 0,
            ep_sq: NO_EP,
            halfmove: 0,
            fullmove: 1,
            hash: 0,
        }
    }

    pub fn startpos() -> Self {
        Self::from_fen(START_FEN).expect("valid startpos FEN")
    }

    #[inline]
    pub fn piece_at(&self, sq: usize) -> Option<Piece> {
        Piece::from_code(self.mailbox[sq])
    }

    #[cfg(test)]
    #[inline]
    pub fn ep_square(&self) -> Option<u8> {
        if self.ep_sq < 64 {
            Some(self.ep_sq)
        } else {
            None
        }
    }

    #[inline]
    pub fn king_sq(&self, color: Color) -> Option<u8> {
        let bb = self.pieces[color.idx() * 6 + PieceKind::King.idx()];
        if bb == 0 {
            None
        } else {
            Some(bb.trailing_zeros() as u8)
        }
    }

    pub fn put_piece(&mut self, sq: usize, piece: Piece) {
        let code = piece.code();
        let bit = 1u64 << sq;
        self.pieces[code] |= bit;
        self.occ[piece.color.idx()] |= bit;
        self.all_occ |= bit;
        self.mailbox[sq] = code as u8;
    }

    #[inline]
    fn remove_piece_raw(&mut self, sq: usize, code: usize) {
        let bit = 1u64 << sq;
        self.pieces[code] &= !bit;
        self.occ[code / 6] &= !bit;
        self.all_occ &= !bit;
        self.mailbox[sq] = EMPTY_CELL;
        self.hash ^= ZOBRIST.pieces[code][sq];
    }

    #[inline]
    fn add_piece_raw(&mut self, sq: usize, code: usize) {
        let bit = 1u64 << sq;
        self.pieces[code] |= bit;
        self.occ[code / 6] |= bit;
        self.all_occ |= bit;
        self.mailbox[sq] = code as u8;
        self.hash ^= ZOBRIST.pieces[code][sq];
    }

    pub fn recompute_hash(&self) -> u64 {
        let mut h = 0u64;
        for (sq, &code) in self.mailbox.iter().enumerate() {
            if code < 12 {
                h ^= ZOBRIST.pieces[usize::from(code)][sq];
            }
        }
        if self.side == Color::Black {
            h ^= ZOBRIST.side;
        }
        h ^= ZOBRIST.castle[usize::from(self.castling & 0x0F)];
        if self.ep_sq < 64 {
            h ^= ZOBRIST.ep[usize::from(self.ep_sq % 8)];
        }
        h
    }

    pub fn from_fen(fen: &str) -> Result<Self, &'static str> {
        let parts: Vec<&str> = fen.split_whitespace().collect();
        if parts.len() < 4 {
            return Err("FEN missing fields");
        }
        let mut b = Self::empty();
        let ranks: Vec<&str> = parts[0].split('/').collect();
        if ranks.len() != 8 {
            return Err("FEN rank count != 8");
        }
        for (r_idx, row) in ranks.iter().enumerate() {
            let rank = 7 - r_idx;
            let mut file = 0usize;
            for ch in row.chars() {
                if let Some(d) = ch.to_digit(10) {
                    file += d as usize;
                } else {
                    if file >= 8 {
                        return Err("FEN rank overflow");
                    }
                    let piece = match ch {
                        'P' => Piece {
                            color: Color::White,
                            kind: PieceKind::Pawn,
                        },
                        'N' => Piece {
                            color: Color::White,
                            kind: PieceKind::Knight,
                        },
                        'B' => Piece {
                            color: Color::White,
                            kind: PieceKind::Bishop,
                        },
                        'R' => Piece {
                            color: Color::White,
                            kind: PieceKind::Rook,
                        },
                        'Q' => Piece {
                            color: Color::White,
                            kind: PieceKind::Queen,
                        },
                        'K' => Piece {
                            color: Color::White,
                            kind: PieceKind::King,
                        },
                        'p' => Piece {
                            color: Color::Black,
                            kind: PieceKind::Pawn,
                        },
                        'n' => Piece {
                            color: Color::Black,
                            kind: PieceKind::Knight,
                        },
                        'b' => Piece {
                            color: Color::Black,
                            kind: PieceKind::Bishop,
                        },
                        'r' => Piece {
                            color: Color::Black,
                            kind: PieceKind::Rook,
                        },
                        'q' => Piece {
                            color: Color::Black,
                            kind: PieceKind::Queen,
                        },
                        'k' => Piece {
                            color: Color::Black,
                            kind: PieceKind::King,
                        },
                        _ => return Err("Invalid FEN piece char"),
                    };
                    b.put_piece(rank * 8 + file, piece);
                    file += 1;
                }
            }
            if file != 8 {
                return Err("FEN rank width != 8");
            }
        }

        b.side = match parts[1] {
            "w" => Color::White,
            "b" => Color::Black,
            _ => return Err("Invalid FEN side"),
        };

        if parts[2] != "-" {
            for ch in parts[2].chars() {
                match ch {
                    'K' => b.castling |= 1,
                    'Q' => b.castling |= 2,
                    'k' => b.castling |= 4,
                    'q' => b.castling |= 8,
                    _ => return Err("Invalid castling char"),
                }
            }
        }

        if parts[3] != "-" {
            let bytes = parts[3].as_bytes();
            if bytes.len() != 2
                || !(b'a'..=b'h').contains(&bytes[0])
                || !(b'1'..=b'8').contains(&bytes[1])
            {
                return Err("Invalid EP square");
            }
            b.ep_sq = (bytes[1] - b'1') * 8 + (bytes[0] - b'a');
        }

        if let Some(hm) = parts.get(4) {
            b.halfmove = hm.parse().unwrap_or(0);
        }
        if let Some(fm) = parts.get(5) {
            b.fullmove = fm.parse().unwrap_or(1).max(1);
        }
        b.hash = b.recompute_hash();
        Ok(b)
    }

    #[cfg(test)]
    pub fn to_fen(&self) -> String {
        let mut s = String::with_capacity(64);
        for rank in (0..8).rev() {
            let mut empty = 0u8;
            for file in 0..8 {
                if let Some(p) = self.piece_at(rank * 8 + file) {
                    if empty > 0 {
                        s.push((b'0' + empty) as char);
                        empty = 0;
                    }
                    let ch = p.kind.letter();
                    s.push(if p.color == Color::White {
                        ch
                    } else {
                        ch.to_ascii_lowercase()
                    });
                } else {
                    empty += 1;
                }
            }
            if empty > 0 {
                s.push((b'0' + empty) as char);
            }
            if rank > 0 {
                s.push('/');
            }
        }

        s.push(' ');
        s.push(if self.side == Color::White { 'w' } else { 'b' });
        s.push(' ');
        if self.castling == 0 {
            s.push('-');
        } else {
            if self.castling & 1 != 0 {
                s.push('K');
            }
            if self.castling & 2 != 0 {
                s.push('Q');
            }
            if self.castling & 4 != 0 {
                s.push('k');
            }
            if self.castling & 8 != 0 {
                s.push('q');
            }
        }
        s.push(' ');
        if let Some(ep) = self.ep_square() {
            s.push((b'a' + (ep % 8)) as char);
            s.push((b'1' + (ep / 8)) as char);
        } else {
            s.push('-');
        }
        s.push_str(&format!(" {} {}", self.halfmove, self.fullmove));
        s
    }

    #[inline]
    pub fn is_square_attacked(&self, sq: usize, by: Color) -> bool {
        let base = by.idx() * 6;
        if (PAWN_ATT[by.flip().idx()][sq] & self.pieces[base + PieceKind::Pawn.idx()]) != 0 {
            return true;
        }
        if (KNIGHT_ATT[sq] & self.pieces[base + PieceKind::Knight.idx()]) != 0 {
            return true;
        }
        if (KING_ATT[sq] & self.pieces[base + PieceKind::King.idx()]) != 0 {
            return true;
        }
        let diag_attackers = self.pieces[base + PieceKind::Bishop.idx()]
            | self.pieces[base + PieceKind::Queen.idx()];
        if diag_attackers != 0 && (bishop_attacks(sq, self.all_occ) & diag_attackers) != 0 {
            return true;
        }
        let ortho_attackers =
            self.pieces[base + PieceKind::Rook.idx()] | self.pieces[base + PieceKind::Queen.idx()];
        if ortho_attackers != 0 && (rook_attacks(sq, self.all_occ) & ortho_attackers) != 0 {
            return true;
        }
        false
    }

    #[inline]
    pub fn in_check(&self, color: Color) -> bool {
        let Some(ksq) = self.king_sq(color) else {
            return false;
        };
        self.is_square_attacked(usize::from(ksq), color.flip())
    }

    pub fn make_move(&mut self, mv: Move) -> UndoInfo {
        let from = usize::from(mv.src_sq());
        let to = usize::from(mv.to_sq());
        let flag = mv.flag();
        let moved_code = usize::from(self.mailbox[from]);
        let captured = self.mailbox[to];

        let undo = UndoInfo {
            captured,
            castling: self.castling,
            ep_sq: self.ep_sq,
            halfmove: self.halfmove,
            hash: self.hash,
        };

        if self.ep_sq < 64 {
            self.hash ^= ZOBRIST.ep[usize::from(self.ep_sq % 8)];
            self.ep_sq = NO_EP;
        }
        self.hash ^= ZOBRIST.castle[usize::from(self.castling & 0x0F)];

        let is_pawn = (moved_code % 6) == PieceKind::Pawn.idx();
        let is_cap = mv.is_capture();
        if is_pawn || is_cap {
            self.halfmove = 0;
        } else {
            self.halfmove = self.halfmove.saturating_add(1);
        }

        if captured < 12 {
            self.remove_piece_raw(to, usize::from(captured));
        }

        self.remove_piece_raw(from, moved_code);
        let placed_code = if let Some(promo) = mv.promotion() {
            self.side.idx() * 6 + promo.idx()
        } else {
            moved_code
        };
        self.add_piece_raw(to, placed_code);

        if flag == FLAG_EP {
            let cap_sq = if self.side == Color::White {
                to - 8
            } else {
                to + 8
            };
            let opp_pawn = self.side.flip().idx() * 6 + PieceKind::Pawn.idx();
            self.remove_piece_raw(cap_sq, opp_pawn);
        } else if flag == FLAG_DOUBLE_PUSH {
            let ep = if self.side == Color::White {
                from + 8
            } else {
                from - 8
            } as u8;
            self.ep_sq = ep;
            self.hash ^= ZOBRIST.ep[usize::from(ep % 8)];
        } else if flag == FLAG_CASTLE_K {
            let rook = self.side.idx() * 6 + PieceKind::Rook.idx();
            let (r_from, r_to) = if self.side == Color::White {
                (7, 5)
            } else {
                (63, 61)
            };
            self.remove_piece_raw(r_from, rook);
            self.add_piece_raw(r_to, rook);
        } else if flag == FLAG_CASTLE_Q {
            let rook = self.side.idx() * 6 + PieceKind::Rook.idx();
            let (r_from, r_to) = if self.side == Color::White {
                (0, 3)
            } else {
                (56, 59)
            };
            self.remove_piece_raw(r_from, rook);
            self.add_piece_raw(r_to, rook);
        }

        self.castling &= CASTLE_MASK[from] & CASTLE_MASK[to];
        self.hash ^= ZOBRIST.castle[usize::from(self.castling & 0x0F)];

        if self.side == Color::Black {
            self.fullmove = self.fullmove.saturating_add(1);
        }
        self.side = self.side.flip();
        self.hash ^= ZOBRIST.side;
        undo
    }

    pub fn unmake_move(&mut self, mv: Move, undo: UndoInfo) {
        let prev_side = self.side.flip();
        if prev_side == Color::Black {
            self.fullmove = self.fullmove.saturating_sub(1).max(1);
        }
        self.side = prev_side;

        let from = usize::from(mv.src_sq());
        let to = usize::from(mv.to_sq());
        let flag = mv.flag();

        let cur_code = usize::from(self.mailbox[to]);
        self.remove_piece_raw(to, cur_code);
        let orig_code = if mv.promotion().is_some() {
            prev_side.idx() * 6 + PieceKind::Pawn.idx()
        } else {
            cur_code
        };
        self.add_piece_raw(from, orig_code);

        if undo.captured < 12 {
            self.add_piece_raw(to, usize::from(undo.captured));
        }

        if flag == FLAG_EP {
            let cap_sq = if prev_side == Color::White {
                to - 8
            } else {
                to + 8
            };
            let opp_pawn = prev_side.flip().idx() * 6 + PieceKind::Pawn.idx();
            self.add_piece_raw(cap_sq, opp_pawn);
        } else if flag == FLAG_CASTLE_K {
            let rook = prev_side.idx() * 6 + PieceKind::Rook.idx();
            let (r_from, r_to) = if prev_side == Color::White {
                (7, 5)
            } else {
                (63, 61)
            };
            self.remove_piece_raw(r_to, rook);
            self.add_piece_raw(r_from, rook);
        } else if flag == FLAG_CASTLE_Q {
            let rook = prev_side.idx() * 6 + PieceKind::Rook.idx();
            let (r_from, r_to) = if prev_side == Color::White {
                (0, 3)
            } else {
                (56, 59)
            };
            self.remove_piece_raw(r_to, rook);
            self.add_piece_raw(r_from, rook);
        }

        self.castling = undo.castling;
        self.ep_sq = undo.ep_sq;
        self.halfmove = undo.halfmove;
        self.hash = undo.hash;
    }

    pub fn pseudo_legal_moves(&self, captures_only: bool) -> MoveList {
        let mut list = MoveList::new();
        let us = self.side;
        let them = us.flip();
        let base = us.idx() * 6;
        let own_occ = self.occ[us.idx()];
        let opp_occ = self.occ[them.idx()];
        let empty = !self.all_occ;

        // Pawns
        let pawns = self.pieces[base + PieceKind::Pawn.idx()];
        if us == Color::White {
            let promo_rank = 0xFF00_0000_0000_0000u64;
            let push1 = (pawns << 8) & empty;
            let mut promo_p = push1 & promo_rank;
            while promo_p != 0 {
                let to = promo_p.trailing_zeros() as u8;
                promo_p &= promo_p - 1;
                let from = to - 8;
                list.push(Move::new(from, to, FLAG_PROMO_Q));
                list.push(Move::new(from, to, FLAG_PROMO_R));
                list.push(Move::new(from, to, FLAG_PROMO_B));
                list.push(Move::new(from, to, FLAG_PROMO_N));
            }
            if !captures_only {
                let mut quiet_p = push1 & !promo_rank;
                while quiet_p != 0 {
                    let to = quiet_p.trailing_zeros() as u8;
                    quiet_p &= quiet_p - 1;
                    list.push(Move::new(to - 8, to, FLAG_QUIET));
                }
                let mut push2 = ((push1 & 0x0000_0000_00FF_0000) << 8) & empty;
                while push2 != 0 {
                    let to = push2.trailing_zeros() as u8;
                    push2 &= push2 - 1;
                    list.push(Move::new(to - 16, to, FLAG_DOUBLE_PUSH));
                }
            }
            let cap_r = ((pawns & NOT_H_FILE) << 9) & opp_occ;
            let cap_l = ((pawns & NOT_A_FILE) << 7) & opp_occ;
            push_pawn_caps(&mut list, cap_r, -9, promo_rank);
            push_pawn_caps(&mut list, cap_l, -7, promo_rank);
        } else {
            let promo_rank = 0x0000_0000_0000_00FFu64;
            let push1 = (pawns >> 8) & empty;
            let mut promo_p = push1 & promo_rank;
            while promo_p != 0 {
                let to = promo_p.trailing_zeros() as u8;
                promo_p &= promo_p - 1;
                let from = to + 8;
                list.push(Move::new(from, to, FLAG_PROMO_Q));
                list.push(Move::new(from, to, FLAG_PROMO_R));
                list.push(Move::new(from, to, FLAG_PROMO_B));
                list.push(Move::new(from, to, FLAG_PROMO_N));
            }
            if !captures_only {
                let mut quiet_p = push1 & !promo_rank;
                while quiet_p != 0 {
                    let to = quiet_p.trailing_zeros() as u8;
                    quiet_p &= quiet_p - 1;
                    list.push(Move::new(to + 8, to, FLAG_QUIET));
                }
                let mut push2 = ((push1 & 0x0000_FF00_0000_0000) >> 8) & empty;
                while push2 != 0 {
                    let to = push2.trailing_zeros() as u8;
                    push2 &= push2 - 1;
                    list.push(Move::new(to + 16, to, FLAG_DOUBLE_PUSH));
                }
            }
            let cap_r = ((pawns & NOT_H_FILE) >> 7) & opp_occ;
            let cap_l = ((pawns & NOT_A_FILE) >> 9) & opp_occ;
            push_pawn_caps(&mut list, cap_r, 7, promo_rank);
            push_pawn_caps(&mut list, cap_l, 9, promo_rank);
        }

        // En passant
        if self.ep_sq < 64 {
            let ep = usize::from(self.ep_sq);
            let mut attackers = PAWN_ATT[them.idx()][ep] & pawns;
            while attackers != 0 {
                let from = attackers.trailing_zeros() as u8;
                attackers &= attackers - 1;
                list.push(Move::new(from, self.ep_sq, FLAG_EP));
            }
        }

        // Knights
        let mut knights = self.pieces[base + PieceKind::Knight.idx()];
        while knights != 0 {
            let from = knights.trailing_zeros() as usize;
            knights &= knights - 1;
            let att = KNIGHT_ATT[from] & !own_occ;
            push_piece_moves(&mut list, from as u8, att, opp_occ, captures_only);
        }

        // Bishops
        let mut bishops = self.pieces[base + PieceKind::Bishop.idx()];
        while bishops != 0 {
            let from = bishops.trailing_zeros() as usize;
            bishops &= bishops - 1;
            let att = bishop_attacks(from, self.all_occ) & !own_occ;
            push_piece_moves(&mut list, from as u8, att, opp_occ, captures_only);
        }

        // Rooks
        let mut rooks = self.pieces[base + PieceKind::Rook.idx()];
        while rooks != 0 {
            let from = rooks.trailing_zeros() as usize;
            rooks &= rooks - 1;
            let att = rook_attacks(from, self.all_occ) & !own_occ;
            push_piece_moves(&mut list, from as u8, att, opp_occ, captures_only);
        }

        // Queens
        let mut queens = self.pieces[base + PieceKind::Queen.idx()];
        while queens != 0 {
            let from = queens.trailing_zeros() as usize;
            queens &= queens - 1;
            let att =
                (bishop_attacks(from, self.all_occ) | rook_attacks(from, self.all_occ)) & !own_occ;
            push_piece_moves(&mut list, from as u8, att, opp_occ, captures_only);
        }

        // King
        if let Some(ksq) = self.king_sq(us) {
            let att = KING_ATT[usize::from(ksq)] & !own_occ;
            push_piece_moves(&mut list, ksq, att, opp_occ, captures_only);

            if !captures_only {
                if us == Color::White {
                    if self.castling & 1 != 0
                        && (self.all_occ & ((1 << 5) | (1 << 6))) == 0
                        && !self.is_square_attacked(4, Color::Black)
                        && !self.is_square_attacked(5, Color::Black)
                        && !self.is_square_attacked(6, Color::Black)
                    {
                        list.push(Move::new(4, 6, FLAG_CASTLE_K));
                    }
                    if self.castling & 2 != 0
                        && (self.all_occ & ((1 << 1) | (1 << 2) | (1 << 3))) == 0
                        && !self.is_square_attacked(4, Color::Black)
                        && !self.is_square_attacked(3, Color::Black)
                        && !self.is_square_attacked(2, Color::Black)
                    {
                        list.push(Move::new(4, 2, FLAG_CASTLE_Q));
                    }
                } else {
                    if self.castling & 4 != 0
                        && (self.all_occ & ((1 << 61) | (1 << 62))) == 0
                        && !self.is_square_attacked(60, Color::White)
                        && !self.is_square_attacked(61, Color::White)
                        && !self.is_square_attacked(62, Color::White)
                    {
                        list.push(Move::new(60, 62, FLAG_CASTLE_K));
                    }
                    if self.castling & 8 != 0
                        && (self.all_occ & ((1 << 57) | (1 << 58) | (1 << 59))) == 0
                        && !self.is_square_attacked(60, Color::White)
                        && !self.is_square_attacked(59, Color::White)
                        && !self.is_square_attacked(58, Color::White)
                    {
                        list.push(Move::new(60, 58, FLAG_CASTLE_Q));
                    }
                }
            }
        }

        list
    }

    pub fn legal_moves(&mut self) -> MoveList {
        let pseudo = self.pseudo_legal_moves(false);
        let mut legal = MoveList::new();
        let us = self.side;
        for &mv in pseudo.as_slice() {
            let undo = self.make_move(mv);
            if !self.in_check(us) {
                legal.push(mv);
            }
            self.unmake_move(mv, undo);
        }
        legal
    }

    pub fn has_legal_moves(&mut self) -> bool {
        let pseudo = self.pseudo_legal_moves(false);
        let us = self.side;
        for &mv in pseudo.as_slice() {
            let undo = self.make_move(mv);
            let ok = !self.in_check(us);
            self.unmake_move(mv, undo);
            if ok {
                return true;
            }
        }
        false
    }

    pub fn is_checkmate(&mut self) -> bool {
        self.in_check(self.side) && !self.has_legal_moves()
    }

    #[cfg(test)]
    pub fn is_stalemate(&mut self) -> bool {
        !self.in_check(self.side) && !self.has_legal_moves()
    }

    pub fn is_insufficient_material(&self) -> bool {
        let wp = self.pieces[PieceKind::Pawn.idx()];
        let bp = self.pieces[6 + PieceKind::Pawn.idx()];
        let wr = self.pieces[PieceKind::Rook.idx()];
        let br = self.pieces[6 + PieceKind::Rook.idx()];
        let wq = self.pieces[PieceKind::Queen.idx()];
        let bq = self.pieces[6 + PieceKind::Queen.idx()];
        if (wp | bp | wr | br | wq | bq) != 0 {
            return false;
        }
        let wn = self.pieces[PieceKind::Knight.idx()];
        let bn = self.pieces[6 + PieceKind::Knight.idx()];
        let wb = self.pieces[PieceKind::Bishop.idx()];
        let bb = self.pieces[6 + PieceKind::Bishop.idx()];
        let total_minors = (wn | bn | wb | bb).count_ones();
        if total_minors <= 1 {
            return true;
        }
        if total_minors == 2 && (wn | bn) == 0 {
            // Two bishops: insufficient only if one per side on same square color
            if wb.count_ones() == 1 && bb.count_ones() == 1 {
                let dark = 0xAA55_AA55_AA55_AA55u64;
                return (wb & dark != 0) == (bb & dark != 0);
            }
        }
        false
    }

    #[cfg(test)]
    pub fn perft(&mut self, depth: u32) -> u64 {
        if depth == 0 {
            return 1;
        }
        let moves = self.pseudo_legal_moves(false);
        let us = self.side;
        if depth == 1 {
            let mut count = 0u64;
            for &mv in moves.as_slice() {
                let undo = self.make_move(mv);
                if !self.in_check(us) {
                    count += 1;
                }
                self.unmake_move(mv, undo);
            }
            return count;
        }
        let mut nodes = 0u64;
        for &mv in moves.as_slice() {
            let undo = self.make_move(mv);
            if !self.in_check(us) {
                nodes += self.perft(depth - 1);
            }
            self.unmake_move(mv, undo);
        }
        nodes
    }
}

#[inline]
fn push_pawn_caps(list: &mut MoveList, mut caps: u64, from_delta: i32, promo_rank: u64) {
    while caps != 0 {
        let to = caps.trailing_zeros() as i32;
        caps &= caps - 1;
        let from = (to + from_delta) as u8;
        let to_u8 = to as u8;
        if ((1u64 << to_u8) & promo_rank) != 0 {
            list.push(Move::new(from, to_u8, FLAG_PROMO_CAP_Q));
            list.push(Move::new(from, to_u8, FLAG_PROMO_CAP_R));
            list.push(Move::new(from, to_u8, FLAG_PROMO_CAP_B));
            list.push(Move::new(from, to_u8, FLAG_PROMO_CAP_N));
        } else {
            list.push(Move::new(from, to_u8, FLAG_CAPTURE));
        }
    }
}

#[inline]
fn push_piece_moves(list: &mut MoveList, from: u8, att: u64, opp_occ: u64, captures_only: bool) {
    let mut caps = att & opp_occ;
    while caps != 0 {
        let to = caps.trailing_zeros() as u8;
        caps &= caps - 1;
        list.push(Move::new(from, to, FLAG_CAPTURE));
    }
    if !captures_only {
        let mut quiets = att & !opp_occ;
        while quiets != 0 {
            let to = quiets.trailing_zeros() as u8;
            quiets &= quiets - 1;
            list.push(Move::new(from, to, FLAG_QUIET));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perft_startpos() {
        let mut b = Board::startpos();
        assert_eq!(b.perft(1), 20);
        assert_eq!(b.perft(2), 400);
        assert_eq!(b.perft(3), 8_902);
        assert_eq!(b.perft(4), 197_281);
        assert_eq!(b.hash, b.recompute_hash());
    }

    #[test]
    fn perft_kiwipete() {
        let mut b =
            Board::from_fen("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1")
                .unwrap();
        assert_eq!(b.perft(1), 48);
        assert_eq!(b.perft(2), 2_039);
        assert_eq!(b.perft(3), 97_862);
        assert_eq!(b.hash, b.recompute_hash());
    }

    #[test]
    fn perft_ep_horizontal_pin() {
        let mut b = Board::from_fen("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1").unwrap();
        assert_eq!(b.perft(1), 14);
        assert_eq!(b.perft(2), 191);
        assert_eq!(b.perft(3), 2_812);
        assert_eq!(b.perft(4), 43_238);
        assert_eq!(b.hash, b.recompute_hash());
    }

    #[test]
    fn perft_promotions_and_checks() {
        let mut b =
            Board::from_fen("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1")
                .unwrap();
        assert_eq!(b.perft(1), 6);
        assert_eq!(b.perft(2), 264);
        assert_eq!(b.perft(3), 9_467);
        assert_eq!(b.hash, b.recompute_hash());
    }

    #[test]
    fn fen_roundtrip_and_draw_rules() {
        let fens = [
            START_FEN,
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 b - e3 3 17",
        ];
        for fen in fens {
            let b = Board::from_fen(fen).unwrap();
            assert_eq!(b.to_fen(), fen);
            assert_eq!(b.hash, b.recompute_hash());
        }
        assert!(
            Board::from_fen("8/8/8/4k3/8/8/4K3/8 w - - 0 1")
                .unwrap()
                .is_insufficient_material()
        );
        assert!(
            Board::from_fen("8/8/8/4k3/8/2b5/4K3/8 w - - 0 1")
                .unwrap()
                .is_insufficient_material()
        );
        assert!(
            Board::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1")
                .unwrap()
                .is_stalemate()
        );
    }
}
