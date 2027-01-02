# The section of one version in CHANGELOG.md, as the notes of its release on GitHub.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Version, [string]$Changelog = (Join-Path $PSScriptRoot '../CHANGELOG.md'))
$ErrorActionPreference = 'Stop'
$text = Get-Content -LiteralPath $Changelog -Raw -Encoding UTF8
$found = [regex]::Match($text, "(?ms)^## \[$([regex]::Escape($Version))\]([^\r\n]*)\r?\n(.*?)(?=^## \[|\z)")
if (-not $found.Success -or -not $found.Groups[2].Value.Trim()) { throw "CHANGELOG.md has no section [$Version]" }
# The app shows only what stands before the line of dashes.
$foot = @"

---
**Windows:** stiahni ``YouTubeDownloader-$Version-setup.exe`` a spusti ho. Potrebuje 64-bitový Windows 10 alebo 11.
Inštalátor nie je digitálne podpísaný, preto Windows pri prvom spustení upozorní: klikni na „Ďalšie informácie“
a „Aj tak spustiť“.

**Mac:** stiahni ``YouTubeDownloader-$Version-macos-arm64.dmg``, otvor ho a presuň appku do priečinka Aplikácie.
Potrebuje procesor Apple (M1 a novší) a macOS 13.3 alebo novší. Appku neschválil Apple, preto ju macOS prvýkrát neotvorí:
zavri varovanie a v Nastaveniach systému > Súkromie a bezpečnosť daj „Napriek tomu otvoriť“.

Ďalšie verzie ti už ponúkne appka sama.
"@
[pscustomobject]@{ Text = $found.Groups[2].Value.Trim() + "`n" + $foot; Trial = $found.Groups[1].Value -match 'skúšobná' }
