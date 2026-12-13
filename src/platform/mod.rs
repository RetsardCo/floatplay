pub mod image_import;
pub mod win;

use crate::games::chess::ai::TranspositionTable;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomImageOutcome {
    Loaded,
    Cancelled,
    Failed,
}

#[derive(Debug)]
pub enum ChessMateResult {
    Reply { reply: Option<u16> },
    Hint { mv: Option<u16>, timed_out: bool },
}

#[derive(Debug)]
pub enum AppEvent {
    ToggleVisible,
    ShowWindow,
    SelectGame(u8),
    TogglePin,
    ToggleGhostMode,
    SetOpacity(u8),
    ToggleAutostart,
    ChoosePuzzleImage,
    CustomImageResult(CustomImageOutcome),
    ChessAiResult {
        generation: u64,
        best_move: Option<u16>,
        tt: Option<Box<TranspositionTable>>,
    },
    ChessMateResult {
        generation: u64,
        result: ChessMateResult,
        tt: Option<Box<TranspositionTable>>,
    },
    SaveAndQuit,
}
