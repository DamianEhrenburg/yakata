# Changelog

All notable changes to Yakata are documented here.

## [0.5.0] - 2026-12-30

### Added
- Collapsible collections to group related visual novels into stacked cards in `All novels`, browse them from the sidebar, customize covers and membership, or assign novels from the right-click menu and the detail `...` menu.
- Virtualized compact list view alongside the cover grid, toggled from the library topbar, showing release year, developer, and rounded VNDB average length.
- VNDB list sync in Settings using a saved API token (also prefilled in `VNDB list` import) to automatically or manually push reading status and 1-10 ratings while leaving your VNDB notes untouched.
- Adaptive wallpaper theming (`Adapt theme to wallpaper`) and optional `Translucent panels` in `Settings -> Appearance`.
- In-app updates for installer and portable builds via GitHub Releases with SHA-256 verification against `SHA256SUMS.txt` before launching the update.
- JSON backup v2 preserving collections while remaining compatible with older backups.
- Two-step `Delete visual novel` action in the library card and list right-click menu.

### Changed
- Shifted default dark surfaces from cool slate-blue to a warm dark palette matching the default background, and updated buttons, icons, modals, and menus to follow custom wallpaper palettes consistently.
- Replaced native browser hover tooltips with dark themed tooltips across icon controls and removed redundant hover labels.

### Fixed
- Right-click `Launch` appearing active for visual novels without a configured executable or Steam App ID.

## [0.4.1] - 2026-12-07

### Changed
- Dragging additional folders or executables onto `Scan folder` now appends them to the current queue instead of replacing it, preserving existing VNDB matches and skipping duplicates.
- Added a `Clear list` action in `Scan folder` and renamed selection clearing to `Deselect`.
- Moved the VNDB link out of the detail title bar into the `Info` metadata block and the `...` menu so long titles use the full panel width.
- Renamed the secondary executable menu item to `Run another .exe` and removed the redundant `Loaded` label from VNDB search cards.

### Fixed
- `Browse` and `Scan` misidentifying technical subfolders like Ren'Py's `lib` as a separate game when scanning a single novel folder directly.
- Uneven `/` separator spacing between executable name, release year, and developer in `Scan folder` and `VNDB list` rows.
- Dropping a single executable or single game folder onto `Scan folder` switching back to `Single title`.

## [0.4.0] - 2026-12-07

### Added
- Sidebar shelves for `All novels`, reading statuses, and `Favourites` with live counts, alongside unified topbar search, sorting, and tag filters.
- Three-tab Add Visual Novel modal with single-title search, bulk folder scanning, and VNDB user list import.
- Multi-folder and multi-executable drag-and-drop into the library window and inline VNDB match switching per scanned folder.
- Direct `Scan folder` and `Import VNDB list` links on the empty library screen.
- Live drag-and-drop card reordering saved in custom order.
- 5-shard 1–10 crystal rating picker, clickable tag filter pills, and VNDB release year, developer, and average length fields in the Info tab.
- Optional Discord Rich Presence `App name` field so you can show either the novel title or a custom app header like `Yakata`.
- Local cover serving over an async `yakata` custom protocol with path allowlisting, magic-byte validation, and URL-hashed cache filenames.

### Changed
- Replaced Geist with Cormorant Garamond SemiBold for main display headings, paired with native Segoe UI Variable for interface text.
- Reworked the library grid, detail panel tabs, Routes layout, VNDB search cards without floating cover badges, and Settings page.
- Virtualized large libraries past 160 entries and VNDB import lists past 80 rows, with debounced search and bounded background cover caching.
- Prioritized VNDB cover art over local folder images during folder scanning, and removed `No status` from status dropdowns.
- Unified button states, keyboard navigation across tabs and dropdowns, and versioned lowercase release filenames `yakata-0.4.0-setup.exe` and `yakata-0.4.0-portable.zip`.

### Fixed
- Scrollbar jumping on 1000+ entry libraries by replacing `content-visibility: auto` on cards with `contain: layout style`, disabling scroll anchoring, and clamping virtual window bounds.
- Cover art micro-zooming when switching between detail panel tabs by reserving a stable scrollbar gutter.
- Missing covers after restoring JSON backups by hashing cache filenames by URL, relinking local cache files offline, falling back to `cover_url` on read errors, and re-caching missing files on startup and import.
- `Switch` lockout in `Scan folder` when selecting a VNDB match already in the library.
- Stale play sessions attaching after a backup restore, shared cover files getting removed when deleting duplicate entries, Discord Unicode character length limits, wrapper-process startup grace timing, and Windows atomic file rename locks.
- Backup import validation with a 32 MB limit and ID normalization, nested `[spoiler]` parsing, and launcher argument isolation for helper tools.

## [0.3.2] - 2026-11-20

### Fixed
- Switched update checks from the GitHub REST API to the releases redirect to avoid rate limits on VPNs and shared IPs.
- Removed rounded corners from the sidebar update button to match the other sidebar items.

## [0.3.1] - 2026-11-20

### Added
- Portable mode via `portable.txt`, storing library, settings, covers, and logs in a local `data/` folder.
- Direct VNDB lookup by ID, such as `v17`.
- Browse button for selecting local cover images in the Add VN form.
- `SHA256SUMS.txt` checksums in release artifacts.

### Changed
- Moved library saves, settings writes, and Discord Rich Presence off the UI thread.
- Shared a single HTTP client with a 15-second timeout for VNDB requests and cover downloads.
- Deepened the dark burgundy palette, removed excess glow shadows, and unified rating badge styling.
- Improved folder title parsing for dots, version suffixes, and Japanese brackets.

### Fixed
- Deleting a visual novel no longer removes custom cover files located outside Yakata's cache.
- Prevented play sessions from being overwritten when editing the library while a game closes.
- Switched Windows URL and Steam launching to `ShellExecuteW` without console window flashes, with URL scheme validation and proper query encoding.
- Detected Steam's install folder from the Windows registry and ignored sleep gaps and sessions under 10 seconds in playtime tracking.
- Ignored outdated VNDB search responses, blocked duplicate route names, and fixed the cancel button in description and notes editors.
- Fixed topbar layout on smaller windows, checkbox click flashes, and primary button hover states.

## [0.3.0] - 2026-11-15

### Added
- Single-step visual novel creation with automatic VNDB metadata fetching, tags, and cover art download.
- Manual play session logging and deletion in the History tab.
- In-app GitHub update checker and notification banner.
- Sort direction toggle in topbar with ascending/descending modes.
- Toggle button for Locale Emulator in launch settings.
- VNDB search sorting controls and rating badges on cover previews.
- Interactive story route tracking with active route selection and progress counter.
- Two-line Discord Rich Presence with natural route naming.
- VNDB spoiler and engine feature tag filtering.

### Changed
- Unified custom checkbox controls across the entire application.
- Replaced static background image with procedural two-point lighting falloff and vector film grain.
- Upgraded Dioxus framework dependencies and optimized VNDB search response time.
- Refined tag chips with fixed layout dimensions and smooth hover highlighting.

### Fixed
- Reset filters action in empty library view updating UI signals immediately.
- Prevented layout reflow, button overlap, and flickering when interacting with tags.
- Hidden spinner arrows in session duration number inputs.

## [0.2.1] - 2026-11-10

### Fixed
- Detail panel: aligned notes edit button inline next to placeholder text to match tags style and prevent overlap with delete button.

## [0.2.0] - 2026-11-03

### Added
- Rebranded application to Yakata with Bordeaux Velvet crystal identity and custom typography.
- Novel tracking statuses: Reading, Completed, Plan to Read, On Hold, Dropped.
- Topbar status filter dropdown aligned horizontally with existing controls.
- Personal score system (1-10) with cover badges and rating sorting.
- Windows process watchdog using Win32 ToolHelp to track game runtime across wrapper executables.
- Locale Emulator (LEProc.exe) support for Japanese visual novels.
- Direct "Open on VNDB" button on the details panel.
- JSON library backup export and import tools in settings.
- Custom background wallpaper support preserving ambient starfield overlays.
- Automatic library migration from Kakera on first launch.

### Changed
- Bumped application version to 0.2.0.
- Normalized logo color filters in CSS to preserve original burgundy crystal assets.
