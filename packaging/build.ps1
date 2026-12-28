# Builds the app, then dist\ShareFolder-Setup.exe and its .sha256 with Inno Setup.
$ErrorActionPreference = "Stop"
Set-Location -LiteralPath (Split-Path $PSScriptRoot)

# The first pnpm that runs: a shim left by an old install can stand before a working one.
$pnpm = Get-Command pnpm -All -CommandType Application -ErrorAction SilentlyContinue |
    Where-Object { $_.Extension -in ".exe", ".cmd" } |
    Where-Object { try { cmd /c "`"$($_.Source)`" --version >nul 2>nul"; $LASTEXITCODE -eq 0 } catch { $false } } | Select-Object -First 1
if (-not $pnpm) { throw "No working pnpm found. Install it: winget install pnpm.pnpm" }
# Tauri calls pnpm by its name.
$env:Path = "$(Split-Path $pnpm.Source);$env:Path"
$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup not found. Install it: winget install JRSoftware.InnoSetup" }

& $pnpm.Source install --frozen-lockfile
if ($LASTEXITCODE) { throw "pnpm install failed" }
& $pnpm.Source tauri build --no-bundle
if ($LASTEXITCODE) { throw "building the app failed" }
& $iscc /Q packaging\installer.iss
if ($LASTEXITCODE) { throw "Inno Setup failed" }

$setup = "ShareFolder-Setup.exe"
$hash = (Get-FileHash "dist\$setup" -Algorithm SHA256).Hash.ToLower()
Set-Content -Path "dist\$setup.sha256" -Value "$hash *$setup`n" -NoNewline -Encoding ascii
Write-Host "Done: dist\$setup"
