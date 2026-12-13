# FloatPlay

Ultra-lightweight, offline, borderless floating desktop mini-game bar for Windows built in pure Rust.

## Features (v0.2.0)

- **Single portable `.exe` (~1.25 MB):** Zero runtime dependencies, no Electron, no WebView2.
- **Borderless, draggable, always-on-top window:** Move anywhere on screen; snap smoothly or pin/unpin.
- **Four built-in offline mini-games:**
  - **Cat Runner:** Endless pixel-cat obstacle runner with day/night progression.
  - **Sliding Puzzle:** 3×3 and 4×4 tile puzzles featuring 4 bundled nature scenes (Coast, Forest, Lake, Waterfall) plus custom image import (`+Img`, drag-and-drop, or tray menu, processed out-of-process with zero main-process DLL bloat).
  - **2048 Merge:** Smooth sliding tile puzzle with undo and best-score tracking.
  - **Chess:** Pure-Rust engine with `vs AI` (`Easy`, `Med`, `Hard` + 39-line classical opening book for varied openings) and 30 forced Mate-in-1 / Mate-in-2 puzzles.
- **Ultra-low background footprint:** Closing or hiding moves FloatPlay to the system tray with `0%` idle CPU and `~3 MB` hidden RAM, resuming right where you left off.
- **Ghost Mode & Global Hotkeys:**
  - `Ctrl+Alt+G`: Show / hide FloatPlay.
  - `Ctrl+Alt+T`: Toggle click-through Ghost Mode with adjustable transparency.
- **Auto-save & single-instance lock:** Progress and window state persist automatically to `%APPDATA%\FloatPlay\state.bin`.

## Requirements

- Windows 10 / Windows 11 (x64)

## Build from Source

```powershell
cargo build --release
```

The standalone binary is produced at `target\release\floatplay.exe`.

## License

FloatPlay source code is licensed under the [Apache License, Version 2.0](LICENSE).  
Bundled Inter font subsets are licensed under the SIL Open Font License 1.1; see [NOTICE](NOTICE) for details.
