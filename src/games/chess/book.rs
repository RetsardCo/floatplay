use crate::rng::Rng;

use super::board::{Board, Move, PieceKind};

/// Curated classical opening lines (6-8 plies) in UCI coordinate notation.
/// Stored as static slices in `.rodata` (zero persistent heap allocation).
#[rustfmt::skip]
const OPENING_LINES: &[&[&str]] = &[
    // 1. e4 e5
    &["e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "f8c5", "c2c3", "g8f6"], // Giuoco Piano
    &["e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "g8f6", "d2d3", "f8c5"], // Two Knights
    &["e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "a7a6", "b5a4", "g8f6"], // Ruy Lopez Morphy
    &["e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "g8f6", "e1g1", "f8e7"], // Ruy Lopez Berlin
    &["e2e4", "e7e5", "g1f3", "b8c6", "d2d4", "e5d4", "f3d4", "g8f6"], // Scotch Game
    &["e2e4", "e7e5", "g1f3", "b8c6", "b1c3", "g8f6", "f1b5", "f8b4"], // Four Knights
    &["e2e4", "e7e5", "g1f3", "g8f6", "f3e5", "d7d6", "e5f3", "f6e4"], // Petroff
    &["e2e4", "e7e5", "b1c3", "g8f6", "f1c4", "f8c5", "d2d3", "d7d6"], // Vienna Game
    &["e2e4", "e7e5", "f1c4", "g8f6", "d2d3", "b8c6", "g1f3", "f8c5"], // Bishop's Opening
    // 1. e4 c5 (Sicilian)
    &["e2e4", "c7c5", "g1f3", "d7d6", "d2d4", "c5d4", "f3d4", "g8f6"], // Sicilian Open
    &["e2e4", "c7c5", "g1f3", "b8c6", "d2d4", "c5d4", "f3d4", "g8f6"], // Sicilian Classical
    &["e2e4", "c7c5", "c2c3", "g8f6", "e4e5", "f6d5", "d2d4", "c5d4"], // Sicilian Alapin
    &["e2e4", "c7c5", "b1c3", "b8c6", "g2g3", "g7g6", "f1g2", "f8g7"], // Closed Sicilian
    &["e2e4", "c7c5", "g1f3", "e7e6", "d2d4", "c5d4", "f3d4", "a7a6"], // Sicilian Paulsen
    // 1. e4 e6 / c6 / d5 / d6
    &["e2e4", "e7e6", "d2d4", "d7d5", "b1c3", "g8f6", "e4e5", "f6d7"], // French Classical
    &["e2e4", "e7e6", "d2d4", "d7d5", "e4e5", "c7c5", "c2c3", "b8c6"], // French Advance
    &["e2e4", "e7e6", "d2d4", "d7d5", "e4d5", "e6d5", "g1f3", "g8f6"], // French Exchange
    &["e2e4", "c7c6", "d2d4", "d7d5", "b1c3", "d5e4", "c3e4", "c8f5"], // Caro-Kann Classical
    &["e2e4", "c7c6", "d2d4", "d7d5", "e4e5", "c8f5", "g1f3", "e7e6"], // Caro-Kann Advance
    &["e2e4", "d7d5", "e4d5", "d8d5", "b1c3", "d5a5", "d2d4", "g8f6"], // Scandinavian
    &["e2e4", "d7d6", "d2d4", "g8f6", "b1c3", "g7g6", "g1f3", "f8g7"], // Pirc Defense
    // 1. d4
    &["d2d4", "d7d5", "c2c4", "e7e6", "b1c3", "g8f6", "c1g5", "f8e7"], // Queen's Gambit Declined
    &["d2d4", "d7d5", "c2c4", "c7c6", "g1f3", "g8f6", "b1c3", "d5c4"], // Slav Defense
    &["d2d4", "d7d5", "c2c4", "d5c4", "g1f3", "g8f6", "e2e3", "e7e6"], // Queen's Gambit Accepted
    &["d2d4", "d7d5", "c1f4", "g8f6", "e2e3", "e7e6", "g1f3", "c7c5"], // London System
    &["d2d4", "g8f6", "c2c4", "g7g6", "b1c3", "f8g7", "e2e4", "d7d6"], // King's Indian
    &["d2d4", "g8f6", "c2c4", "e7e6", "b1c3", "f8b4", "e2e3", "e8g8"], // Nimzo-Indian
    &["d2d4", "g8f6", "c2c4", "e7e6", "g1f3", "b7b6", "g2g3", "c8b7"], // Queen's Indian
    &["d2d4", "g8f6", "c2c4", "g7g6", "b1c3", "d7d5", "c4d5", "f6d5"], // Grunfeld
    &["d2d4", "f7f5", "g2g3", "g8f6", "f1g2", "e7e6", "g1f3", "f8e7"], // Classical Dutch
    &["d2d4", "f7f5", "g2g3", "g8f6", "f1g2", "g7g6", "g1f3", "f8g7"], // Leningrad Dutch
    &["d2d4", "c7c5", "d4d5", "e7e6", "c2c4", "e6d5", "c4d5", "d7d6"], // Modern Benoni
    &["d2d4", "e7e6", "c2c4", "d7d5", "b1c3", "g8f6", "g1f3", "f8e7"], // Horwitz -> QGD
    // 1. c4 (English)
    &["c2c4", "e7e5", "b1c3", "g8f6", "g1f3", "b8c6", "g2g3", "f8b4"], // Reversed Sicilian
    &["c2c4", "c7c5", "b1c3", "b8c6", "g2g3", "g7g6", "f1g2", "f8g7"], // Symmetrical English
    &["c2c4", "g8f6", "b1c3", "e7e6", "e2e4", "d7d5", "e4e5", "d5d4"], // Anglo-Indian
    // 1. Nf3 (Reti)
    &["g1f3", "d7d5", "g2g3", "g8f6", "f1g2", "e7e6", "e1g1", "f8e7"], // Reti King's Indian Attack
    &["g1f3", "g8f6", "c2c4", "g7g6", "b1c3", "f8g7", "e2e4", "d7d6"], // Reti -> KID setup
    &["g1f3", "c7c5", "c2c4", "b8c6", "b1c3", "g8f6", "g2g3", "d7d5"], // Reti Symmetrical
];

fn parse_uci_coords(uci: &str) -> Option<(u8, u8, Option<PieceKind>)> {
    let b = uci.as_bytes();
    if b.len() != 4 && b.len() != 5 {
        return None;
    }
    if !(b'a'..=b'h').contains(&b[0])
        || !(b'1'..=b'8').contains(&b[1])
        || !(b'a'..=b'h').contains(&b[2])
        || !(b'1'..=b'8').contains(&b[3])
    {
        return None;
    }
    let src = (b[1] - b'1') * 8 + (b[0] - b'a');
    let dst = (b[3] - b'1') * 8 + (b[2] - b'a');
    let promo = if b.len() == 5 {
        Some(match b[4] {
            b'q' => PieceKind::Queen,
            b'r' => PieceKind::Rook,
            b'b' => PieceKind::Bishop,
            b'n' => PieceKind::Knight,
            _ => return None,
        })
    } else {
        None
    };
    Some((src, dst, promo))
}

fn find_legal_uci(board: &mut Board, uci: &str) -> Option<Move> {
    let (src, dst, promo) = parse_uci_coords(uci)?;
    let legal = board.legal_moves();
    legal
        .as_slice()
        .iter()
        .find(|&&m| m.src_sq() == src && m.to_sq() == dst && m.promotion() == promo)
        .copied()
}

/// Probes the static opening book by matching `board.hash` against replayed classical lines.
/// Naturally supports transpositions and assigns bounded weights so side lines remain playable.
pub fn probe_book(board: &Board, rng: &mut Rng) -> Option<Move> {
    if board.fullmove > 6 {
        return None;
    }

    let mut cands: [(Move, u32); 32] = [(Move(0), 0); 32];
    let mut cand_len = 0usize;

    for &line in OPENING_LINES {
        let mut b = Board::startpos();
        for &uci in line {
            if b.fullmove > 6 {
                break;
            }
            let Some(mv) = find_legal_uci(&mut b, uci) else {
                break;
            };
            if b.hash == board.hash {
                if let Some(existing) = cands[..cand_len].iter_mut().find(|(m, _)| *m == mv) {
                    existing.1 += 1;
                } else if cand_len < cands.len() {
                    cands[cand_len] = (mv, 1);
                    cand_len += 1;
                }
                break;
            }
            let _ = b.make_move(mv);
        }
    }

    if cand_len == 0 {
        return None;
    }

    let total_weight: u32 = cands[..cand_len].iter().map(|&(_, w)| w.min(3)).sum();
    if total_weight == 0 {
        return None;
    }

    let mut pick = rng.range_u32(0, total_weight);
    for &(mv, raw_w) in &cands[..cand_len] {
        let w = raw_w.min(3);
        if pick < w {
            return Some(mv);
        }
        pick -= w;
    }
    Some(cands[0].0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_book_lines_are_legal() {
        assert!(OPENING_LINES.len() >= 36);
        for (idx, &line) in OPENING_LINES.iter().enumerate() {
            let mut b = Board::startpos();
            for (ply, &uci) in line.iter().enumerate() {
                let mv = find_legal_uci(&mut b, uci).unwrap_or_else(|| {
                    panic!("illegal book move at line {idx} ply {ply}: {uci}");
                });
                let _ = b.make_move(mv);
            }
        }
    }
}
