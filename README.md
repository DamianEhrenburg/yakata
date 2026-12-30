<p align="center">
  <img src="./assets/yakatalogo.png" alt="Yakata Logo" width="440">
</p>

<h1 align="center">Yakata</h1>

<p align="center">
  <a href="https://github.com/DamianEhrenburg/yakata/releases/latest">
    <img src="https://img.shields.io/badge/release-v0.5.0-9b1b30?style=flat-square" alt="Latest release">
  </a>
  <a href="https://github.com/DamianEhrenburg/yakata/blob/main/LICENSE">
    <img src="https://img.shields.io/badge/license-MIT-3f3f46?style=flat-square" alt="License">
  </a>
  <img src="https://img.shields.io/badge/platform-Windows-1e1b4b?style=flat-square" alt="Platform Windows">
</p>

<p align="center">
  Visual novel library, launcher, and playtime tracker for Windows, built with Rust and Dioxus.
</p>

<p align="center">
  <img src="./assets/screenshot.png" alt="Yakata Library Preview" width="100%">
</p>

<p align="center">
  <img src="./assets/discord_activity.png" alt="Discord Rich Presence Preview" width="85%">
</p>

## Overview

Yakata is a desktop visual novel launcher and tracker for Windows. It catalogs your collection, pulls metadata and covers from VNDB, tracks playtime across launcher and wrapper processes, and displays Discord Rich Presence.

## Features

- Add visual novels one by one, scan local game folders in bulk via drag-and-drop with VNDB match switching, or import a VNDB user list
- Pull metadata, descriptions with hidden spoilers, tags, developers, average length, and cover art from VNDB
- Track total playtime and session logs across child processes and engine wrappers
- Launch Japanese titles with Locale Emulator directly from the app
- Organize your library with sidebar shelves, collapsible collections, clickable tags, search, 10-point crystal ratings, and drag-and-drop custom order
- Virtualized grid and compact list views with local cover caching, built to stay fast past 1000+ entries
- Push reading status and 1-10 ratings to your VNDB list without touching VNDB notes
- Adaptive wallpaper theming and optional translucent panels
- Track story routes, manual sessions, and personal notes
- Discord Rich Presence with optional app name, game status, active route, and elapsed playtime
- Blur 18+ covers with reveal on hover
- In-app updates via GitHub Releases with SHA-256 verification
- Export and import JSON library backups (including collections) with automatic cover recovery

## Download

Get the installer or portable archive from [Releases](https://github.com/DamianEhrenburg/yakata/releases/latest):

- `yakata-0.5.0-setup.exe` - Windows NSIS installer
- `yakata-0.5.0-portable.zip` - Portable build storing data in a local `data/` folder via `portable.txt`
- `SHA256SUMS.txt` - SHA-256 checksums for release files

## Building from Source

Requires [Rust](https://rustup.rs/) and [Dioxus CLI](https://dioxuslabs.com):

```bash
cargo install --locked dioxus-cli --version 0.7.10
dx build --release
```

## Acknowledgments

Based on [kakera](https://github.com/enotan/kakera) by [enotan](https://github.com/enotan).

## License

This project is licensed under the [MIT License](LICENSE).
