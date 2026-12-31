# DexNotch

An open-source, ultra-lightweight **living Dynamic Island notch for Windows** built in pure Rust + Direct2D / DirectComposition (~2 MB binary, zero Electron/WebView bloat).

Inspired by Nusalabs Nusa Notch, **DexNotch** brings 1:1 living notch physics, pages, lyrics, widgets, and productivity tools into one fast, modular, **100% free & open-source** Windows companion under DexLab (`dexlabdev`) — with every feature (including Calendar sync, Ask AI, Translate, 9 Widgets, Floating style, and Translucent Glass) completely unlocked.

## Themes & Appearance

- **Dark Black (`#000000`, Default)**: Pure AMOLED-black concave-ear notch (`150x30` idle pill, `420x172` expanded canvas, subtle `0.85px` diagonal rim light).
- **Translucent Glass**: Windows `HostBackdrop` frosted acrylic blur behind the notch with configurable opacity (`35%`, `65%`, `85%`) and translucent glass cards.
- **Graphite**: Smooth brushed slate charcoal (`#1C1E24`).
- **Grey**: Neutral cool dark grey (`#2E3138`).
- **Midnight**: Deep indigo-slate (`#0A101E`).
- **Classic & Floating Styles**: Smoothly morphs between top-anchored concave notch ears and detached floating capsule (`100%`–`150%` scaling).

## Features

- **Living Notch Physics & Mascot**: 8-substep underdamped spring physics (`110–420` stiffness), adaptive idle status rings (Pomodoro, Water, Todo), 5-bar equalizer, animated cyan-halo mascot eyes, multi-display support, and fullscreen auto-hide.
- **Music & Synced Lyrics**: Automatic Windows GSMTC media controls (Spotify, YouTube, browsers, etc.), album art, scrubber bar, live synced lyrics from [LRCLIB](https://lrclib.net), split lyrics view (`520x172`), timing offset, and pop-out **Floating Lyric Card** (`380x236`).
- **Today & Notifications**: Live Windows toast notification pill (with optional privacy mode) and Today feed.
- **To-do & Google Calendar**: Daily, timed, and recurring tasks with snoozeable notch reminders, plus private Google Calendar `.ics` iCal sync with `RRULE` recurrence support.
- **Notes & Rich Note Editor**: Color-coded pinned notes (`notes.json`), checklist toggling, drag-text-to-note, pop-out editor with inline quick math/currency, and AI writing tools.
- **Ask AI, Translate, Quick Math & Currency**:
  - Instant offline math (`12 * 8 =`, `2^10 =`) and cached live currency conversion (`100 usd to idr =` via Frankfurter / ExchangeRate-API).
  - Bring-your-own-key **Gemini** or **OpenAI-compatible** endpoint (encrypted locally via Windows DPAPI).
  - Side-by-side translator (`Tab`) across 25+ languages, natural-language task creation, and **Selected Text AI** (`Ctrl+Alt+A`).
- **Smart OCR (`Ctrl+Alt+T`)**: Drag over any region of your screen to copy text offline via Windows `OcrEngine`, save as a note, or ask AI about it.
- **File Shelf & Clipboard History**: Drag-and-drop files onto the notch for quick access + persistent clipboard history (up to 100 items, pin/copy/clear).
- **Pomodoro & Water Reminders**: 4-round Focus / Short Break / Long Break timer with daily stats, plus hydration bottle & daily goal tracking.
- **9 Live Widgets**: Weather ([MET Norway](https://www.met.no/en)), Battery, World Clock, This Week, Focus Today, Water, Moon Phase, Event Countdown, and Next Prayer.
- **Offline Prayer Times**: Astronomical calculation with 14 methods (Kemenag RI, JAKIM, MUIS, Umm al-Qura, Egyptian, Diyanet, Karachi, ISNA, MWL, etc.), Windows Geolocation or city picker, reminders, and auto-pause media.
- **System HUD & Popups**: Volume, Caps Lock, Input Language, Battery/Charger, Wi-Fi, and Bluetooth headset connection popups.

## Default Shortcuts

| Action | Default Shortcut |
|---|---|
| Ask AI / Translate | `Ctrl + Alt + Space` |
| Selected Text AI | `Ctrl + Alt + A` |
| Smart OCR | `Ctrl + Alt + T` |
| Quick Note | `Ctrl + Alt + N` |

All shortcuts can be customized in **Settings → Ask AI & Shortcuts**.

## Build from Source

Requires Rust (MSVC toolchain) on Windows 10/11:

```powershell
cargo build --release
```

The standalone binary is emitted at `target\release\dexnotch.exe`.

## Data & Privacy

All settings, notes, tasks, clipboard history, and DPAPI-encrypted API keys are stored locally under `%APPDATA%\DexNotch\` and `%LOCALAPPDATA%\DexNotch\`. Nothing is sent to third-party servers except explicit user-initiated requests (LRCLIB lyrics, MET Norway weather, Frankfurter exchange rates, your Google Calendar `.ics` link, and your own AI provider key).

## License

MIT — see [LICENSE](LICENSE).
