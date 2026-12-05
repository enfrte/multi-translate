# Multi Translate

A desktop app for editing local translation JSON files side by side. Link one
file per language, keep every file in sync with the source file's key order, and
machine-translate text with the [MyMemory](https://mymemory.translated.net/)
API.

Built with Tauri 2 (Rust) and Svelte 5.

## Features

- Link flat JSON translation files, one per language, with a searchable
  ISO 639-1 language picker and an optional flag/country override.
- The first linked file becomes the source file; change it at any time from the
  File menu or the toolbar.
- Source-ordered key list with a search box that matches keys and values in
  every readable linked file.
- Expandable rows showing every linked language, with inline editing that saves
  only the affected key. `Ctrl`/`Cmd`+`Enter` saves, `Escape` cancels, and
  clicking away saves.
- Key-consistency report per file (missing keys, extra keys) and duplicate-key
  detection. Warnings never block editing.
- Add-key dialog with one textarea per language and robot buttons that translate
  from one language into every other linked language.
- Missing and invalid files are marked in the UI. Invalid files are excluded
  from editing until they are fixed and reloaded.
- Dated error log (`YYYY-MM-DD-error-log.txt`) with a Help menu entry to open
  today's log, a previous log, or the log folder.
- MyMemory contact email support, 500-byte sentence-aware chunking, placeholder
  protection, HTML-entity decoding, a 15-second timeout, and one retry on
  network failure.

## Requirements

- Node.js 22 or newer (Node 24 is used in development)
- Rust 1.92 or newer
- Tauri 2 system dependencies for your platform

### Linux build dependencies

Ubuntu/Debian:

```bash
sudo apt-get update
sudo apt-get install -y \
  build-essential \
  curl \
  wget \
  file \
  libwebkit2gtk-4.1-dev \
  libxdo-dev \
  libssl-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev
```

Fedora:

```bash
sudo dnf install -y \
  @development-tools \
  webkit2gtk4.1-devel \
  openssl-devel \
  libappindicator-gtk3-devel \
  librsvg2-devel
```

Arch:

```bash
sudo pacman -S --needed \
  base-devel \
  webkit2gtk-4.1 \
  openssl \
  libappindicator-gtk3 \
  librsvg
```

Windows and macOS use the standard
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). Windows builds
use the NSIS installer.

## Development

```bash
npm install
npm run tauri dev
```

Other useful commands:

```bash
npm run check          # Svelte + TypeScript diagnostics
npm run build          # build the web frontend only
cargo test --manifest-path src-tauri/Cargo.toml
```

## Production builds

```bash
npm run tauri build
```

Platform bundles are written under `src-tauri/target/release/bundle/`.

- Linux: `.deb` and AppImage
- Windows: NSIS installer
- macOS: `.app` / `.dmg` (not part of the CI matrix, but Tauri can build it)

To request specific bundles directly:

```bash
npm run tauri build -- --bundles deb,appimage   # Linux
npm run tauri build -- --bundles nsis           # Windows
```

## Data and logs

Settings are stored with the Tauri store plugin in `settings.json` in the app
config directory:

- Linux: `~/.config/com.multitranslate.app/settings.json`
- Windows: `%APPDATA%\com.multitranslate.app\settings.json`
- macOS: `~/Library/Application Support/com.multitranslate.app/settings.json`

Error logs use the local date and live in the app log directory:

- Linux: `~/.local/share/com.multitranslate.app/logs/`
- Windows: `%LOCALAPPDATA%\com.multitranslate.app\logs\`
- macOS: `~/Library/Logs/com.multitranslate.app/`

The log file format is:

```text
2026-12-04T14:03:22+02:00 [ERROR] save_translation: Could not write file: ...
```

The MyMemory contact email is optional. When set, it is sent as the `de` query
parameter. It is stored locally and masked in error logs.

## Translation file format

Each linked file must be a flat JSON object with string keys and string values:

```json
{
  "START_BUTTON": "Start",
  "CANCEL_BUTTON": "Cancel"
}
```

Nested objects, arrays, numbers, booleans, and `null` values are rejected.
Duplicate keys make a file invalid until the duplicate is fixed.

Saving writes UTF-8 without a BOM, two-space indentation, unescaped non-ASCII
characters, and a trailing newline. The file is re-read before every save so
external edits are kept, and writes are atomic (same-directory temporary file
followed by a rename).

## Project layout

```text
src-tauri/src/
  lib.rs            app builder, plugins, menu, command registration
  commands.rs       thin Tauri commands and error mapping
  translations.rs   flat-JSON parsing, validation, atomic saving
  mymemory.rs       MyMemory client, chunking, placeholder protection
  logging.rs        dated error log and email masking
  settings.rs       linked files, source path, contact email persistence
  state.rs          app state, DTOs, key-consistency report
src/
  App.svelte
  lib/              state store, API wrappers, types, components
  app.css
```

## CI

`.github/workflows/build.yml` builds on Ubuntu and Windows with
`tauri-apps/tauri-action` and uploads the Linux and Windows installers as
workflow artifacts. Linux and Windows builds cannot be cross-compiled, so the
matrix runs each target on its own runner.
