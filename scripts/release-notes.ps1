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
**Inštalácia:** stiahni ``YouTubeDownloader-$Version-setup.exe`` a spusti ho. Potrebuje 64-bitový Windows 10 alebo 11.
Inštalátor nie je digitálne podpísaný, preto Windows pri prvom spustení upozorní: klikni na „Ďalšie informácie“
a „Aj tak spustiť“. Ďalšie verzie ti už ponúkne appka sama.
"@
[pscustomobject]@{ Text = $found.Groups[2].Value.Trim() + "`n" + $foot; Trial = $found.Groups[1].Value -match 'skúšobná' }
