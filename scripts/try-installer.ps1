# Install the app silently, start it, install over it as an update does, and remove it
# again. For a computer without the app, such as the one that builds a release: it refuses
# to run where a copy is installed already.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Setup)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$name = 'YouTube Downloader'
$dir = Join-Path $env:LOCALAPPDATA $name
$exe = Join-Path $dir 'streamforge.exe'
$data = Join-Path $env:LOCALAPPDATA 'sk.mabel.streamforge'
if (Test-Path -LiteralPath $dir) { throw "$name is installed here already ($dir)" }

function Install([string[]]$How) {
    # Not -Wait: that also waits for the app the installer opens again.
    $run = Start-Process -FilePath $Setup -ArgumentList $How -PassThru
    $null = $run.Handle
    if (-not $run.WaitForExit(180000)) { throw 'The installer did not finish in three minutes' }
    if ($run.ExitCode -ne 0) { throw "The installer ended with $($run.ExitCode)" }
    foreach ($file in 'streamforge.exe', 'uninstall.exe', 'THIRD_PARTY_NOTICES.md', 'tools\yt-dlp.exe', 'tools\deno.exe', 'tools\ffmpeg.exe', 'tools\ffprobe.exe') {
        if (-not (Test-Path -LiteralPath (Join-Path $dir $file))) { throw "Missing after the installation: $file" }
    }
}
function Start-AndLook {
    $app = Start-Process -FilePath $exe -PassThru
    Start-Sleep -Seconds 15
    $app.Refresh()
    if ($app.HasExited) { throw "The app ended by itself with $($app.ExitCode)" }
    if ($app.MainWindowTitle -ne $name) { throw "The window is called '$($app.MainWindowTitle)'" }
    $app
}

Install '/S'
$app = Start-AndLook
# Closed like a person closes it.
if (-not $app.CloseMainWindow()) { throw 'The window cannot be closed' }
if (-not $app.WaitForExit(10000)) { throw 'The app stays behind after its window was closed' }
$app = Start-AndLook
$keep = Join-Path $data 'kept-by-an-update.txt'
Set-Content -LiteralPath $keep 'x'
# What the app does: the installer closes it, replaces it and opens it again.
Install '/P', '/R', '/UPDATE'
if (-not $app.WaitForExit(5000)) { throw 'The old app still runs after the update' }
Start-Sleep -Seconds 8
$again = @(Get-Process streamforge -ErrorAction SilentlyContinue)
if ($again.Count -ne 1) { throw "After the update $($again.Count) copies run" }
if (-not (Test-Path -LiteralPath $keep)) { throw 'The update removed the data of the app' }
$again | Stop-Process -Force
Start-Sleep -Seconds 2
$gone = Start-Process -FilePath (Join-Path $dir 'uninstall.exe') -ArgumentList '/S' -PassThru -Wait
if ($gone.ExitCode -ne 0) { throw "The uninstaller ended with $($gone.ExitCode)" }
for ($i = 0; $i -lt 20 -and (Test-Path -LiteralPath $exe); $i++) { Start-Sleep -Seconds 1 }
if (Test-Path -LiteralPath $exe) { throw 'The uninstaller left the app behind' }
if (-not (Test-Path -LiteralPath $keep)) { throw 'The uninstaller removed the data without being asked' }
Remove-Item -LiteralPath $keep
Write-Host 'Installed, started, closed, updated and removed.'
