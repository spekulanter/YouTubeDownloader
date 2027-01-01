# Third-party notices

This repository orchestrates or may redistribute the following independently maintained software. Before publishing an installer, keep the exact license files shipped with the selected binary versions and review the corresponding obligations.

| Component | Project | Typical license / note |
|---|---|---|
| Tauri | https://github.com/tauri-apps/tauri | Apache-2.0 OR MIT |
| React | https://github.com/facebook/react | MIT |
| yt-dlp | https://github.com/yt-dlp/yt-dlp | Unlicense, plus third-party notices in official executable distributions |
| yt-dlp-ejs | https://github.com/yt-dlp/ejs | Unlicense with bundled third-party ISC/MIT components |
| Deno | https://github.com/denoland/deno | MIT |
| FFmpeg | https://ffmpeg.org | LGPL/GPL depending on build configuration; the selected Gyan essentials build for Windows and the martin-riedl.de build for macOS are GPLv3 |
| Rust libraries: reqwest, sha2, arboard, tauri-winrt-notification, tokio, windows-sys and others in `src-tauri/Cargo.lock` | https://crates.io | mostly MIT OR Apache-2.0 |
| Lucide | https://github.com/lucide-icons/lucide | ISC |

The build script verifies archive integrity but does not replace a release compliance review. Add the license texts from the exact staged release payloads to a public distribution and provide source/source-offer information where required.
