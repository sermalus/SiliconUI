param(
    [string]$Url = "https://github.com/sermalus/SiliconUI/releases/latest/download/gmcl_siliconui_win64.dll",
    [string]$Sha256Url = "https://github.com/sermalus/SiliconUI/releases/latest/download/SHA256SUMS.txt",
    [string]$LocalFile = "",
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
    Write-Error "Папка Garry's Mod не найдена. Укажите путь вручную."
    exit 1
}

$hasX64 = Test-Path (Join-Path $gmod "gmod_win64.exe")
$destDir = Join-Path $gmod "garrysmod\lua\bin"
$destFile = Join-Path $destDir "gmcl_siliconui_win64.dll"

Write-Host "[SiliconUI] Папка Garry's Mod: $gmod" -ForegroundColor Cyan

if (-not $hasX64) {
    Write-Warning "Не найден gmod_win64.exe. Обновите Garry's Mod в Steam (ветка x86-64)."
}

if ($CheckOnly) {
    $state = if (Test-Path $destFile) { "Да" } else { "Нет" }
    Write-Host "[SiliconUI] Проверка завершена. Установлен: $state" -ForegroundColor Green
    exit 0
}

New-Item -ItemType Directory -Force -Path $destDir | Out-Null

if ($LocalFile -and (Test-Path $LocalFile)) {
    Copy-Item -Force $LocalFile $destFile
    Write-Host ""
    Write-Host "[SiliconUI] Готово! Локальный модуль установлен." -ForegroundColor Green
    Write-Host "Можете закрыть это окно. Если Garry's Mod открыт — перезапустите игру." -ForegroundColor Green
    exit 0
}

Write-Host "[SiliconUI] Скачиваю модуль..." -ForegroundColor Cyan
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
            throw "Ошибка контрольной суммы (SHA256). Ожидалось: $expected, получено: $actual"
        }
        Write-Host "[SiliconUI] Файл проверен." -ForegroundColor Green
    }
} catch {
    Write-Warning "Не удалось проверить контрольную сумму: $_"
}

Move-Item -Force $tmp $destFile
Write-Host ""
Write-Host "[SiliconUI] Готово! Всё скачалось и установилось." -ForegroundColor Green
Write-Host "Можете закрыть это окно. Если Garry's Mod открыт — перезапустите игру." -ForegroundColor Green
