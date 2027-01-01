# Downloads yt-dlp, Deno and FFmpeg for the app and checks each against the checksum its
# publisher gives. Runs in Windows PowerShell and in PowerShell 7, on a Mac too. The tools
# of the other system can be prepared with -Platform, only not tried.
[CmdletBinding()]
param(
    [string]$TargetDirectory = (Join-Path $PSScriptRoot '../src-tauri/resources/tools'),
    [ValidateSet('windows', 'macos')][string]$Platform = $(if ($IsMacOS) { 'macos' } else { 'windows' }),
    [switch]$SkipFfmpeg
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$target = [System.IO.Path]::GetFullPath($TargetDirectory)
$mac = $Platform -eq 'macos'
$exe = if ($mac) { '' } else { '.exe' }
$isThisSystem = $mac -eq [bool]$IsMacOS
# A fixed version with its sums, so a changed file is noticed even if its server was broken
# into. For a newer one take the number and both .sha256 files from ffmpeg.martin-riedl.de.
$macFfmpegBuild = '1795207104_9.1'
$macFfmpeg = @{
    ffmpeg = '1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1'
    ffprobe = '6ef2df5f575042923a28537ab37adf936f28bf3e7b85de23a1447ed447ec1dbd'
}
$tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("streamforge-tools-" + [guid]::NewGuid().ToString('N'))

function Get-GitHubLatestRelease([string]$Repository) {
    $headers = @{ 'User-Agent' = 'StreamForge-build' }
    # Build machines share their addresses, and GitHub answers only 60 anonymous questions an hour.
    if ($env:GITHUB_TOKEN) { $headers.Authorization = "Bearer $env:GITHUB_TOKEN" }
    Invoke-RestMethod -Headers $headers -Uri "https://api.github.com/repos/$Repository/releases/latest"
}

function Get-ExpectedHash([string]$ChecksumFile, [string]$FileName) {
    $matching = Get-Content -LiteralPath $ChecksumFile | Where-Object { $_ -match ([regex]::Escape($FileName) + '$') -and $_ -match '(?i)[a-f0-9]{64}' } | Select-Object -First 1
    if (-not $matching) {
        $matching = Get-Content -LiteralPath $ChecksumFile -Raw
    }
    if ($matching -notmatch '(?i)([a-f0-9]{64})') {
        throw "Checksum for $FileName was not found."
    }
    $Matches[1].ToLowerInvariant()
}

function Save-VerifiedFile([string]$Url, [string]$ChecksumUrl, [string]$Destination, [string]$ChecksumName) {
    $checksumFile = "$Destination.sha256"
    Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $Destination
    Invoke-WebRequest -UseBasicParsing -Uri $ChecksumUrl -OutFile $checksumFile
    $expected = Get-ExpectedHash $checksumFile $ChecksumName
    $actual = (Get-FileHash -LiteralPath $Destination -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "SHA-256 mismatch for $ChecksumName. Expected $expected, got $actual."
    }
}

try {
    New-Item -ItemType Directory -Path $target -Force | Out-Null
    New-Item -ItemType Directory -Path $tempRoot -Force | Out-Null

    Write-Host "Downloading official yt-dlp for $Platform..."
    $ytName = if ($mac) { 'yt-dlp_macos' } else { 'yt-dlp.exe' }
    $ytRelease = Get-GitHubLatestRelease 'yt-dlp/yt-dlp'
    $ytAsset = $ytRelease.assets | Where-Object name -eq $ytName | Select-Object -First 1
    $ytChecksums = $ytRelease.assets | Where-Object name -eq 'SHA2-256SUMS' | Select-Object -First 1
    if (-not $ytAsset -or -not $ytChecksums) { throw 'Required yt-dlp release assets were not found.' }
    $ytTemp = Join-Path $tempRoot $ytName
    Save-VerifiedFile $ytAsset.browser_download_url $ytChecksums.browser_download_url $ytTemp $ytName
    Copy-Item -LiteralPath $ytTemp -Destination (Join-Path $target "yt-dlp$exe") -Force

    Write-Host "Downloading official Deno for $Platform..."
    $denoRelease = Get-GitHubLatestRelease 'denoland/deno'
    $denoZipName = if ($mac) { 'deno-aarch64-apple-darwin.zip' } else { 'deno-x86_64-pc-windows-msvc.zip' }
    $denoAsset = $denoRelease.assets | Where-Object name -eq $denoZipName | Select-Object -First 1
    $denoChecksum = $denoRelease.assets | Where-Object name -eq "$denoZipName.sha256sum" | Select-Object -First 1
    if (-not $denoAsset -or -not $denoChecksum) { throw 'Required Deno release assets were not found.' }
    $denoZip = Join-Path $tempRoot $denoZipName
    Save-VerifiedFile $denoAsset.browser_download_url $denoChecksum.browser_download_url $denoZip $denoZipName
    $denoExtract = Join-Path $tempRoot 'deno'
    Expand-Archive -LiteralPath $denoZip -DestinationPath $denoExtract -Force
    Copy-Item -LiteralPath (Join-Path $denoExtract "deno$exe") -Destination (Join-Path $target "deno$exe") -Force

    if ($mac -and -not $SkipFfmpeg) {
        Write-Host 'Downloading the signed FFmpeg build for Apple Silicon...'
        foreach ($name in $macFfmpeg.Keys) {
            $zip = Join-Path $tempRoot "$name.zip"
            Invoke-WebRequest -UseBasicParsing -Uri "https://ffmpeg.martin-riedl.de/download/macos/arm64/$macFfmpegBuild/$name.zip" -OutFile $zip -TimeoutSec 120
            if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant() -ne $macFfmpeg[$name]) { throw "$name SHA-256 mismatch." }
            Expand-Archive -LiteralPath $zip -DestinationPath (Join-Path $tempRoot $name) -Force
            Copy-Item -LiteralPath (Join-Path (Join-Path $tempRoot $name) $name) -Destination (Join-Path $target $name) -Force
        }
        $ffVersion = $macFfmpegBuild.Split('_')[1]
        $licenseTarget = Join-Path $target 'licenses/ffmpeg'
        New-Item -ItemType Directory -Path $licenseTarget -Force | Out-Null
        foreach ($file in 'COPYING.GPLv3', 'LICENSE.md') {
            Invoke-WebRequest -UseBasicParsing -Uri "https://raw.githubusercontent.com/FFmpeg/FFmpeg/n$ffVersion/$file" -OutFile (Join-Path $licenseTarget $file) -TimeoutSec 60
        }
        Set-Content -LiteralPath (Join-Path $licenseTarget 'SOURCE.txt') -Encoding Ascii -Value @(
            "FFmpeg $ffVersion for macOS, licensed under the GPL version 3.",
            'Built and signed by https://ffmpeg.martin-riedl.de with https://git.martin-riedl.de/ffmpeg/build-script',
            "Source: https://github.com/FFmpeg/FFmpeg/tree/n$ffVersion")
    }
    elseif (-not $SkipFfmpeg) {
        Write-Host 'Downloading the verified Gyan FFmpeg essentials build...'
        $ffRelease = Get-GitHubLatestRelease 'GyanD/codexffmpeg'
        $ffAsset = $ffRelease.assets | Where-Object name -match '^ffmpeg-.+-essentials_build\.zip$' | Select-Object -First 1
        if (-not $ffAsset -or $ffAsset.digest -notmatch '^sha256:([a-f0-9]{64})$') { throw 'Verified FFmpeg release asset was not found.' }
        $ffExpectedHash = $Matches[1]
        $ffmpegZip = Join-Path $tempRoot 'ffmpeg-release-essentials.zip'
        Invoke-WebRequest -UseBasicParsing -Uri $ffAsset.browser_download_url -OutFile $ffmpegZip -TimeoutSec 120
        if ((Get-FileHash -LiteralPath $ffmpegZip -Algorithm SHA256).Hash.ToLowerInvariant() -ne $ffExpectedHash) { throw 'FFmpeg SHA-256 mismatch.' }
        $ffmpegExtract = Join-Path $tempRoot 'ffmpeg'
        Expand-Archive -LiteralPath $ffmpegZip -DestinationPath $ffmpegExtract -Force
        $ffmpegExe = Get-ChildItem -LiteralPath $ffmpegExtract -Recurse -File -Filter 'ffmpeg.exe' | Select-Object -First 1
        $ffprobeExe = Get-ChildItem -LiteralPath $ffmpegExtract -Recurse -File -Filter 'ffprobe.exe' | Select-Object -First 1
        if (-not $ffmpegExe -or -not $ffprobeExe) { throw 'FFmpeg archive did not contain ffmpeg.exe and ffprobe.exe.' }
        Copy-Item -LiteralPath $ffmpegExe.FullName -Destination (Join-Path $target 'ffmpeg.exe') -Force
        Copy-Item -LiteralPath $ffprobeExe.FullName -Destination (Join-Path $target 'ffprobe.exe') -Force
        $ffRoot = Split-Path -Parent (Split-Path -Parent $ffmpegExe.FullName)
        $licenseTarget = Join-Path $target 'licenses/ffmpeg'
        New-Item -ItemType Directory -Path $licenseTarget -Force | Out-Null
        Get-ChildItem -LiteralPath $ffRoot -File | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination $licenseTarget -Force }
    }

    $licenses = Join-Path $target 'licenses'
    New-Item -ItemType Directory -Path $licenses -Force | Out-Null
    Invoke-WebRequest -Uri "https://raw.githubusercontent.com/yt-dlp/yt-dlp/$($ytRelease.tag_name)/LICENSE" -OutFile (Join-Path $licenses 'yt-dlp-LICENSE.txt') -TimeoutSec 60
    Invoke-WebRequest -Uri "https://raw.githubusercontent.com/yt-dlp/yt-dlp/$($ytRelease.tag_name)/THIRD_PARTY_LICENSES.txt" -OutFile (Join-Path $licenses 'yt-dlp-THIRD_PARTY_LICENSES.txt') -TimeoutSec 60
    Invoke-WebRequest -Uri "https://raw.githubusercontent.com/denoland/deno/$($denoRelease.tag_name)/LICENSE.md" -OutFile (Join-Path $licenses 'deno-LICENSE.md') -TimeoutSec 60

    Write-Host "Tools prepared in $target"
    if ($mac -and $isThisSystem) {
        Get-ChildItem -LiteralPath $target -File | Where-Object Extension -eq '' | ForEach-Object { chmod 755 $_.FullName }
    }
    if ($isThisSystem) {
        & (Join-Path $target "yt-dlp$exe") --version
        & (Join-Path $target "deno$exe") --version
        if (-not $SkipFfmpeg) {
            try { & (Join-Path $target "ffmpeg$exe") -version | Select-Object -First 1 }
            catch { Write-Warning "FFmpeg was downloaded and verified, but the system refused to launch it: $($_.Exception.Message)" }
        }
    }
}
finally {
    $resolvedTemp = [System.IO.Path]::GetFullPath($tempRoot)
    $systemTemp = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath())
    if ($resolvedTemp.StartsWith($systemTemp, [System.StringComparison]::OrdinalIgnoreCase) -and (Test-Path -LiteralPath $resolvedTemp)) {
        Remove-Item -LiteralPath $resolvedTemp -Recurse -Force
    }
}
