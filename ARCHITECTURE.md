# YouTube Downloader architecture

```text
React / TypeScript UI
        │ typed Tauri commands and progress events
        ▼
Rust command layer
  URL and option validation ─ cancellation ─ error classification ─ new attempts
        │ argument array; no shell and no arbitrary CLI flags
        ▼
managed yt-dlp.exe ── FFmpeg/ffprobe ── Deno runtime
```

## Boundaries

- The React layer owns the form, the queue and its order. The settings, the history and the time of the next yt-dlp update are kept in WebView local storage and every value is checked when it is read back.
- Each download has an ID. Rust runs whatever it is asked to start and reports progress by that ID; how many run at once is decided by the queue (`src/downloads.ts`, a pure reducer with tests).
- Rust is the trust boundary. It accepts only YouTube HTTPS hosts and enumerated choices, checks the target directory, constructs a fixed output template, and starts `yt-dlp` directly without a command shell.
- `yt-dlp` remains the only extractor. YouTube Downloader does not implement YouTube protocols, decrypt content, or synthesize authentication/PO tokens.
- FFmpeg merges or remuxes selected streams and performs audio extraction. Deno supplies the restricted JavaScript runtime required by current YouTube challenge handling.

## Downloads

- **Quality.** `format_selector` limits the longest side and sorts by `-S res:N`, so a cap means the same for wide, vertical and ordinary videos.
- **File name.** `%(title)s [%(id)s] <codec> <resolution>.<ext>`, with the codec only when it was chosen. Every quality therefore has its own file. When the file was there before, the result says so instead of reporting a download.
- **New attempts.** `classify_error` turns the output of yt-dlp into a code. Temporary ones (403, bot check, network) are tried again up to three times, always with a newly read link; before the last attempt yt-dlp is updated if nothing else runs. Everything else is reported at once.
- **yt-dlp in use.** A read-write lock lets any number of downloads and previews run together, while an update waits for them and keeps new ones waiting.
- **Ending.** yt-dlp and everything it starts end with the app, also after a crash (`children.rs`): on Windows through a job object, on macOS each yt-dlp heads its own process group and a small shell beside it ends the group once the app is gone. What was not finished is shown as interrupted at the next start and continues from its partial files.

## Updating the app

`update.rs` learns the latest version from the address `releases/latest` leads to, its size from the installer and its notes from `CHANGELOG.md` under that tag. It does not use the GitHub API, which answers one address only 60 times an hour. It downloads `YouTubeDownloader-<version>-setup.exe` and compares it with the `.sha256` beside it. It starts the installer only for a copy installed by NSIS, with `/P /R /UPDATE`, and then ends the app. The checksum finds a damaged download; it does not protect from a forged release, which only a signature could do.

## Tool lifecycle

Release builds stage verified tools in `src-tauri/resources/tools`. On first launch they are copied to the per-user Tauri app-data folder. The `yt-dlp` executable in that writable folder is updated once a day with the official `yt-dlp --update-to stable` flow, without replacing the application or writing into Program Files. A newer app release refreshes changed Deno/FFmpeg payloads but deliberately does not overwrite a newer self-updated `yt-dlp`.

Tool lookup order is: explicit `STREAMFORGE_*` environment override, managed app-data copy, bundled resource, then `PATH`. This permits development with system tools and production with self-contained installers.

## Security properties

- No shell interpolation and no user-supplied extra arguments.
- HTTPS and a fixed YouTube host allow-list. yt-dlp is limited to its YouTube extractors as well, because some YouTube links lead on to other addresses.
- The window gets only the permissions it uses (`capabilities/default.json`). It cannot read the clipboard: the backend does and passes on nothing but a YouTube link.
- Tool downloads in the build script are verified with publisher-provided SHA-256 files.
- Browser-cookie support is opt-in and restricted to known browser identifiers. Cookies are passed directly to yt-dlp and never returned to or stored by the UI.
- PO Token failures are explained, not bypassed. A supported provider can be added later at the yt-dlp layer without changing the UI architecture.

## What differs on macOS

`tauri.macos.conf.json` replaces the window of `tauri.conf.json`: the system draws its three buttons over the app's own title bar, so `TitleBar.tsx` leaves room for them and draws none (`src/platform.ts` tells the systems apart). `mac.rs` has the Slovak menu of the app; its item for quitting closes the window, so the question about running downloads is asked. Quitting from the Dock skips that question, the downloads end all the same. `update.rs` looks for `YouTubeDownloader-<version>-macos-arm64.dmg` and its `.sha256` in the latest release and only opens the page of that release, it replaces nothing. `notify.rs` uses the notification center of each system, and Safari is offered as a source of cookies.
