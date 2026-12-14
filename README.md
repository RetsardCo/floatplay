# FloatPlay

Ultra-lightweight, offline, borderless floating desktop mini-game bar for Windows built in pure Rust.

## Features (v0.2.2)

- **Single portable `.exe` (~1.25–1.28 MiB):** Zero runtime dependencies, no Electron, no WebView2.
- **Borderless, draggable, always-on-top window:** Move anywhere on screen; snap smoothly or pin/unpin.
- **Four built-in offline mini-games:**
  - **Cat Runner:** Endless pixel-cat obstacle runner with day/night progression.
  - **Sliding Puzzle:** 3×3 and 4×4 tile puzzles featuring 4 bundled nature scenes (Coast, Forest, Lake, Waterfall) plus custom image import (`+Img`, drag-and-drop, or tray menu, processed out-of-process with zero main-process DLL bloat).
  - **2048 Merge:** Smooth sliding tile puzzle with undo and best-score tracking.
  - **Chess:** Pure-Rust engine with `vs AI` (`Easy`, `Med`, `Hard` + 39-line classical opening book for varied openings) and **100 forced Mate puzzles** (`40` Mate-in-1, `35` Mate-in-2, `25` Mate-in-3; click `[M1]`/`[M2]`/`[M3]` or press `M` to jump tiers) with full move play-out, smart defender replies, Undo (`Z`), Retry (`R`), and Hint (`?` / `H`).
- **Custom Chess Mate Puzzles (`%APPDATA%\FloatPlay\puzzles.txt`):** Optional plain-text file loaded automatically (up to 500 puzzles, `256 KB` cap), one puzzle per line:
  ```text
  # Title | FEN | mate_in (1..=3)  OR  FEN | mate_in
  Back-Rank Strike | 6k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1 | 1
  ```
- **Ultra-low background footprint & Start with Windows:** Enabled on Windows startup by default (launches hidden in the system tray at `0%` idle CPU and `~3 MB` RAM, and can be toggled anytime from the tray menu).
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
