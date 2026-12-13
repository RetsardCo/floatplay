use std::fs;
use std::path::Path;

use crate::games::chess::board::Board;

pub struct MatePuzzle {
    pub title: &'static str,
    pub fen: &'static str,
    pub mate_in: u8,
}

pub const MAX_CUSTOM_FILE_BYTES: u64 = 256 * 1024;
pub const MAX_CUSTOM_PUZZLES: usize = 500;

#[derive(Debug, Clone)]
pub struct CustomPuzzle {
    pub title: String,
    pub fen: String,
    pub mate_in: u8,
}

#[derive(Debug, Clone, Default)]
pub struct CustomLoadReport {
    pub puzzles: Vec<CustomPuzzle>,
    pub skipped: usize,
    pub error: Option<String>,
}

/// Stable 64-bit FNV-1a key identifying a puzzle across external `puzzles.txt` edits.
pub fn puzzle_key(fen: &str, mate_in: u8) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in fen.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    h ^= u64::from(mate_in);
    h.wrapping_mul(0x0100_0000_01B3)
}

fn sanitize_title(raw: &str) -> String {
    let trimmed = raw.trim();
    let mut out = String::new();
    for ch in trimmed.chars().take(36) {
        out.push(ch);
    }
    out
}

/// Parses `%APPDATA%\FloatPlay\puzzles.txt` lines:
/// - `Title | FEN | mate_in`
/// - `FEN | mate_in` (auto-titled `Custom #N`)
///
/// Ignores blank lines, `#` / `//` comments, and UTF-8 BOM. Validates FEN & `mate_in` (1..=3).
pub fn parse_custom_puzzles(text: &str) -> CustomLoadReport {
    let mut report = CustomLoadReport::default();
    let cleaned = text.strip_prefix('\u{FEFF}').unwrap_or(text);

    for raw_line in cleaned.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        if report.puzzles.len() >= MAX_CUSTOM_PUZZLES {
            report.skipped += 1;
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let (title, fen, mate_str) = match parts.as_slice() {
            [title, fen, mate_str] => (sanitize_title(title), *fen, *mate_str),
            [fen, mate_str] => (String::new(), *fen, *mate_str),
            _ => {
                report.skipped += 1;
                continue;
            }
        };
        let Ok(mate_in) = mate_str.parse::<u8>() else {
            report.skipped += 1;
            continue;
        };
        if !(1..=3).contains(&mate_in) {
            report.skipped += 1;
            continue;
        }
        let Ok(mut b) = Board::from_fen(fen) else {
            report.skipped += 1;
            continue;
        };
        if !b.has_legal_moves() || b.is_checkmate() {
            report.skipped += 1;
            continue;
        }
        let final_title = if title.is_empty() {
            format!("Custom #{}", report.puzzles.len() + 1)
        } else {
            title
        };
        report.puzzles.push(CustomPuzzle {
            title: final_title,
            fen: fen.to_string(),
            mate_in,
        });
    }
    report
}

pub fn load_custom_puzzles_from_path(path: &Path) -> CustomLoadReport {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return CustomLoadReport::default();
        }
        Err(e) => {
            return CustomLoadReport {
                error: Some(format!("puzzles.txt error: {e}")),
                ..Default::default()
            };
        }
    };
    if meta.len() > MAX_CUSTOM_FILE_BYTES {
        return CustomLoadReport {
            error: Some("puzzles.txt > 256 KB".to_string()),
            ..Default::default()
        };
    }
    match fs::read_to_string(path) {
        Ok(txt) => parse_custom_puzzles(&txt),
        Err(e) => CustomLoadReport {
            error: Some(format!("puzzles.txt error: {e}")),
            ..Default::default()
        },
    }
}

// 100 curated tactical puzzles: 40 Mate-in-1 (0..40) + 35 Mate-in-2 (40..75) + 25 Mate-in-3 (75..100).
// Every puzzle is verified by unit tests against the move generator & solver.
// Note: v3 puzzles 0..18 stay at 0..18 and v3 puzzles 18..30 sit at 40..52 for clean save migration.
pub static MATE_PUZZLES: [MatePuzzle; 100] = [
    // --- 40 Mate-in-1 (0..40) ---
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
    MatePuzzle {
        title: "Epaulette Mate",
        fen: "3rkr2/8/4Q3/8/8/8/8/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Dovetail Mate",
        fen: "8/4p1p1/5k2/8/2B3P1/8/5Q2/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Swallowtail Mate",
        fen: "3r1r2/4k3/8/8/4Q3/8/4R3/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Hook Mate",
        fen: "4k3/3ppp2/4N3/8/8/8/R7/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Underpromo Knight",
        fen: "6br/5Ppk/8/7K/8/8/8/8 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Corner Queen Lift",
        fen: "4r1k1/5ppp/8/8/8/2Q5/5PPP/4R1K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Black Rook & Bishop",
        fen: "6k1/8/8/4b3/8/8/5PPP/2r3K1 b - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Anastasia Finish",
        fen: "6rk/4N1pp/8/8/8/8/7R/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Bishop Lift",
        fen: "r5k1/5ppp/8/8/2B5/5Q2/8/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Knight Shield",
        fen: "3r2k1/5ppp/8/4N3/8/8/3R1PPP/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Black Arabian",
        fen: "8/6r1/8/8/8/5n1k/8/7K b - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Corridor Rook",
        fen: "6k1/4Rppp/8/8/8/8/8/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Black Queen Fork",
        fen: "6k1/8/8/8/4q3/6P1/5P1P/3r2K1 b - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Black Smother Trap",
        fen: "6k1/8/8/8/8/5qn1/6PP/5R1K b - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "King & Knight Box",
        fen: "7k/8/6K1/5N2/8/8/8/7R w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Knight & Bishop Web",
        fen: "6rk/6p1/5N2/8/8/2B5/7R/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Black Battery",
        fen: "6k1/5q2/8/8/8/8/5PPP/3r2K1 b - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Pawn Shield Break",
        fen: "r5k1/5ppp/8/4Q3/8/2B5/8/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Queen & Pawn Mate",
        fen: "6k1/5pp1/6P1/8/8/8/7Q/6K1 w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Side-File Rook",
        fen: "5k2/5P2/5K2/8/8/8/8/7R w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Queen Edge Kiss",
        fen: "8/8/8/8/8/5K2/6Q1/7k w - - 0 1",
        mate_in: 1,
    },
    MatePuzzle {
        title: "Black Epaulette",
        fen: "6k1/8/8/8/8/4q3/8/3RKR2 b - - 0 1",
        mate_in: 1,
    },
    // --- 35 Mate-in-2 (40..75) ---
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
    MatePuzzle {
        title: "Greek Gift Hook",
        fen: "4r1k1/5ppp/8/6N1/8/3B4/5QPP/6K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Silent Queen Approach",
        fen: "7k/8/4K3/8/8/8/3Q4/8 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Black Rook Roller",
        fen: "8/r7/1r6/8/8/5k2/8/7K b - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Royal Alignment",
        fen: "4k3/8/4K3/8/8/3Q4/8/8 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Black Back-Rank Decoy",
        fen: "4r1k1/8/8/8/4q3/8/5PPP/3R2K1 b - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Black Promo Decoy",
        fen: "6k1/8/8/8/8/8/3p1PPP/r4RK1 b - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Rook Battery M2",
        fen: "2r3k1/5ppp/8/8/8/2B5/3R1PPP/3R2K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Queen Corner Approach",
        fen: "7k/8/8/5K2/8/8/8/1Q6 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Two-Rook Box",
        fen: "7k/8/4K3/8/8/8/R7/1R6 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Two-Rook Edge",
        fen: "8/7k/5K2/8/8/8/R7/1R6 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Two-Rook Lift",
        fen: "6k1/8/4K3/8/8/8/1R6/2R5 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Rook & King Lock",
        fen: "7k/8/5K2/8/8/8/2R5/8 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Rook & King Swing",
        fen: "6k1/8/5K2/8/8/8/R7/8 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Black Queen Chase",
        fen: "1q6/8/8/8/5k2/8/8/7K b - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Black Rook Chase",
        fen: "8/2r5/8/8/8/5k2/8/7K b - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Anastasia Lift",
        fen: "4r2k/4N1pp/8/8/8/7Q/6R1/6K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Damiano Clearance",
        fen: "6rk/5p1p/6pQ/8/8/6P1/5R2/6K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Back-Rank Clearance",
        fen: "r2r2k1/5ppp/8/8/4Q3/8/3R1PPP/3R2K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Lolli Battery",
        fen: "4rrk1/5ppp/5P2/8/8/7Q/6R1/6K1 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Black Queen Deflect",
        fen: "2r2rk1/5ppp/8/8/3q4/8/4RPPP/3R2K1 b - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Bishop & Rook Swing",
        fen: "6k1/8/5K2/8/8/4B3/R7/8 w - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Black Two-Rook Ladder",
        fen: "8/1r6/r7/8/8/5k2/8/7K b - - 0 1",
        mate_in: 2,
    },
    MatePuzzle {
        title: "Queen & Bishop Snare",
        fen: "6k1/5p2/6p1/8/2B5/5Q2/8/6K1 w - - 0 1",
        mate_in: 2,
    },
    // --- 25 Mate-in-3 (75..100) ---
    MatePuzzle {
        title: "Philidor Smother",
        fen: "5rk1/6pp/8/5N2/8/1Q6/8/6K1 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Silent File Squeeze",
        fen: "6k1/5pp1/6p1/8/8/8/3Q1PPP/4R1K1 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Queen & Rook Net",
        fen: "5rk1/5pp1/8/7Q/8/8/6R1/5RK1 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Queen Corner Box",
        fen: "7k/8/4K3/8/8/8/8/1Q6 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Queen Edge Squeeze",
        fen: "6k1/8/8/4K3/8/8/8/Q7 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Queen Approach",
        fen: "7k/8/8/4K3/8/8/8/2Q5 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Queen Distant Box",
        fen: "8/7k/8/5K2/8/8/8/Q7 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Back-Rank Overload",
        fen: "1r1r2k1/5ppp/8/8/4Q3/8/4RPPP/4R1K1 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Double-Rook Philidor",
        fen: "4rrk1/6pp/8/5N2/8/1Q6/8/6K1 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Black Queen Corner",
        fen: "1q6/8/8/8/8/4k3/8/7K b - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Black Queen Edge",
        fen: "q7/8/8/8/4k3/8/8/6K1 b - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Black Queen & Rook Net",
        fen: "5rk1/6r1/8/8/7q/8/5PP1/5RK1 b - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Black Back-Rank Overload",
        fen: "4r1k1/4rppp/8/4q3/8/8/5PPP/1R1R2K1 b - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Black Philidor Smother",
        fen: "6k1/8/1q6/8/5n2/8/6PP/5RK1 b - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Black File Squeeze",
        fen: "4r1k1/3q1ppp/8/8/8/6P1/5PP1/6K1 b - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Anastasia Entry",
        fen: "4r2k/6pp/7N/8/7Q/8/6R1/6K1 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Back-Rank Double Decoy",
        fen: "r2r2k1/5ppp/8/4Q3/8/8/4RPPP/4R1K1 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Rook & King Corner",
        fen: "6k1/8/4K3/8/8/2R5/8/8 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Black Rook & King",
        fen: "8/8/8/8/2r5/4k3/8/6K1 b - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Black Anastasia",
        fen: "6k1/6r1/8/7q/8/7n/6PP/4R2K b - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Two-Rook Pursuit",
        fen: "8/5k2/8/8/8/4K3/R7/1R6 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Greek Gift Battery",
        fen: "5rk1/5ppp/8/6N1/8/2B5/5QPP/6K1 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Boden Setup",
        fen: "1bkr4/p1p5/8/8/4Q3/5B2/3B4/6K1 w - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Black Two-Rook Pursuit",
        fen: "1r6/r7/4k3/8/8/8/5K2/8 b - - 0 1",
        mate_in: 3,
    },
    MatePuzzle {
        title: "Black Greek Gift",
        fen: "6k1/5qpp/2b5/8/6n1/8/5PPP/5RK1 b - - 0 1",
        mate_in: 3,
    },
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::atomic::AtomicBool;
    use std::time::Instant;

    use super::*;
    use crate::games::chess::ai::{
        MateBudget, TranspositionTable, find_forced_mate, find_mate_in_1,
    };
    use crate::games::chess::board::Board;

    #[test]
    fn all_100_mate_puzzles_are_valid_and_forced() {
        assert_eq!(MATE_PUZZLES.len(), 100);
        let m1_count = MATE_PUZZLES.iter().filter(|p| p.mate_in == 1).count();
        let m2_count = MATE_PUZZLES.iter().filter(|p| p.mate_in == 2).count();
        let m3_count = MATE_PUZZLES.iter().filter(|p| p.mate_in == 3).count();
        assert_eq!(m1_count, 40);
        assert_eq!(m2_count, 35);
        assert_eq!(m3_count, 25);

        let started = Instant::now();
        let cancel = AtomicBool::new(false);
        let mut tt = TranspositionTable::new();
        let mut seen_fens = HashSet::new();
        let mut errs = Vec::new();

        for (i, p) in MATE_PUZZLES.iter().enumerate() {
            if !seen_fens.insert(p.fen) {
                errs.push(format!("#{i} ({}) duplicate FEN", p.title));
                continue;
            }
            let Ok(mut b) = Board::from_fen(p.fen) else {
                errs.push(format!("#{i} ({}) bad FEN", p.title));
                continue;
            };
            let legal = b.legal_moves();
            if legal.len < 2 {
                errs.push(format!("#{i} ({}) <2 legal moves", p.title));
                continue;
            }
            match p.mate_in {
                1 => {
                    if find_mate_in_1(&mut b).is_none() {
                        errs.push(format!("#{i} ({}) M1 missing mate", p.title));
                    }
                }
                2 => {
                    if find_mate_in_1(&mut b).is_some() {
                        errs.push(format!("#{i} ({}) M2 already M1", p.title));
                    } else {
                        let mut budget = MateBudget::test_budget(&cancel);
                        if find_forced_mate(&mut b, 2, &mut budget, &mut tt).is_none() {
                            errs.push(format!("#{i} ({}) M2 not forced", p.title));
                        }
                    }
                }
                3 => {
                    if find_mate_in_1(&mut b).is_some() {
                        errs.push(format!("#{i} ({}) M3 already M1", p.title));
                    } else {
                        let mut b2 = MateBudget::test_budget(&cancel);
                        if find_forced_mate(&mut b, 2, &mut b2, &mut tt).is_some() {
                            errs.push(format!("#{i} ({}) M3 already M2", p.title));
                        } else {
                            let mut b3 = MateBudget::test_budget(&cancel);
                            if find_forced_mate(&mut b, 3, &mut b3, &mut tt).is_none() {
                                errs.push(format!(
                                    "#{} ({}) M3 not forced (aborted={})",
                                    i, p.title, b3.aborted
                                ));
                            }
                        }
                    }
                }
                other => errs.push(format!("#{i} ({}) invalid mate_in={other}", p.title)),
            }
        }
        let elapsed_ms = started.elapsed().as_millis();
        println!("Verified 100 puzzles in {elapsed_ms} ms");
        assert!(errs.is_empty(), "Puzzle failures:\n{}", errs.join("\n"));
    }

    #[test]
    fn custom_puzzle_parser_handles_valid_shorthand_comments_and_invalid_lines() {
        let sample = "\u{FEFF}# Header comment\n\n// Another comment\nMy M1 | 6k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1 | 1\n6k1/8/4K3/8/8/8/8/4Q3 w - - 0 1 | 3\nBad Fen | invalid | 1\nBad Mate | 6k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1 | 4\nAlready Mated | 4R1k1/5ppp/8/8/8/8/5PPP/6K1 b - - 0 1 | 1\nWrong Parts\n";
        let rep = parse_custom_puzzles(sample);
        assert!(rep.error.is_none());
        assert_eq!(rep.puzzles.len(), 2);
        assert_eq!(rep.puzzles[0].title, "My M1");
        assert_eq!(rep.puzzles[0].mate_in, 1);
        assert_eq!(rep.puzzles[1].title, "Custom #2");
        assert_eq!(rep.puzzles[1].mate_in, 3);
        assert_eq!(rep.skipped, 4);

        // Missing file returns empty with no error
        let missing = std::env::temp_dir().join("floatplay_nonexistent_puzzles_12345.txt");
        let _ = fs::remove_file(&missing);
        let r_missing = load_custom_puzzles_from_path(&missing);
        assert!(r_missing.puzzles.is_empty());
        assert!(r_missing.error.is_none());

        // Oversized > 256 KB file rejected cleanly
        let big = std::env::temp_dir().join("floatplay_oversized_puzzles_test.txt");
        let payload = vec![b'#'; (MAX_CUSTOM_FILE_BYTES as usize) + 64];
        fs::write(&big, payload).unwrap();
        let r_big = load_custom_puzzles_from_path(&big);
        let _ = fs::remove_file(&big);
        assert!(r_big.puzzles.is_empty());
        assert!(r_big.error.is_some());
    }
}
