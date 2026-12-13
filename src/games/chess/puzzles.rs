pub struct MatePuzzle {
    pub title: &'static str,
    pub fen: &'static str,
    pub mate_in: u8,
}

// 30 curated tactical puzzles: 18 Mate-in-1 + 12 Mate-in-2.
// Every puzzle is verified by unit tests against the move generator & solver.
pub static MATE_PUZZLES: [MatePuzzle; 30] = [
    // --- 18 Mate-in-1 ---
    MatePuzzle {
        title: "Back-Rank Strike",
        fen: "6k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Queen Kiss",
        fen: "7k/6p1/6K1/8/8/5Q2/8/8 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Arabian Mate",
        fen: "7k/8/5N1K/8/8/8/6R1/8 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Smothered Knight",
        fen: "6rk/6pp/8/4N3/8/8/8/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Black Smothered",
        fen: "6K1/8/8/8/4n3/8/6PP/6RK b - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Rook & Bishop Box",
        fen: "7k/8/6K1/8/8/1B6/6R1/8 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Scholars Finale",
        fen: "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Fools Mate",
        fen: "rnbqkbnr/pppp1ppp/8/4p3/6P1/5P2/PPPPP2P/RNBQKBNR b KQkq - 0 2",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Lolli Spear",
        fen: "5rk1/5p1p/5PpQ/8/8/8/6PP/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Damiano Hook",
        fen: "6rk/6pp/6P1/8/8/8/7Q/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Queen & Knight Bite",
        fen: "5rk1/5ppp/8/6N1/8/8/7Q/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Boden Diagonal",
        fen: "1bkr4/p1pp4/8/8/8/5B2/4B3/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Pawn Crown Mate",
        fen: "5r1k/6Pp/5K2/8/8/8/8/8 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Edge Rook Seal",
        fen: "4k3/4p3/4K3/8/8/8/8/R7 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Twin Rook Ladder",
        fen: "6k1/3R4/8/8/8/8/1R6/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Diagonal Sniper",
        fen: "5rk1/5ppp/8/8/8/2B3Q1/8/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Black Back-Rank",
        fen: "6k1/5ppp/8/8/8/8/3r1PPP/6K1 b - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Wing Queen Assist",
        fen: "5rk1/8/6K1/8/8/8/7Q/8 w - - 0 1",
        mate_in: 1,
    },
    // --- 12 Mate-in-2 ---
    MatePuzzle {
        title: "Forced Exchange",
        fen: "2r3k1/5ppp/8/8/8/8/3R1PPP/3R2K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Philidor Legacy",
        fen: "5r1k/6pp/7N/8/8/1Q6/8/6K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Rook Roller",
        fen: "7k/8/5K2/8/8/8/R7/1R6 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Anastasia Sac",
        fen: "4r2k/4N1pp/8/8/7Q/6R1/8/6K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Queen Decoy Corner",
        fen: "5rk1/4Qppp/8/1B6/8/8/4RPPP/6K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Back-Rank Decoy",
        fen: "3r2k1/5ppp/8/8/4Q3/8/5PPP/4R1K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Arabian Net",
        fen: "2r4k/6p1/5N1B/8/8/8/4R3/4R1K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Promo Deflect",
        fen: "r5k1/4Pppp/8/8/8/8/4RPPP/6K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Quiet King Box",
        fen: "7k/8/5K2/8/8/2Q5/8/8 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Black Rook Deflect",
        fen: "3r2k1/3r1ppp/8/8/8/8/5PPP/2R3K1 b - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Double Rook Battery",
        fen: "1r2r1k1/5ppp/8/8/8/4Q3/4R1PP/6K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Morphy Opera",
        fen: "4kb1r/p2n1ppp/4q3/4p1B1/4P3/1Q6/PPP2PPP/2KR4 w - - 0 1",
        mate_in: 2,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::chess::ai::{find_mate_in_1, find_mate_in_2};
    use crate::games::chess::board::Board;

    #[test]
    fn all_30_mate_puzzles_are_valid_and_forced() {
        assert_eq!(MATE_PUZZLES.len(), 30);
        let m1_count = MATE_PUZZLES.iter().filter(|p| p.mate_in == 1).count();
        let m2_count = MATE_PUZZLES.iter().filter(|p| p.mate_in == 2).count();
        assert_eq!(m1_count, 18);
        assert_eq!(m2_count, 12);

        let mut errs = Vec::new();
        for (i, p) in MATE_PUZZLES.iter().enumerate() {
            let Ok(mut b) = Board::from_fen(p.fen) else {
                errs.push(format!("#{i} ({}) bad FEN", p.title));
                continue;
            };
            let legal = b.legal_moves();
            if legal.len < 2 {
                errs.push(format!("#{i} ({}) <2 legal moves", p.title));
                continue;
            }
            if p.mate_in == 1 {
                if find_mate_in_1(&mut b).is_none() {
                    errs.push(format!("#{i} ({}) M1 missing mate", p.title));
                }
            } else {
                if find_mate_in_1(&mut b).is_some() {
                    errs.push(format!("#{i} ({}) M2 already M1", p.title));
                } else if find_mate_in_2(&mut b).is_none() {
                    errs.push(format!("#{i} ({}) M2 not forced", p.title));
                }
            }
        }
        assert!(errs.is_empty(), "Puzzle failures:\n{}", errs.join("\n"));
    }
}
