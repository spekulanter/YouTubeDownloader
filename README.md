# YouTube Downloader

YouTube Downloader is a modern desktop wrapper around `yt-dlp` for Windows 10 and 11 and for macOS 13.3 or newer on Apple Silicon. Phones have [an app of their own](https://github.com/spekulanter/YouTubeDownloaderAndroid). It uses Tauri 2, Rust, React, TypeScript and Vite. It does not contain a custom YouTube extractor. This is an independent application, not affiliated with or endorsed by YouTube or Google.

What changed in each version is in [CHANGELOG.md](CHANGELOG.md) (in Slovak, as the app itself). The app was called StreamForge before version 0.1.1; the internal Tauri identifier, the storage keys, the executable crate name and the environment overrides keep that name so that existing user data and tool updates go on working.

## Features

- preview of every YouTube and YouTube Music link, loaded by itself; a copied link is offered with one click
- whole playlists and channels (up to 200 videos at a time) with a choice of videos
- a queue with 1 to 3 downloads at once, each with its own progress, cancellation and retry
- Auto/Best/8K/4K/1440p/1080p/720p quality caps that also fit vertical and wide-screen videos
- MP4, MKV and WebM output; Auto, AV1, VP9 and H.264 selection; a compatible MP4 with H.264 and AAC for older players
- the resolution in the file name, so the same video can be kept in several qualities
- MP3, M4A and Opus audio extraction
- manual and automatic subtitles with language patterns, plus thumbnail embedding
- optional cookies from the user's own Edge, Chrome or Firefox profile
- new attempts by itself when YouTube refuses a request only for the moment (HTTP 403, bot check, network trouble)
- safe closing: yt-dlp and FFmpeg always end with the app, and interrupted downloads can be continued from the history
- history that opens Explorer with the file selected; remembered folder and settings
- system notifications and progress on the icon in the taskbar or the Dock
- updates of the app from GitHub releases and a daily update of yt-dlp
- dark theme by default and a light one, with the app's own title bar

The resolution choices are caps named as YouTube names them: 1080p means up to 1920x1080, or 1080x1920 for a vertical video. A forced codec is strict; if YouTube has no matching stream, the app says so and suggests what to change. `Auto` is the safest choice. YouTube usually offers H.264 up to 1080p only, which also limits the compatible MP4.

Files are named `Title [id] 1080p.mp4`, with the resolution that was really downloaded. A forced codec is named as well, such as `Title [id] H.264 1080p.mp4`.

## What the app connects to

- **YouTube**, through yt-dlp, and the thumbnails of the videos.
- **GitHub**, for the latest release of this app at every start and of yt-dlp once a day. These are ordinary requests for public pages without any data about the user. Each can be switched off in the advanced settings.

The clipboard is read only when the app starts or comes to the front. Anything but a YouTube link is dropped at once, nothing from it is stored, and this can be switched off too.

## Architecture in one minute

React only sends typed settings. Rust validates every value and starts `yt-dlp` directly with an argument array—never through PowerShell or `cmd.exe`. Progress is returned as Tauri events. FFmpeg and Deno are separate managed tools, so `yt-dlp` can be updated independently from the application. See [ARCHITECTURE.md](ARCHITECTURE.md).

## Current YouTube requirements (2026)

Current yt-dlp YouTube support uses an external JavaScript runtime for challenge solving. Deno is the recommended runtime and current releases require Deno 2.3 or newer. The official PyInstaller `yt-dlp.exe` already bundles the matching `yt-dlp-ejs` scripts, so the release package does not enable remote script downloads.

Some sessions or videos may still require login cookies or a supported PO Token provider. YouTube Downloader can request cookies from the user's own browser profile but does not collect them, generate tokens, bypass access controls, or weaken yt-dlp security. Keep yt-dlp current and follow its official documentation if YouTube changes enforcement.

## Development prerequisites

- Windows 11
- Node.js 22 or later and npm
- Rust stable with the MSVC target
- Visual Studio 2022 Build Tools with **Desktop development with C++**
- WebView2 (included with Windows 11)
- yt-dlp, FFmpeg and Deno either in `PATH` or staged by the script below

```powershell
npm install
.\scripts\prepare-tools.ps1
npm run icon
npm run tauri:dev
```

Tests and checks, which also run on GitHub for every push and pull request (`.github/workflows/ci.yml`):

```powershell
npm test
npm run check
cargo test --manifest-path src-tauri/Cargo.toml
```

The tool-preparation script downloads for Windows:

- the latest official `yt-dlp.exe` and verifies it against the release `SHA2-256SUMS`;
- the latest official Deno x64 Windows ZIP and its `.sha256sum`;
- the Gyan FFmpeg release essentials ZIP from its official GitHub mirror, checked against the release asset SHA-256 digest.

On a Mac (Apple Silicon, in PowerShell 7) or with `-Platform macos` it takes `yt-dlp_macos` and the Deno build for Apple Silicon from the same releases, and a fixed signed FFmpeg build from ffmpeg.martin-riedl.de, whose SHA-256 is written in the script.

There, `npm run tauri:build` in the Terminal makes the disk image, `bash scripts/export-mac.sh` copies it to `outputs` under its final name, and the `CI` workflow does the same for every push and tries the app with `scripts/try-mac.sh`. The image is signed only ad hoc, not by an Apple developer account.

Downloaded executables are build inputs and are ignored by Git.

### First start on a Mac

Apple has not checked the app, so macOS refuses to open it the first time:

1. Open the `.dmg` and drag YouTube Downloader to Applications.
2. Open it from Applications and close the warning.
3. In System Settings, Privacy & Security, scroll down to the message about YouTube Downloader, choose Open Anyway and confirm with the password or Touch ID.

macOS asks this once for every new version.

For development with tools already installed, skip the download and set optional full-path overrides:

```powershell
$env:STREAMFORGE_YTDLP = 'C:\Tools\yt-dlp.exe'
$env:STREAMFORGE_FFMPEG = 'C:\Tools\ffmpeg.exe'
$env:STREAMFORGE_DENO = 'C:\Tools\deno.exe'
npm run tauri:dev
```

## Build the Windows installers

```powershell
.\scripts\build-release.ps1
```

The result is written to:

- `src-tauri\target\release\bundle\nsis\YouTube Downloader_0.2.0_x64-setup.exe`
- `src-tauri\target\release\bundle\msi\YouTube Downloader_0.2.0_x64_en-US.msi`

Run `scripts\export-release.ps1` to collect everything in `outputs`, under the names a release uses:

- `YouTubeDownloader-0.2.0-setup.exe` and its `.sha256`
- `YouTubeDownloader-0.2.0.msi`
- `YouTubeDownloader-0.2.0-portable.zip`
- `YouTubeDownloader-0.2.0-source.zip`

Extract the entire portable ZIP and launch `YouTubeDownloader.exe`, keeping its `tools` folder alongside it. Local history and managed tools still use the user's application-data area.

MSI creation requires the Windows VBSCRIPT optional feature. If it is disabled, build only the NSIS installer:

```powershell
.\scripts\build-release.ps1 -NsisOnly
```

## Build the macOS disk image

On a Mac with Apple Silicon:

```
pwsh scripts/prepare-tools.ps1
npm run tauri:build
bash scripts/export-mac.sh
```

The image is then `outputs/YouTubeDownloader-0.2.0-macos-arm64.dmg`, with its `.sha256`. GitHub builds one for every push too, as the artifact `youtube-downloader-macos` of the `CI` workflow.

## Publishing a version

1. Set the version in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` and `src-tauri/tauri.conf.json`, and write its section in `CHANGELOG.md`.
2. Push the commit and wait until `CI` passes. It also builds the disk image for macOS and tries it on a Mac.
3. Push a tag such as `v0.2.0`. The `Release` workflow checks that the versions agree, runs the tests, builds the installers for Windows, installs and updates the app on a clean machine, and publishes everything, with the disk image from `CI` and the section from the changelog.

A manual run of the workflow does everything except publishing. Every installed copy then offers the new version by itself, so a tag reaches all users. Write `(skúšobná)` after the date in the changelog to publish a pre-release, which is never offered.

Releases are not Authenticode-signed yet, so Windows warns about the installer when it is started by hand, and macOS has to be told to open the app. Signing secrets are intentionally not included in this repository.

## Updates

**The app** (from version 0.1.5) asks GitHub for the latest release at every start. One click downloads the installer, checks it against the published SHA-256, installs it and opens the app again. It does not start while videos are being downloaded. The portable, the MSI and the macOS version only announce the new version and open its page.

**yt-dlp** is updated once a day at the start, or any time with **Aktualizovať teraz** in the advanced settings. The app calls the official stable self-updater on the per-user managed copy. FFmpeg and Deno should be refreshed with a new signed application release (or by rerunning the preparation script during a new build), because their archives are verified at build time.

## Troubleshooting

- **403 / Forbidden or "not a bot":** the app tries again up to three times and updates yt-dlp before the last attempt. If that does not help, retry later or check whether the video needs your authenticated browser session.
- **Age/login restriction:** sign into YouTube in your own browser, close active private windows if necessary, and select that browser under advanced settings.
- **Cookies locked:** close the selected browser before retrying; yt-dlp must be able to read its profile database.
- **PO Token required:** install only a provider supported by current official yt-dlp documentation. YouTube Downloader deliberately does not invent or scrape tokens.
- **No matching formats:** switch codec to Auto or choose MKV.
- **"Už je v priečinku":** the folder has this video in this quality already, so nothing was downloaded. Choose another quality or folder.
- **FFmpeg/Deno missing:** run `scripts\prepare-tools.ps1` and rebuild, or set the corresponding environment override.

## Legal and licenses

Use YouTube Downloader only for content you own or are authorized to download, and respect platform terms and local law. The app itself does not remove DRM or access restrictions.

Tauri, React, yt-dlp, Deno and FFmpeg retain their respective licenses. The Gyan FFmpeg essentials build is GPLv3. A distributor must include all required third-party license notices and comply with the relevant source-offer/license obligations; the exact release binaries and notices should be reviewed before public redistribution.
