<p align="center">
  <img src="https://raw.githubusercontent.com/bubu07codes/typofixer/refs/heads/master/assets/typofixer.svg" width="330" alt="omus logo" />
</p>

A lightweight, standalone desktop app that fixes typos instantly as you type without it ever interrupting you.

## Features

- **Single standalone `.exe`** (~2.7 MB, built with Rust). No installer or external dependencies required.
- **Seamless minimal-diff replacement**: Uses Windows `WH_KEYBOARD_LL` + `SendInput` and only backspaces/retypes the changed suffix after the common prefix.
- **Smart accuracy filter**:
  - Embedded 82k-word English frequency dictionary with QWERTY-adjacency & transposition scoring.
  - Skips short words (`< 3` chars), numbers, symbols, `ALL CAPS`, `camelCase`, and valid words.
  - Preserves original capitalization (`Liek` → `Like`).
- **Native Windows UI + System Tray**:
  - Opens with **Settings** and a **Live Preview** box to test fixes immediately.
  - Minimizes to the system tray (`Enabled` toggle, intensity presets, **Start with Windows**, and quick file shortcuts).
- **Simple configuration** (`%APPDATA%\typofixer\`):
  - `config.txt` — Intensity (`gentle`, `balanced`, `strong`, `max`) and options.
  - `fixes.txt` — Custom `typo=replacement` rules (e.g. `ok=okay`, `user=myniceusername`).
  - `ignore.txt` — Words to never auto-correct.

## Quick Start

1. Download or build `typofixer.exe` and run it.
2. Test typos directly in the **Live Preview** box (`teh`, `imdietly`).
3. Click **Minimize to Tray** (or close the window) to keep it running silently in the background.

## Build from Source

```powershell
cargo test
cargo build --release
```

Or run the all-in-one release script (tests, builds with `assets\icon.ico`, signs, and exports to `dist\typofixer.exe`):

```powershell
.\build_release.ps1
```
