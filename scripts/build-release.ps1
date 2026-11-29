$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root

try {
    $CargoToml = Get-Content (Join-Path $Root "Cargo.toml") -Raw
    if ($CargoToml -match 'version\s*=\s*"([^"]+)"') {
        $Version = $Matches[1]
    } else {
        $Version = "1.0.0"
    }

    Write-Host "[1/4] TypeScript check..." -ForegroundColor Cyan
    npx tsc --noEmit
    if ($LASTEXITCODE -ne 0) { throw "TypeScript check failed" }

    Write-Host "[2/4] Rust workspace test suite..." -ForegroundColor Cyan
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }

    Write-Host "[3/4] Cleaning stale bundle installers & building standalone Windows release (v$Version)..." -ForegroundColor Cyan
    foreach ($Base in @((Join-Path $Root "target\release\bundle"), (Join-Path $Root "src-tauri\target\release\bundle"))) {
        if (Test-Path $Base) {
            Remove-Item -Recurse -Force $Base
        }
    }
    npm run tauri build
    if ($LASTEXITCODE -ne 0) { throw "tauri build failed" }

    Write-Host "[4/4] Packaging versioned artifacts into dist-release/..." -ForegroundColor Cyan
    $DistDir = Join-Path $Root "dist-release"
    if (Test-Path $DistDir) {
        Remove-Item -Recurse -Force $DistDir
    }
    New-Item -ItemType Directory -Path $DistDir | Out-Null

    $ReleaseBases = @(
        (Join-Path $Root "target\release"),
        (Join-Path $Root "src-tauri\target\release")
    )

    $PortableDest = Join-Path $DistDir "ResumeForge-$Version-windows-x64-portable.exe"
    $SetupDest = Join-Path $DistDir "ResumeForge-$Version-windows-x64-setup.exe"

    $FoundPortable = $false
    $FoundSetup = $false

    foreach ($Base in $ReleaseBases) {
        $PortableSrc = Join-Path $Base "resumeforge.exe"
        if (-not $FoundPortable -and (Test-Path $PortableSrc)) {
            Copy-Item -Path $PortableSrc -Destination $PortableDest -Force
            $FoundPortable = $true
        }
        $NsisDir = Join-Path $Base "bundle\nsis"
        if (-not $FoundSetup -and (Test-Path $NsisDir)) {
            $SetupSrc = Get-ChildItem -Path $NsisDir -Filter "*_${Version}_*-setup.exe" |
                Sort-Object LastWriteTime -Descending |
                Select-Object -First 1
            if ($SetupSrc) {
                Copy-Item -Path $SetupSrc.FullName -Destination $SetupDest -Force
                $FoundSetup = $true
            }
        }
    }

    if (-not $FoundPortable) { throw "Could not locate built resumeforge.exe in target/release" }
    if (-not $FoundSetup) { throw "Could not locate NSIS setup installer in target/release/bundle/nsis" }

    $SumLines = @()
    foreach ($Artifact in @($PortableDest, $SetupDest)) {
        $Hash = (Get-FileHash -Path $Artifact -Algorithm SHA256).Hash.ToLowerInvariant()
        $Name = Split-Path -Leaf $Artifact
        $SumLines += "$Hash  $Name"
    }
    $SumsPath = Join-Path $DistDir "SHA256SUMS.txt"
    $SumLines | Set-Content -Path $SumsPath -Encoding ASCII

    Write-Host "`n=== Release Artifacts (v$Version) ===" -ForegroundColor Green
    Write-Host "Portable EXE   : $PortableDest"
    Write-Host "NSIS Setup EXE : $SetupDest"
    Write-Host "Checksums      : $SumsPath"
    Get-Content $SumsPath | ForEach-Object { Write-Host "  $_" }
}
finally {
    Pop-Location
}
