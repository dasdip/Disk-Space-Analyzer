
# Disk Space Analyzer

An ultra-lightweight, native Windows Disk Space Analyzer written in Rust + Win32 (`~635 KB` executable, `<10 MB` RAM).

Developed by **Mr. Dipendu Das**.



<img width="1082" height="667" alt="pic 1" src="https://github.com/user-attachments/assets/cb6a0439-d18f-4076-99d8-fea232fd814a" />



## Features

- **Modern Drive Cards**: Visual drive overview with native Windows drive icons, capacity bars, status pills, and quick Open / Analyze actions.
- **Fast Multi-Threaded Scanning**: Scans large folders (including `WinSxS`) without freezing the UI, with a standalone animated progress popup.
- **Interactive Storage Donut Chart**: Anti-aliased round breakdown chart on the right panel (toggleable via `Show / Hide Chart`).
- **5 Built-In Themes**: `Midnight Slate` (default), `Cyber Neon`, `Nordic Frost`, `Emerald Forest`, and `Clean Daylight` under `View -> Theme`, persisted automatically.
- **File Management**: Double-click to open files, `Delete` to move directly to Recycle Bin, `Shift+Delete` for permanent deletion with confirmation dialog, plus Explorer, Command Prompt, and Properties integration.
- **GitHub Auto-Updater**: Checks GitHub Releases on launch and via `Help -> About -> Check for Updates`, downloads installers in-app, and launches them directly.

## Building from Source

```powershell
cargo test --offline
cargo build --release --offline
```

To build the standalone Windows installer (`installer/`):

```powershell
Set-Location installer
cargo build --release --offline
```

## Configuring Auto-Update

Set `GITHUB_REPO` in `src/updater.rs` to `"owner/repo"` or `"https://github.com/owner/repo"`.
