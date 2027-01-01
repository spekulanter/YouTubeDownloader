#!/bin/bash
# Installs the app from its disk image like a person would, starts it and checks that it
# prepares its tools, shows its window, quits from the keyboard and leaves no yt-dlp behind
# when it crashes. For a build machine only: it removes the app and its data at the end.
# Usage: try-mac.sh image.dmg folder-for-pictures
set -euo pipefail

image=$1
pictures=$2
app="/Applications/YouTube Downloader.app"
data="$HOME/Library/Application Support/sk.mabel.streamforge"
link="https://www.youtube.com/watch?v=aqz-KE-bpKQ"

fail() { echo "::error::$1"; picture failed; exit 1; }
picture() { screencapture -x "$pictures/$1.png" || echo "::warning::No picture of $1"; }
running() { pgrep -x streamforge; }
closed() { ! running; }
# wait_for 10 some command: true as soon as the command is, false after 10 seconds.
wait_for() {
  local left=$(($1 * 2))
  shift
  until "$@" > /dev/null 2>&1; do
    left=$((left - 1))
    [ "$left" -gt 0 ] || return 1
    sleep 0.5
  done
}
press() { osascript -e "tell application \"System Events\" to keystroke \"$1\" using command down"; }
window() { osascript -e "tell application \"System Events\" to tell process \"streamforge\" to get $1"; }
# click 100 50: that far from the corner of the window.
click() {
  local corner
  corner=$(window "position of window 1")
  osascript -l JavaScript -e "ObjC.import('CoreGraphics');
    const at = { x: ${corner%%,*} + $1, y: ${corner##*, } + $2 };
    for (const kind of [5, 1, 2]) { \$.CGEventPost(0, \$.CGEventCreateMouseEvent(\$(), kind, at, 0)); delay(0.1); }" > /dev/null
}

mkdir -p "$pictures"
if [ -e "$app" ] || [ -e "$data" ]; then
  echo "The app is already on this computer, this would remove it." >&2
  exit 1
fi
work=$(mktemp -d)
cleanup() {
  pkill -9 -x streamforge || true
  rm -rf "$app" "$data" "$work"
}
trap cleanup EXIT

echo "== Install"
mkdir "$work/image"
hdiutil attach "$image" -nobrowse -readonly -quiet -mountpoint "$work/image"
[ -L "$work/image/Applications" ] || fail "The image has no link to Applications"
ditto "$work/image/YouTube Downloader.app" "$work/YouTube Downloader.app"
hdiutil detach "$work/image" -quiet
# A browser marks what it downloads, and the system refuses marked tools.
xattr -w com.apple.quarantine "0083;00000000;Safari;" "$work/YouTube Downloader.app/Contents/Resources/tools/"*
mv "$work/YouTube Downloader.app" "$app"

codesign --verify --strict --verbose=1 "$app"
[ "$(lipo -archs "$app/Contents/MacOS/streamforge")" = arm64 ] || fail "The app is not for Apple Silicon"
oldest=$(plutil -extract LSMinimumSystemVersion raw "$app/Contents/Info.plist")
echo "The app says it needs macOS $oldest, this is $(sw_vers -productVersion)"
for tool in yt-dlp deno ffmpeg ffprobe; do
  needs=$(otool -arch arm64 -l "$app/Contents/Resources/tools/$tool" | awk '$1 == "minos" && !seen { print $2; seen = 1 }')
  echo "  $tool needs macOS ${needs:-?}"
  newest=$(printf '%s\n' "$oldest" "${needs:-0}" | sort -V | tail -n 1)
  [ "$newest" = "$oldest" ] || fail "$tool needs a newer macOS than the app"
done

echo "== First start"
open "$app"
wait_for 30 running || fail "The app did not start"
wait_for 90 test -x "$data/tools/ffprobe" || fail "The tools were not prepared"
for tool in yt-dlp deno ffmpeg ffprobe; do
  if xattr -p com.apple.quarantine "$data/tools/$tool" 2> /dev/null; then fail "$tool is still marked"; fi
done
"$data/tools/yt-dlp" --version
"$data/tools/deno" --version | sed -n 1p
"$data/tools/ffmpeg" -version | sed -n 1p
"$data/tools/ffprobe" -version | sed -n 1p
sleep 15
running > /dev/null || fail "The app ended by itself"
picture window
close=$(window '{position, size} of (first button of window 1 whose subrole is "AXCloseButton")')
seen="macOS $(sw_vers -productVersion), window $(window '{position, size} of window 1'), close button $close, menu $(window 'name of every menu bar item of menu bar 1')"
echo "$seen"

echo "== Cmd+Q"
press q || fail "The keyboard cannot be used here"
wait_for 20 closed || fail "The app did not quit"

echo "== Crash while yt-dlp runs"
cat > "$work/yt-dlp" <<'FAKE'
#!/bin/bash
# Stands in for yt-dlp: answers at once, and for a video it hangs with a child like FFmpeg.
case " $* " in
  *" --version "*) echo 2027.01.01; exit ;;
  *" --update-to "*) exit ;;
esac
here=$(dirname "$0")
sleep 300 &
echo "$$ $!" > "$here/running"
wait
FAKE
chmod +x "$work/yt-dlp"
printf %s "$link" | pbcopy
open --env "STREAMFORGE_YTDLP=$work/yt-dlp" "$app"
wait_for 30 running || fail "The app did not start again"
sleep 8
picture copied-link
click 400 142 # the field for the link
press v
wait_for 20 test -s "$work/running" || fail "The pasted link did not start yt-dlp"
picture pasted-link
read -r parent child < "$work/running"
kill -0 "$parent" && kill -0 "$child"
pkill -9 -x streamforge
both_gone() { ! kill -0 "$parent" && ! kill -0 "$child"; }
wait_for 10 both_gone || fail "yt-dlp went on after the crash"

echo "== All fine"
# The page of the run shows this to everybody, the log only to who is signed in.
echo "::notice::$seen"
