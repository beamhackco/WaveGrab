<div align="center">

<img src="assets/icon-256.png" width="128" height="128" alt="WaveGrab icon">

# WaveGrab

[![100% Rust](https://img.shields.io/badge/100%25-Rust-1EB555?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Windows 10 · 11](https://img.shields.io/badge/Windows_10_·_11-native-1EB555)](https://github.com/beamhackco/WaveGrab/releases/latest)
[![Release](https://img.shields.io/github/v/release/beamhackco/WaveGrab?label=release&color=1EB555)](https://github.com/beamhackco/WaveGrab/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-1EB555)](LICENSE)

**Paste a YouTube or Spotify link, get a WAV or MP3, and drag its waveform straight into your DAW.**<br>
Or type a song name and pick the right artist from a list with covers. WaveGrab takes the best
stream YouTube has, converts it once with FFmpeg and lets you preview and slice it in the window.

*"Burdened with glorious waveforms."*

[![Download for Windows](https://img.shields.io/badge/Download_for_Windows-1EB555?style=for-the-badge&logo=data:image/svg%2Bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0id2hpdGUiIGQ9Ik0xMSAzaDJ2MTAuMmwzLjYtMy42IDEuNCAxLjQtNiA2LTYtNiAxLjQtMS40IDMuNiAzLjZWM3pNNCAxOWgxNnYySDR6Ii8%2BPC9zdmc%2B)](https://github.com/beamhackco/WaveGrab/releases/latest/download/WaveGrab.exe)

**[Download WaveGrab](https://github.com/beamhackco/WaveGrab/releases/latest)** · [How to use it](#using-it) · [ภาษาไทย](README.th.md)

</div>

![WaveGrab with three downloaded tracks: one paused partway through, one with a slice selected](docs/main.png)

## Using it

1. Run `WaveGrab.exe`. The first time, click **Install tools** (see "Tools" below).
2. Paste a link and press **Grab**. You can paste several links at once, separated by
   spaces.
   - YouTube / YouTube Music: videos, playlists, albums
   - Spotify: tracks, albums, playlists (the first 100 songs of a playlist)

   Or **type a song name**. A list of matching songs appears under the box, each with its
   album cover, artist, album and length, so you can pick the right version. Click one to download
   it, or use ↑ ↓ and Enter. **Songs** lists the official tracks on YouTube Music;
   **Videos** lists music videos and other uploads, showing the artist taken from the
   video title and who uploaded it. Esc closes the list.

   ![Typing "heaven" lists songs called Heaven by different artists, each with its cover, album and length](docs/search.png)

3. Pick **WAV** or **MP3** and the quality before grabbing. Each track keeps the setting
   it was queued with.
4. When a track is done:
   - **Drag the waveform** into your DAW: onto a track, the arrangement, or a sampler.
   - **Click** anywhere on the waveform to play from there. **Space** pauses. The preview
     volume slider is in the bottom bar (default 50%; click the speaker to mute). It only
     affects listening, never the files.
   - **✂ Slice** (or Shift-drag) selects part of the track. Drag inside the selection to
     drop just that part. Slices are saved as WAV under `Slices\` in the download folder.
   - Read its **tempo and key** beside the format, such as `142 BPM` and `F#m`. Both are
     estimates: hover over the key to see how sure WaveGrab is (a `?` means not very), and
     right-click the waveform to pick half, double or another likely tempo.
   - Right-click for *Show in folder*, *Copy file path* and *Open source page*.

**Language:** the **EN | ไทย** switch in the top bar changes the whole app between
English and Thai, including status and error messages. The first time, WaveGrab picks
Thai if Windows' display language is Thai. Your choice is saved.

Finished tracks stay in the list the next time you open the app. Removing a track from
the list leaves the file on disk.

## Quality

WaveGrab always downloads the best audio stream YouTube has (usually Opus at 130–160
kbps and 48 kHz), exactly as YouTube serves it. It then converts it **once** with FFmpeg:

| Format | Options | Notes |
|---|---|---|
| WAV | **32-bit float** (default), 24-bit, 16-bit | 32-bit float is a perfect copy of the decoded audio. 16-bit is dithered. |
| MP3 | **320 kbps CBR** (default), V0, 256, 192, 128 | One encode from the original stream, with tags and cover art. |
| Sample rate | **Source rate** (default), 48 kHz, 44.1 kHz | Resampled with SoX quality when FFmpeg has it. |

A higher setting keeps everything the source has, but it can't add detail that isn't
there.

**Spotify:** Spotify's own audio is DRM-protected, so WaveGrab doesn't touch it. It reads
the track's title, artists and length from Spotify's public embed page (no account
needed), then downloads the same song from YouTube Music. Candidates are scored on title,
artist and duration, and remixes, live versions, covers and re-recordings are penalized.
The card shows which upload was used and warns when the match is uncertain.

**YouTube Premium:** under Settings → *Use browser sign-in*, yt-dlp can use your browser's
YouTube login. That gives access to age-restricted videos, and Premium accounts can get
the 256 kbps stream on YouTube Music. Firefox works best.

## Tools

WaveGrab uses three external programs, which **Install tools** downloads from their
official GitHub releases into the `tools\` folder next to the exe:

- **yt-dlp** fetches the audio. It updates itself every few days; you can turn that off
  in Settings.
- **FFmpeg** converts the audio. The yt-dlp project's build includes LAME for MP3.
- **Deno** runs YouTube's JavaScript checks, which yt-dlp needs since late 2025. It's
  skipped when Node.js 22 or newer is already installed.

Copies already on your PATH are used when they're good enough.

## Files

- Downloads go to `Music\WaveGrab` by default. Change it with the folder button.
- Settings, the track list (`library.json`) and `tools\` live next to the exe when that
  folder is writable. Otherwise they go to `%LOCALAPPDATA%\WaveGrab`. Set the
  `WAVEGRAB_HOME` environment variable to use a different folder.

## Building

```powershell
cargo build --release
```

The build output goes to `target\`. If the project sits in a synced folder such as
OneDrive, move it elsewhere with a local `.cargo\config.toml` (git ignores that file), for
example `[build]` `target-dir = "C:/Users/<you>/.wavegrab/target"`. `build.rs` embeds `assets\wavegrab.ico` and the version info
into the exe, which needs the Windows SDK's `rc.exe`. To redraw the icon, run
`python scripts/make_icon.py` (needs Pillow). TLS uses Windows' own SChannel, so no C toolchain is needed
for crypto.

Command-line checks (these print to the console):

```text
WaveGrab.exe --tools                     which tools were found
WaveGrab.exe --resolve <link>            what a link expands to
WaveGrab.exe --search [videos] <name>    the song list typing a name shows
WaveGrab.exe --match <spotify link>      which YouTube Music upload each track matches
WaveGrab.exe --grab <link>               full download with the saved settings
WaveGrab.exe --convert <file> <dir> wav f32 orig [cover]
WaveGrab.exe --peaks <file>               waveform, tempo and key of a file
WaveGrab.exe --slice <file> <start> <end>
```

For test runs, `--grab` takes overrides from environment variables so the saved settings
and download folder stay untouched: `WAVEGRAB_OUT` (folder), `WAVEGRAB_FORMAT`
(`wav`/`mp3`), `WAVEGRAB_QUALITY` (`f32`, `s24`, `s16`, `320`, `v0`, `192`) and
`WAVEGRAB_RATE=44100`.

`cargo run --example droptarget` opens a test window that logs dropped files. Use it to
check drag-out without a DAW.

## How it's built

| File | Role |
|---|---|
| `src/resolve.rs` | Link → list of tracks (Spotify embed data, yt-dlp playlist expansion) |
| `src/ytmusic.rs` | YouTube Music search (the song list, and matching for Spotify) |
| `src/pipeline.rs` | yt-dlp download → FFmpeg conversion → tags/cover → waveform, tempo and key |
| `src/waveform.rs` | Decodes the result into min/max/RMS per 5 ms for drawing |
| `src/music.rs` | Tempo and key ([stratum-dsp](https://github.com/HLLMR-VENTURES/stratum-dsp)) |
| `src/dragout.rs` | Drag to other apps through the Windows shell (`SHDoDragDrop`), like Explorer |
| `src/player.rs` | Preview playback (rodio) |
| `src/tools.rs` | Finds, installs and updates yt-dlp / FFmpeg / Deno |
| `src/app.rs` | The window |
| `src/i18n.rs` | English/Thai: `t("English", "ไทย")` next to each piece of text |

Only download audio you have the right to use.

## License

WaveGrab is released under the [MIT License](LICENSE). yt-dlp, FFmpeg and Deno, which
**Install tools** downloads, are separate programs under their own licenses (the FFmpeg
build is GPL).
