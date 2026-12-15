# Floating Lyrics (Rust + Tauri v2)

Transparent Windows floating lyrics desktop app inspired by Sunamu, powered by **Tauri v2** and a **100% native Rust** backend.

## Features
- **Native Windows SMTC**: Reads Spotify, Chrome/Edge/Firefox (YouTube & YouTube Music), and local players directly via `windows::Media::Control` (no external sidecar).
- **Word-by-Word Karaoke**: Automatic cascade **NetEase YRC → Kugou KRC → LRCLIB**, plus manual search & per-track offset (`track-overrides.json`).
- **Offline Japanese Kana + Romaji**: Uses `lindera` (`embed-ipadic`) + `wana_kana` with modern lyric reading overrides and idle memory unloading.
- **Lyrics Translation**: Dual Google Translate POST providers with 429 cooldown, same-language auto-skip, and Romaji-to-Hiragana fallback.
- **Smart Click-Through & Edit Mode**: Native `GetCursorPos` bounds tracking, DPI-safe custom drag & 8-way resize (`Ctrl+Shift+E`), Hard Lock (`Ctrl+Shift+L`), Show/Hide (`Ctrl+Shift+H`), System Tray, and live-preview Settings window.

## Prerequisites
- **Node.js** 18+
- **Rust** (`rustup` + `stable-x86_64-pc-windows-msvc` + Visual Studio 2022 C++ Build Tools)
- **Microsoft Edge WebView2 Runtime** (pre-installed on Windows 10/11)

## Development & Build
```powershell
npm install
npm run tauri dev
npm run tauri build
```

## Author
Made by **Nabil Azdian / Kasumi Yuu** • IG [@mnabzfz](https://instagram.com/mnabzfz)
