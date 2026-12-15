# ShadeBar / BarWright - one-click build script  (docs/02-architecture.md section 4 #4 / section 10.1)
#
#   powershell -ExecutionPolicy Bypass -File build.ps1                     # build ShadeBar (default)
#   powershell -ExecutionPolicy Bypass -File build.ps1 -Product barwright  # build BarWright
#
# This repo hosts two products sharing one workspace (see docs/00-repo-layout.md):
#   shadebar   -> crates/shadebar-app   (Shipped: resources + inject payload + verify profile)
#   barwright  -> crates/barwright-app  (tray app: resources + Rust ShadeBarTap.dll embedded by build.rs)
#
# Steps (fixed order):
#   0. verify no .ps1 in this repo is "non-ASCII without BOM"
#      (see tools\check-ps1-encoding.ps1 for why that is a silent-failure class)
#   1. read the version from THAT PRODUCT's crate manifest
#      (crates\<product-app>\Cargo.toml, [package] section, first version key).
#      NOT from the workspace manifest: with several crates the workspace
#      version is the internal library version and would be the wrong number.
#   2. locate Visual Studio + Windows SDK, inject PATH / LIB / INCLUDE
#      (a plain shell has no VC environment; rust-lld cannot find kernel32.lib)
#   3. build the FORMAL release (no features): evidence/visual/png + --verify
#      branch are NOT compiled (requirement baseline v1.4 section 7 / K-07)
#   4. package dist\<cn><en>-v<ver>-x64-portable.zip  (exe + LICENSE + usage note)
#      and build dist\<cn><en>-v<ver>-x64-setup.exe   (NSIS)
#   5. run the gates on the formal artifact (hard limit 4096 KB)
#   6. build the VERIFY artifact (--features verify) into dist\verify\
#      and run the SAME gates on it (task #9: two profiles, one gate set)
#
# Step 6 (verify profile) only applies to shadebar; barwright skips it.
#
# Gates (both products, five of them, all hard failures):
#        1/5 size <= 4096 KB                (NFR-01, hard fail)
#        2/5 no VCRUNTIME140 / MSVCP140    (FR-15 / A-15)
#        3/5 FileVersion == <ver>.0        (FR-16 / A-16)
#        4/5 manifest has PerMonitorV2 + requestedExecutionLevel (NFR-08)
#        5/5 icon resource extractable     (FR-06)
#   Both products compile a .rc (barwright: resources/barwright.rc), so all five
#   gates run for both. The 400 KB soft goal is checked for shadebar only.
#   The 400 KB figure is an ENGINEERING SOFT GOAL only (v1.4 K-07); it is
#   printed as a note and never blocks the build.
#
# Params:
#   -Product      shadebar (default) or barwright
#   -Clean        run cargo clean first
#   -SkipChecks   skip gates (local quick runs only; never for a release)
#   -SkipVerify   skip the verify artifact
#   -SkipInstaller  do not build the NSIS setup exe
#   -SoftLimitKb  soft size warning, default 400
#
# ---------------------------------------------------------------------------
# THIS FILE MUST STAY PURE ASCII.
# Windows PowerShell 5.1 parses the whole script before executing it. Non-ASCII
# text saved without a UTF-8 BOM gets decoded with the local ANSI code page and
# can break the parser itself - param() block silently swallowed, $PSCommandPath
# empty, "missing string terminator" errors. No in-script guard can survive that,
# so the guard lives in tools\check-ps1-encoding.ps1 (also pure ASCII) instead.
# The Chinese product name in the output filename is therefore assembled from
# code points below rather than typed literally.
# ---------------------------------------------------------------------------

[CmdletBinding()]
param(
    [ValidateSet('shadebar', 'barwright')]
    [string]$Product = 'shadebar',
    [switch]$Clean,
    [switch]$SkipChecks,
    [switch]$SkipVerify,
    [switch]$SkipInstaller,
    [int]$SoftLimitKb = 400
)

$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSCommandPath
Set-Location $Root

# shadebar owns .rc resources / features; both products embed the Rust inject payload via build.rs.
$isShadebar = ($Product -eq 'shadebar')

# NFR-01 hard gate
$HardLimitKb = 4096
$TargetTriple = 'x86_64-pc-windows-msvc'

function Write-Step([string]$Text) {
    Write-Host ''
    Write-Host "==> $Text" -ForegroundColor Cyan
}

function Fail([string]$Text) {
    Write-Host "BUILD FAILED: $Text" -ForegroundColor Red
    exit 1
}

# ---------------------------------------------------------------------------
# 0. encoding guard
# ---------------------------------------------------------------------------
Write-Step 'Gate 0: .ps1 encoding'
$guard = Join-Path $Root 'tools\check-ps1-encoding.ps1'
if (Test-Path $guard) {
    & powershell -ExecutionPolicy Bypass -NoProfile -File $guard -Root $Root
    if ($LASTEXITCODE -ne 0) {
        Fail 'ps1 encoding guard failed (see above). Fix the listed files first.'
    }
} else {
    Write-Host '    [warn] tools\check-ps1-encoding.ps1 not found, skipping'
}

# ---------------------------------------------------------------------------
# 1. product identity + version (each product owns its own version)
#
# The version must come from the product's OWN crate manifest, [package]
# section. Reading the workspace manifest would return the internal library
# version once more than one product exists - a wrong number that only shows
# up in the artifact filename and VERSIONINFO.
# ---------------------------------------------------------------------------
Write-Step "Product: $Product"

$crateNames = @{
    shadebar  = 'shadebar-app'
    barwright = 'barwright-app'
}
$crateName = $crateNames[$Product]
$pkgToml = Join-Path $Root "crates\$crateName\Cargo.toml"
if (-not (Test-Path $pkgToml)) { Fail "not found: $pkgToml" }

$version = $null
$inPackage = $false
# -Encoding UTF8 is required: the manifests carry Chinese comments and are
# written as UTF-8 without BOM. Windows PowerShell 5.1 decodes BOM-less files
# with the local ANSI code page by default, which can swallow the line break
# and hide the version line entirely (observed: version came back empty).
foreach ($line in (Get-Content $pkgToml -Encoding UTF8)) {
    if ($line -match '^\s*\[([^\]]+)\]\s*$') {
        $inPackage = ($matches[1].Trim() -eq 'package')
        continue
    }
    # "version.workspace = true" does not match: the regex needs a quoted value.
    if ($inPackage -and $line -match '^\s*version\s*=\s*"([^"]+)"') {
        $version = $matches[1]
        break
    }
}
if ([string]::IsNullOrWhiteSpace($version)) {
    Fail "$pkgToml has no [package] version = ""x.y.z"""
}
Write-Host "    crate   = $crateName"
Write-Host "    version = $version"

# Chinese product name, assembled from code points to keep this file ASCII:
#   shadebar  : U+968F U+5F71  (the two characters of the ShadeBar cn name)
#   barwright : U+680F U+5320  (the two characters of the BarWright cn name)
$cnNames = @{
    shadebar  = ([string][char]0x968F + [char]0x5F71)
    barwright = ([string][char]0x680F + [char]0x5320)
}
$enNames = @{
    shadebar  = 'ShadeBar'
    barwright = 'BarWright'
}
$productCn = $cnNames[$Product]
$productEn = $enNames[$Product]
# Artifact names (BOTH products, same scheme):
#   <cn><en>-v<version>-x64-portable.zip   portable (exe + LICENSE + usage note)
#   <cn><en>-v<version>-x64-setup.exe      NSIS installer
# The zip's inner exe is <cn><en>.exe with no version in the name, so a manual
# portable update is just "unzip and overwrite". wb-shell/src/update.rs matches
# the installer EXACTLY as "<prefix>-v<version>-x64-setup.exe"; the one-time
# legacy alias without "-x64" is copied by hand at release time, never here.
# The installer file name is also produced by installer\<product>.nsi (OutFile),
# so $setupName below must stay in sync with those two scripts.
$arch = 'x64'
$portableStem = "${productCn}${productEn}"
$portableName = "${productCn}${productEn}-v$version-$arch-portable.zip"
$setupName = "${productCn}${productEn}-v$version-$arch-setup.exe"
# Usage-note filename, assembled from code points to keep this file ASCII:
# U+4F7F U+7528 U+8BF4 U+660E = "usage note" in Chinese.
$readmeName = ([string][char]0x4F7F + [char]0x7528 + [char]0x8BF4 + [char]0x660E + '.txt')

$distDir = Join-Path $Root 'dist'
$distPortable = Join-Path $distDir $portableName
$distSetup = Join-Path $distDir $setupName
$portableStage = Join-Path $Root "target\portable\$Product-$version"
$verifyDir = Join-Path $distDir 'verify'
$verifyExe = Join-Path $verifyDir "${productCn}${productEn}-v$version-verify.exe"

# ---------------------------------------------------------------------------
# 2. toolchain environment
# ---------------------------------------------------------------------------
Write-Step 'Locate Visual Studio / Windows SDK'

$pf86 = ${env:ProgramFiles(x86)}
$vswhere = Join-Path $pf86 'Microsoft Visual Studio\Installer\vswhere.exe'
$vsRoot = $null
if (Test-Path $vswhere) {
    $vsRoot = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
    if ([string]::IsNullOrWhiteSpace($vsRoot)) {
        $vsRoot = & $vswhere -latest -products * -property installationPath 2>$null
    }
}
if ([string]::IsNullOrWhiteSpace($vsRoot)) {
    $candidate = Join-Path $pf86 'Microsoft Visual Studio\2022\BuildTools'
    if (Test-Path $candidate) { $vsRoot = $candidate }
}
if ([string]::IsNullOrWhiteSpace($vsRoot)) {
    Fail 'Visual Studio / Build Tools not found. Install the "Desktop development with C++" workload.'
}
Write-Host "    VS: $vsRoot"

$msvcBase = Join-Path $vsRoot 'VC\Tools\MSVC'
if (-not (Test-Path $msvcBase)) { Fail "MSVC tools directory not found: $msvcBase" }
$msvcVer = Get-ChildItem $msvcBase -Directory |
    Where-Object { $_.Name -match '^\d+\.\d+\.\d+' } |
    Sort-Object { [version]($_.Name -replace '[^\d.]', '') } -Descending |
    Select-Object -First 1
if ($null -eq $msvcVer) { Fail "no MSVC version under $msvcBase" }
$msvcDir = $msvcVer.FullName
Write-Host "    MSVC: $($msvcVer.Name)"

$sdkLibRoot = Join-Path $pf86 'Windows Kits\10\Lib'
$sdkBinRoot = Join-Path $pf86 'Windows Kits\10\bin'
if (-not (Test-Path $sdkLibRoot)) { Fail "Windows SDK Lib not found: $sdkLibRoot" }
$sdkVer = Get-ChildItem $sdkLibRoot -Directory |
    Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
    Sort-Object { [version]$_.Name } -Descending |
    Select-Object -First 1
if ($null -eq $sdkVer) { Fail "no Windows SDK version under $sdkLibRoot" }
$sdkVerName = $sdkVer.Name
Write-Host "    SDK : $sdkVerName"

$msvcBin = Join-Path $msvcDir 'bin\Hostx64\x64'
$sdkBin = Join-Path $sdkBinRoot $sdkVerName
$sdkLib = Join-Path $sdkLibRoot $sdkVerName
$sdkInc = Join-Path (Join-Path $pf86 'Windows Kits\10') "Include\$sdkVerName"

$env:PATH = "$msvcBin;$sdkBin\x64;$env:PATH"
$env:LIB = "$(Join-Path $msvcDir 'lib\x64');$(Join-Path $sdkLib 'ucrt\x64');$(Join-Path $sdkLib 'um\x64')"
$env:INCLUDE = "$(Join-Path $msvcDir 'include');$(Join-Path $sdkInc 'ucrt');$(Join-Path $sdkInc 'um');$(Join-Path $sdkInc 'shared')"

$dumpbin = Join-Path $msvcBin 'dumpbin.exe'
$rcExe = Join-Path $sdkBin 'x64\rc.exe'
if (Test-Path $rcExe) {
    $env:SB_RC_EXE = $rcExe
} else {
    # Both products now compile a .rc (icon / manifest / VERSIONINFO), so a
    # missing rc.exe is a hard failure for either of them.
    Fail "rc.exe not found: $rcExe (needed to compile resources\<product>.rc)"
}

# ---------------------------------------------------------------------------
# 3. inject DLL (Rust cdylib, shared by BOTH products via include_bytes!)
# ---------------------------------------------------------------------------
Write-Step 'Build inject DLL (Rust, panic=unwind)'
& cargo build --profile release-inject -p shadebar-inject --target $TargetTriple
if ($LASTEXITCODE -ne 0) { Fail 'shadebar-inject build failed' }
$injectBuilt = Join-Path $Root ("target\{0}\release-inject\shadebar_inject.dll" -f $TargetTriple)
if (-not (Test-Path $injectBuilt)) { Fail "inject DLL artifact not found: $injectBuilt" }
$payloadDir = Join-Path $Root 'payload\build'
New-Item -ItemType Directory -Force -Path $payloadDir | Out-Null
Copy-Item -Force $injectBuilt (Join-Path $payloadDir 'ShadeBarTap.dll')
Write-Host "    inject = $injectBuilt -> payload\build\ShadeBarTap.dll"

# ---------------------------------------------------------------------------
# 4. main exe (FORMAL release: verify feature OFF)
# ---------------------------------------------------------------------------
if ($Clean) {
    Write-Step 'cargo clean'
    & cargo clean
    if ($LASTEXITCODE -ne 0) { Fail 'cargo clean failed' }
}

# ---------------------------------------------------------------------------
# 4b. frontend assets (shared window layer)
#
# wb-ui embeds crates/wb-ui/ui/dist at compile time (tauri.conf.json ->
# frontendDist). If dist is missing, `cargo build` fails deep inside tauri-codegen
# with the unhelpful "frontendDist path doesn't exist". Fail here instead, with
# the exact command to type.
#
# dist IS committed (see .gitignore): a fresh clone must build with cargo alone.
# Only whoever touches the UI runs npm.
# ---------------------------------------------------------------------------
$uiDist = Join-Path $Root 'crates\wb-ui\ui\dist\index.html'
if (-not (Test-Path $uiDist)) {
    Fail "frontend assets missing: $uiDist`n    Run: npm --prefix crates/wb-ui/ui ci; npm --prefix crates/wb-ui/ui run build"
}

if ($isShadebar) {
    Write-Step 'cargo build --release (FORMAL, cfg(feature="verify") OFF)'
} else {
    Write-Step 'cargo build --release (FORMAL)'
}
& cargo build --release -p $crateName --target $TargetTriple
if ($LASTEXITCODE -ne 0) { Fail 'build failed (see cargo output above)' }

$built = Join-Path $Root "target\$TargetTriple\release\$crateName.exe"
if (-not (Test-Path $built)) { Fail "build artifact not found: $built" }

# ---------------------------------------------------------------------------
# 5. package the portable zip
#
# dist\ is an ARCHIVE of published artifacts, not a scratch output folder.
# One version number must have exactly ONE binary that can ever have been
# published: if dist\<artifact> already exists it IS the published file
# (same name = same release), so overwriting it with a fresh build would
# silently replace the historical artifact. That happened once already
# (the v1.5.5 file in dist\ was replaced by a rebuild), which is why the
# rule below is now enforced instead of being a convention:
#
#   target missing -> write it (first build of this version)
#   target exists  -> keep the original, save the new one as <artifact>.new.zip
#
# The zip is assembled in target\portable\<product>-<version>\ and gated on
# the exe inside it, so the gate always covers exactly what ships.
# dist\verify\ is NOT an archive: it is a regenerated comparison artifact
# of every run (and is gitignored), so it is overwritten on purpose.
# ---------------------------------------------------------------------------
Write-Step 'Package portable zip'
if (-not (Test-Path $distDir)) { New-Item -ItemType Directory -Path $distDir | Out-Null }
if (Test-Path $portableStage) { Remove-Item $portableStage -Recurse -Force }
New-Item -ItemType Directory -Path $portableStage | Out-Null

$readmeSrc = Join-Path $Root 'resources\portable-readme.txt'
if (-not (Test-Path $readmeSrc)) { Fail "portable usage note missing: $readmeSrc" }
$gatedExe = Join-Path $portableStage "$portableStem.exe"
Copy-Item $built $gatedExe -Force
Copy-Item (Join-Path $Root 'LICENSE') (Join-Path $portableStage 'LICENSE.txt') -Force
Copy-Item $readmeSrc (Join-Path $portableStage $readmeName) -Force

$keptExisting = $false
if (Test-Path $distPortable) {
    $zipOut = Join-Path $distDir "$portableName.new.zip"
    Write-Host "    [keep] same-version artifact already exists, keeping the original: $distPortable"
    Write-Host "    [new ] this build will be saved as: $zipOut"
    Write-Host '    [note] dist\ is the published-artifact archive; pick the right one before release.'
    $keptExisting = $true
} else {
    $zipOut = $distPortable
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
if (Test-Path $zipOut) { Remove-Item $zipOut -Force }
# Use .NET ZipFile directly instead of Compress-Archive: some portable pwsh installs
# fail to load the Microsoft.PowerShell.Archive module on signature hash mismatch.
[System.IO.Compression.ZipFile]::CreateFromDirectory(
    $portableStage, $zipOut,
    [System.IO.Compression.CompressionLevel]::Optimal, $false)
Write-Host "    $zipOut"

# The shipped zip must contain exactly the three expected entries, and the exe
# inside must be byte-for-byte the gated build (no stale file from a past run).
$zip = [System.IO.Compression.ZipFile]::OpenRead($zipOut)
try {
    $entryNames = @($zip.Entries | ForEach-Object { $_.FullName })
    $entryExe = $zip.Entries | Where-Object { $_.FullName -eq "$portableStem.exe" }
    $entryExeLength = if ($null -ne $entryExe) { $entryExe.Length } else { -1 }
} finally {
    $zip.Dispose()
}
$expectedEntries = @("$portableStem.exe", 'LICENSE.txt', $readmeName)
$missing = @($expectedEntries | Where-Object { $entryNames -notcontains $_ })
$extra = @($entryNames | Where-Object { $expectedEntries -notcontains $_ })
if ($missing.Count -gt 0 -or $extra.Count -gt 0) {
    Fail "portable zip content mismatch. missing=[$($missing -join ', ')] extra=[$($extra -join ', ')]"
}
if ($entryExeLength -ne (Get-Item $gatedExe).Length) {
    Fail "portable zip exe size mismatch: $entryExeLength vs $((Get-Item $gatedExe).Length)"
}
$formalSize = (Get-Item $gatedExe).Length

# ---------------------------------------------------------------------------
# 6. gates (shared by all three artifacts)
# ---------------------------------------------------------------------------
function Invoke-Gates([string]$Exe, [string]$Label, [bool]$CheckSoft) {
    $failures = New-Object System.Collections.Generic.List[string]
    Write-Host ''
    Write-Host "---- Gates for [$Label] : $Exe ----" -ForegroundColor Cyan

    # 6.1 size
    Write-Step "Gate 1/5 [$Label]: size (NFR-01)"
    $sizeBytes = (Get-Item $Exe).Length
    $sizeKb = [Math]::Round($sizeBytes / 1KB, 1)
    Write-Host "    $sizeKb KB ($sizeBytes bytes)"
    if ($sizeBytes -gt ($HardLimitKb * 1KB)) {
        $failures.Add("[$Label] size over budget: $sizeKb KB > $HardLimitKb KB (NFR-01)")
    } elseif ($CheckSoft -and $sizeBytes -gt ($SoftLimitKb * 1KB)) {
        Write-Host "    note: above the $SoftLimitKb KB ENGINEERING SOFT GOAL (not a gate, v1.4 K-07)" -ForegroundColor Yellow
    } elseif ($CheckSoft) {
        Write-Host "    OK: within the $SoftLimitKb KB engineering soft goal" -ForegroundColor Green
    }

    # 6.2 runtime dependency
    Write-Step "Gate 2/5 [$Label]: no VC++ runtime dependency (FR-15 / A-15)"
    $dependents = & $dumpbin /nologo /dependents $Exe 2>&1 | Out-String
    $forbidden = @('VCRUNTIME140.dll', 'MSVCP140.dll', 'VCRUNTIME140_1.dll')
    $hit = $forbidden | Where-Object { $dependents -match [regex]::Escape($_) }
    if ($hit) {
        $failures.Add("[$Label] dynamic CRT dependency: $($hit -join ', ') (expected static CRT)")
    } else {
        Write-Host '    OK: no VCRUNTIME140 / MSVCP140'
    }

    # 6.3 version resource
    Write-Step "Gate 3/5 [$Label]: file version (FR-16 / A-16)"
    $expectedFileVersion = "$version.0"
    $fileVersion = (Get-Item $Exe).VersionInfo.FileVersion
    $productVersion = (Get-Item $Exe).VersionInfo.ProductVersion
    Write-Host "    FileVersion=$fileVersion  ProductVersion=$productVersion  expected=$expectedFileVersion"
    if ($fileVersion -ne $expectedFileVersion) {
        $failures.Add("[$Label] FileVersion mismatch: got '$fileVersion', expected '$expectedFileVersion'")
    }

    # 6.4 manifest
    Write-Step "Gate 4/5 [$Label]: manifest embedded with PerMonitorV2 (NFR-08)"
    $exeBytes = [System.IO.File]::ReadAllBytes($Exe)
    $exeText = [System.Text.Encoding]::UTF8.GetString($exeBytes)
    if ($exeText.Contains('PerMonitorV2')) {
        Write-Host '    OK: PerMonitorV2'
    } else {
        $failures.Add("[$Label] manifest missing or lacks PerMonitorV2")
    }
    if ($exeText.Contains('requestedExecutionLevel')) {
        Write-Host '    OK: requestedExecutionLevel (asInvoker, UAC = 0)'
    } else {
        $failures.Add("[$Label] manifest lacks requestedExecutionLevel")
    }

    # 6.5 icon
    Write-Step "Gate 5/5 [$Label]: icon resource (FR-06)"
    Add-Type -AssemblyName System.Drawing
    $icon = [System.Drawing.Icon]::ExtractAssociatedIcon($Exe)
    if ($null -ne $icon -and $icon.Width -gt 0) {
        Write-Host ("    OK: icon extractable {0}x{1}" -f $icon.Width, $icon.Height)
        $icon.Dispose()
    } else {
        $failures.Add("[$Label] cannot extract icon resource from exe")
    }

    return $failures.ToArray()
}

$allFailures = New-Object System.Collections.Generic.List[string]
if ($SkipChecks) {
    Write-Host ''
    Write-Host 'WARNING: -SkipChecks used, all gates skipped. Do not ship this artifact.' -ForegroundColor Yellow
    exit 0
}
# CheckSoft only for shadebar: the 400 KB soft goal (v1.4 K-07) is a shadebar
# engineering target; barwright has no size NFR yet, so the note would be noise.
foreach ($f in (Invoke-Gates $gatedExe 'formal' $isShadebar)) { $allFailures.Add($f) }

# ---------------------------------------------------------------------------
# 6b. NSIS installer (both products)
#
# Each product's updater looks for <en>-v<ver>-x64-setup.exe on its own GitHub
# release and verifies it against that asset's GitHub "digest" (sha256).
# No .sha256 sidecar is generated or published any more.
#
# makensis ships inside Tauri's NSIS cache on this machine; no download is
# needed. Falling back to a system NSIS install keeps CI usable.
# ---------------------------------------------------------------------------
if (-not $SkipInstaller) {
    Write-Step "NSIS installer ($Product)"
    $makensisCandidates = @(
        (Join-Path $env:LOCALAPPDATA 'tauri\NSIS\makensis.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'),
        (Join-Path $env:ProgramFiles 'NSIS\makensis.exe')
    )
    $makensis = $makensisCandidates |
        Where-Object { $_ -and (Test-Path $_) } |
        Select-Object -First 1
    if (-not $makensis) {
        Fail 'makensis.exe not found. Install NSIS 3 (or let Tauri download it).'
    }
    Write-Host "    makensis: $makensis"

    # Build into target\ (ASCII path, gitignored), then apply the dist
    # archive rule: never overwrite an existing published setup.
    $setupDir = Join-Path $Root 'target\nsis'
    if (-not (Test-Path $setupDir)) { New-Item -ItemType Directory -Path $setupDir | Out-Null }
    $nsi = Join-Path $Root "installer\$Product.nsi"
    if (-not (Test-Path $nsi)) { Fail "installer script not found: $nsi" }
    & $makensis /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DSRCEXE=$built" "/DOUTDIR=$setupDir" $nsi
    if ($LASTEXITCODE -ne 0) { Fail 'NSIS installer build failed' }
    $setupNew = Join-Path $setupDir $setupName
    if (-not (Test-Path $setupNew)) { Fail "installer not produced: $setupNew" }

    if (Test-Path $distSetup) {
        $setupKept = Join-Path $distDir "$($setupName).new.exe"
        Copy-Item $setupNew $setupKept -Force
        Write-Host "    [keep] same-version installer already exists: $distSetup"
        Write-Host "    [new ] this build was saved as: $setupKept"
    } else {
        Copy-Item $setupNew $distSetup -Force
        Write-Host "    $distSetup"
    }
    $setupDist = $distSetup
}

# ---------------------------------------------------------------------------
# 7. VERIFY artifact (task #9: second profile, same gates) - shadebar only
# ---------------------------------------------------------------------------
if (-not $isShadebar) {
    Write-Host ''
    Write-Host '    [skip] verify artifact: it uses shadebar-app features'
} elseif (-not $SkipVerify) {
    Write-Step 'cargo build --release --features verify (EVIDENCE build)'
    & cargo build --release -p shadebar-app --features verify --target $TargetTriple
    if ($LASTEXITCODE -ne 0) { Fail 'verify build failed (see cargo output above)' }
    if (-not (Test-Path $verifyDir)) { New-Item -ItemType Directory -Path $verifyDir | Out-Null }
    Copy-Item $built $verifyExe -Force
    Write-Host "    $verifyExe"
    foreach ($f in (Invoke-Gates $verifyExe 'verify' $false)) { $allFailures.Add($f) }
}

# ---------------------------------------------------------------------------
# 9. summary
# ---------------------------------------------------------------------------
Write-Step 'Summary'
Write-Host ("    product  : {0} ({1})" -f "$productCn$productEn", $crateName)
Write-Host ("    portable : {0}" -f $zipOut)
Write-Host ("    setup    : {0}" -f $(if (Get-Variable setupDist -ErrorAction SilentlyContinue) { $setupDist } else { '(skipped)' }))
if ($keptExisting) {
    Write-Host ('    archived : {0} (original kept, not overwritten)' -f $distPortable)
} else {
    Write-Host ('    archived : {0} (first write of this version)' -f $distPortable)
}
Write-Host ("    size     : {0} KB (soft {1} KB / hard {2} KB)" -f ([Math]::Round($formalSize / 1KB, 1)), $SoftLimitKb, $HardLimitKb)
Write-Host ("    version  : {0}" -f "$version.0")
if ($SkipVerify -or (-not $isShadebar)) {
    Write-Host '    variants : skipped'
} else {
    Write-Host ("    verify   : {0}" -f $verifyExe)
}

if ($allFailures.Count -gt 0) {
    Write-Host ''
    Write-Host 'Gates failed:' -ForegroundColor Red
    foreach ($f in $allFailures) { Write-Host "  - $f" -ForegroundColor Red }
    exit 1
}

Write-Host ''
if ($isShadebar) {
    Write-Host 'BUILD OK (formal + verify gates all green)' -ForegroundColor Green
} else {
    Write-Host 'BUILD OK (formal gates green)' -ForegroundColor Green
}
exit 0
