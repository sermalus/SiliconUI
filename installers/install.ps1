param(
    [string]$Url = "https://github.com/sermalus/SiliconUI/releases/latest/download/gmcl_siliconui_win64.dll",
    [string]$Sha256Url = "https://github.com/sermalus/SiliconUI/releases/latest/download/SHA256SUMS.txt",
    [string]$AddonUrl = "https://github.com/sermalus/SiliconUI/releases/latest/download/silicon_ui.zip",
    [string]$LocalFile = "",
    [switch]$SkipAddon,
    [switch]$CheckOnly
)

$ErrorActionPreference = "Stop"

function Find-GModPath {
    $candidates = New-Object System.Collections.Generic.List[string]
    $regPaths = @(
        "HKCU:\Software\Valve\Steam",
        "HKLM:\SOFTWARE\WOW6432Node\Valve\Steam",
        "HKLM:\SOFTWARE\Valve\Steam"
    )
    foreach ($rp in $regPaths) {
        $sp = (Get-ItemProperty -Path $rp -ErrorAction SilentlyContinue).SteamPath
        if (-not $sp) { $sp = (Get-ItemProperty -Path $rp -ErrorAction SilentlyContinue).InstallPath }
        if ($sp) {
            $candidates.Add((Join-Path $sp "steamapps\common\GarrysMod"))
            $vdf = Join-Path $sp "steamapps\libraryfolders.vdf"
            if (Test-Path $vdf) {
                $content = Get-Content $vdf -Raw
                foreach ($m in [regex]::Matches($content, '"path"\s+"([^"]+)"')) {
                    $lib = $m.Groups[1].Value -replace '\\\\', '\'
                    $candidates.Add((Join-Path $lib "steamapps\common\GarrysMod"))
                }
            }
        }
    }
    foreach ($drive in @("C", "D", "E", "F")) {
        $candidates.Add("${drive}:\SteamLibrary\steamapps\common\GarrysMod")
        $candidates.Add("${drive}:\Program Files (x86)\Steam\steamapps\common\GarrysMod")
    }
    foreach ($c in $candidates | Select-Object -Unique) {
        if (Test-Path (Join-Path $c "garrysmod")) { return $c }
    }
    return $null
}

$gmod = Find-GModPath
if (-not $gmod) {
    Write-Error "Garry's Mod folder not found. Pass path manually."
    exit 1
}

$hasX64 = Test-Path (Join-Path $gmod "gmod_win64.exe")
$destDir = Join-Path $gmod "garrysmod\lua\bin"
$destFile = Join-Path $destDir "gmcl_siliconui_win64.dll"

Write-Host "[SiliconUI] GMod found: $gmod" -ForegroundColor Cyan
Write-Host "[SiliconUI] x86-64 branch: $hasX64" -ForegroundColor Cyan
Write-Host "[SiliconUI] Target: $destFile" -ForegroundColor Cyan

if (-not $hasX64) {
    Write-Warning "Please switch Garry's Mod to the 'x86-64 - Chromium + 64-bit binaries' beta branch in Steam!"
}

if ($CheckOnly) {
    Write-Host "[SiliconUI] CheckOnly complete. Installed=$((Test-Path $destFile))" -ForegroundColor Green
    exit 0
}

New-Item -ItemType Directory -Force -Path $destDir | Out-Null

if ($LocalFile -and (Test-Path $LocalFile)) {
    Copy-Item -Force $LocalFile $destFile
    Write-Host "[SiliconUI] Installed local module to $destFile" -ForegroundColor Green
    exit 0
}

$tmp = Join-Path $env:TEMP "gmcl_siliconui_win64.dll"
Invoke-WebRequest -Uri $Url -OutFile $tmp -UseBasicParsing

try {
    $sums = Invoke-WebRequest -Uri $Sha256Url -UseBasicParsing | Select-Object -ExpandProperty Content
    $line = ($sums -split "`n") | Where-Object { $_ -match "gmcl_siliconui_win64\.dll" } | Select-Object -First 1
    if ($line) {
        $expected = ($line.Trim() -split "\s+")[0].ToUpper()
        $actual = (Get-FileHash -Path $tmp -Algorithm SHA256).Hash.ToUpper()
        if ($expected -ne $actual) {
            Remove-Item $tmp -Force -ErrorAction SilentlyContinue
            throw "SHA256 mismatch! expected=$expected actual=$actual"
        }
        Write-Host "[SiliconUI] SHA256 verified OK." -ForegroundColor Green
    }
} catch {
    Write-Warning "Could not verify SHA256: $_"
}

Move-Item -Force $tmp $destFile
Write-Host "[SiliconUI] DLL installed successfully!" -ForegroundColor Green

if (-not $SkipAddon) {
    $addonDir = Join-Path $gmod "garrysmod\addons\silicon_ui"
    $zipTmp = Join-Path $env:TEMP ("silicon_ui_" + [guid]::NewGuid().ToString("N").Substring(0, 8) + ".zip")
    $extTmp = Join-Path $env:TEMP ("silicon_ui_ext_" + [guid]::NewGuid().ToString("N").Substring(0, 8))
    try {
        Write-Host "[SiliconUI] Downloading silicon_ui addon (screens, fonts, Lua bridge)..." -ForegroundColor Cyan
        Invoke-WebRequest -Uri $AddonUrl -OutFile $zipTmp -UseBasicParsing
        Expand-Archive -Path $zipTmp -DestinationPath $extTmp -Force
        $srcAddon = Join-Path $extTmp "silicon_ui"
        if (-not (Test-Path (Join-Path $srcAddon "lua\autorun\client\cl_siliconui_bridge.lua"))) {
            throw "silicon_ui.zip is missing expected addon structure"
        }
        if (Test-Path -LiteralPath $addonDir) {
            Remove-Item -LiteralPath $addonDir -Recurse -Force
        }
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $addonDir) | Out-Null
        Move-Item -LiteralPath $srcAddon -Destination $addonDir
        Write-Host "[SiliconUI] Addon installed to $addonDir" -ForegroundColor Green
    } finally {
        Remove-Item -LiteralPath $zipTmp -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $extTmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Write-Host "[SiliconUI] Done! Restart Garry's Mod if it is running." -ForegroundColor Green
