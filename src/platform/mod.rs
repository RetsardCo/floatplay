pub mod win;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent {
    ToggleVisible,
    ShowWindow,
    SelectGame(u8),
    TogglePin,
    ToggleGhostMode,
    SetOpacity(u8),
    ToggleAutostart,
    SaveAndQuit,
}
