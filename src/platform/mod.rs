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
    SaveAndQuit,
}
