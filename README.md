<p align="center">
  <img src="public/logo.svg" width="96" height="96" alt="Reverse logo" />
</p>

<h1 align="center">Reverse</h1>
<p align="center"><b>Lightweight game clipping for Windows.</b><br/>Always recording in the background, saves the last moments with one key — with almost zero performance impact.</p>

---

## Features

- **Replay buffer** – keeps the last 5 s … **30 minutes** ready; one hotkey saves it.
- **Two hotkeys only** – one for clips (`F8`), one for screenshots (`F7`). When you press one, a small in-game box asks **Game window** or **Full screen** (press the key again to switch, or just wait). You can also set it to always use one.
- **GPU encoding** – NVIDIA NVENC, AMD AMF, Intel Quick Sync (H.264 / HEVC / AV1) with CPU fallback. Capture uses Windows.Graphics.Capture and goes straight to the encoder without copying frames through the CPU.
- **Instant saving** – clips are stitched from 1-second segments without re-encoding, so saving takes a fraction of a second.
- **Audio** – game/system audio (any output device) and microphone, separate volumes, optional separate tracks.
- **Media library** – clips & screenshots, grouped by date, search, filter by game, favourites, hover previews, bulk select, copy to clipboard (paste straight into Discord).
- **Editor** – trim with a filmstrip timeline, fast (lossless) or frame-accurate export, resize, change FPS, mute, and one-click **Discord 10 MB** compression.
- **Screenshots** – instant (Desktop Duplication), PNG / JPG / WebP, auto copy to clipboard.
- **Settings** – FPS (30–240), resolution, bitrate, CBR/VBR, encoder & preset, monitor, cursor, buffer location, library size limit, overlay position, sounds and more.
- **Themes** – System (auto), Dark, Light and three custom themes: **Aurora**, **Ember**, **Sakura**, plus accent colours.
- **Start with Windows** – sits in the tray; the window is fully unloaded when closed, so idle RAM use is tiny.
- **One-click updates** – new versions show up in the app; "Update now" installs silently and restarts Reverse. No setup wizard.
- **Hungarian & English** UI.

## Install

Download `Reverse_x.y.z_x64-setup.exe` from the [latest release](https://github.com/RubintRuben/reverse/releases/latest) and run it. The installer offers a desktop shortcut and lets you start Reverse right away.

## Development

Requirements: Node 20+, Rust (stable, MSVC), Visual Studio Build Tools (C++), WebView2 (included in Windows 11).

```powershell
npm install
./scripts/fetch-ffmpeg.ps1    # downloads the FFmpeg sidecar
npm run tauri dev
```

Build an installer locally: `npm run tauri build` (needs `TAURI_SIGNING_PRIVATE_KEY` for the update package).

## Releasing an update

```powershell
./scripts/release.ps1 0.2.0
```

This bumps the version, tags and pushes. GitHub Actions builds the installer, signs the update and publishes the release together with `latest.json`. Every running copy of Reverse sees the update and installs it with one click.

The workflow needs one repository secret: **`TAURI_SIGNING_PRIVATE_KEY`** (the contents of the private updater key).

## How it works

```
Windows.Graphics.Capture ──► GPU encoder (NVENC/AMF/QSV) ──► 1 s .ts segments (ring buffer on disk)
WASAPI loopback + mic ──► mixer (Rust) ──► AAC ─────────────┘
                                   hotkey ──► concat last N segments (no re-encode) ──► clip.mp4
```

- **Rust** (Tauri 2) runs the capture pipeline, audio, hotkeys, library and overlay.
- **FFmpeg** (bundled sidecar) does capture + hardware encoding.
- **Svelte 5** UI, compiled to ~60 KB of JS.

FFmpeg is bundled as a separate executable (GPL build by gyan.dev); its source is available at <https://ffmpeg.org>.
