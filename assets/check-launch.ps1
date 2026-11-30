param(
    [switch]$Quick,
    [string]$Exe = "",
    [int]$Timeout = 30
)

$ErrorActionPreference = 'Continue'
$root = $PSScriptRoot
if (-not $Exe) { $Exe = Join-Path $root 'bin\ferromix.exe' }

$logDir = Join-Path $env:LOCALAPPDATA 'FerroMix\logs'
New-Item -ItemType Directory -Force -Path $logDir | Out-Null
$stamp = Get-Date -Format 'yyyy-MM-dd_HH-mm-ss'
$log = Join-Path $logDir "launch-$stamp.log"
$appOut = Join-Path $logDir "launch-$stamp.stdout.tmp"
$appErr = Join-Path $logDir "launch-$stamp.stderr.tmp"

function Say([string]$s) {
    Add-Content -Path $log -Value $s -Encoding UTF8
    Write-Host $s
}
function Section([string]$s) { Say ""; Say "=== $s ===" }
function Check([string]$name, [bool]$ok, [string]$hint = "") {
    if ($ok) { Say "  [ok]  $name" } elseif ($hint) { Say "  [--]  $name  ($hint)" } else { Say "  [--]  $name" }
}

Section "FerroMix — проверка запуска / Startprüfung  $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')"
if (-not (Test-Path $Exe)) {
    Say "ОШИБКА / FEHLER: не найден $Exe"
    exit 1
}
$item = Get-Item $Exe
Say "Файл:       $Exe"
Say "Изменён:    $($item.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss'))  ($([math]::Round($item.Length / 1MB, 1)) MB)"
if ($item.VersionInfo.ProductVersion) { Say "Версия:     $($item.VersionInfo.ProductVersion)" }

Section "Система / System"
try {
    $os = Get-CimInstance Win32_OperatingSystem
    Say "ОС:         $($os.Caption) $($os.Version) ($($os.OSArchitecture))"
    Say "Память:     $([math]::Round($os.TotalVisibleMemorySize / 1MB, 1)) GB всего, $([math]::Round($os.FreePhysicalMemory / 1MB, 1)) GB свободно"
    foreach ($g in Get-CimInstance Win32_VideoController) {
        Say "GPU:        $($g.Name)  драйвер $($g.DriverVersion)"
    }
} catch {
    Say "Сведения о системе недоступны: $_"
}

Section "Файлы программы / Programmdateien"
$plugins = Join-Path $root 'lib\gstreamer-1.0'
Check "bin\*.dll: $((Get-ChildItem (Join-Path $root 'bin') -Filter *.dll -ErrorAction SilentlyContinue).Count)" (Test-Path (Join-Path $root 'bin\gstreamer-1.0-0.dll'))
Check "lib\gstreamer-1.0: $((Get-ChildItem $plugins -Filter *.dll -ErrorAction SilentlyContinue).Count) плагинов" (Test-Path $plugins)
foreach ($p in @('gstcoreelements', 'gstplayback', 'gstvideotestsrc', 'gstvideoconvertscale', 'gstapp', 'gstaudioconvert',
                 'gstisomp4', 'gstmatroska', 'gstflv', 'gstmpegtsmux', 'gstx264', 'gstlibav', 'gstrtmp2', 'gstsrt',
                 'gstd3d11', 'gstwasapi', 'gstmediafoundation')) {
    Check $p (Test-Path (Join-Path $plugins "$p.dll"))
}
Check "gst-plugin-scanner" (Test-Path (Join-Path $root 'libexec\gstreamer-1.0\gst-plugin-scanner.exe'))

Section "Презентации / Präsentationen"
$pdftoppm = Join-Path $root 'poppler\bin\pdftoppm.exe'
Check "Poppler pdftoppm (PDF)" (Test-Path $pdftoppm) "PDF-презентации работать не будут"
$pf = @($env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:LOCALAPPDATA) | Where-Object { $_ }
$ppt = Test-Path 'Registry::HKEY_CLASSES_ROOT\PowerPoint.Application\CLSID'
Check "Microsoft PowerPoint (PowerPoint)" $ppt "тогда нужен LibreOffice"
$office = $pf | ForEach-Object { Join-Path $_ 'LibreOffice\program\soffice.exe' } | Where-Object { Test-Path $_ } | Select-Object -First 1
Check "LibreOffice (PowerPoint/ODP): $office" ([bool]$office) "необязательно / optional"
$browsers = foreach ($b in $pf) {
    Join-Path $b 'Microsoft\Edge\Application\msedge.exe'
    Join-Path $b 'Google\Chrome\Application\chrome.exe'
    Join-Path $b 'Mozilla Firefox\firefox.exe'
}
$browser = $browsers | Where-Object { Test-Path $_ } | Select-Object -First 1
Check "Браузер для сайтов: $browser" ([bool]$browser)

Section "Настройки / Einstellungen"
$cfg = Join-Path $env:APPDATA 'ferromix\settings.json'
if (Test-Path $cfg) {
    Say $cfg
    $text = Get-Content $cfg -Raw -Encoding UTF8
    Say ([regex]::Replace($text, '("key"\s*:\s*")[^"]+"', '$1***"'))
} else {
    Say "$cfg — нет (будут настройки по умолчанию)"
}

Section "Запуск / Start"
if (-not $env:GST_DEBUG) { $env:GST_DEBUG = '2' }
$env:RUST_BACKTRACE = '1'
Say "GST_DEBUG=$($env:GST_DEBUG) RUST_BACKTRACE=1"
$start = Get-Date
$proc = Start-Process -FilePath $Exe -WorkingDirectory (Split-Path $Exe) -RedirectStandardOutput $appOut -RedirectStandardError $appErr -PassThru
Say "PID $($proc.Id)"

$status = 'FAIL'
$deadline = (Get-Date).AddSeconds($Timeout)
while ((Get-Date) -lt $deadline) {
    if ($proc.HasExited) { break }
    $err = Get-Content $appErr -Raw -ErrorAction SilentlyContinue
    $m = [regex]::Match([string]$err, 'localhost:(\d+)')
    if ($m.Success) {
        $port = $m.Groups[1].Value
        try {
            $r = Invoke-WebRequest -UseBasicParsing -TimeoutSec 3 -Uri "http://localhost:$port/api/json"
            if ($r.Content -match '"inputs"') {
                $status = 'OK'
                Say "Веб-API отвечает на порту $port"
                Say "Состояние: $($r.Content)"
                break
            }
        } catch {}
    }
    Start-Sleep -Milliseconds 500
}

$secs = [int]((Get-Date) - $start).TotalSeconds
if ($status -eq 'OK') {
    Say "РЕЗУЛЬТАТ / ERGEBNIS: OK — FerroMix запущен за $secs с"
} elseif (-not $proc.HasExited) {
    $status = 'RUNNING'
    Say "РЕЗУЛЬТАТ / ERGEBNIS: процесс работает, но веб-API не ответил за $Timeout с (API выключен в настройках или порт занят)"
} else {
    Say "РЕЗУЛЬТАТ / ERGEBNIS: FAIL — процесс завершился при запуске"
}

if ($Quick -and -not $proc.HasExited) {
    Say "Режим -Quick: закрываю FerroMix"
    $null = $proc.CloseMainWindow()
    if (-not $proc.WaitForExit(10000)) { Stop-Process -Id $proc.Id -Force }
} elseif (-not $proc.HasExited) {
    Say "FerroMix работает. Закройте окно программы — журнал допишется автоматически."
}
$proc.WaitForExit()

Section "Завершение / Beendet"
$code = $proc.ExitCode
Say "Код выхода: $code  (время работы $([int]((Get-Date) - $start).TotalSeconds) с)"
if ($code -lt 0 -or $code -gt 255) {
    Say ("Аварийное завершение, код 0x{0:X8}" -f $code)
}

Section "Вывод программы / Programmausgabe"
foreach ($f in @($appErr, $appOut)) {
    if (Test-Path $f) {
        $c = Get-Content $f -Raw -Encoding UTF8
        if ($c) {
            Add-Content -Path $log -Value $c -Encoding UTF8
            ($c -split "`n" | Select-Object -Last 25) -join "`n" | Write-Host
        }
        Remove-Item $f -ErrorAction SilentlyContinue
    }
}

Write-Host ""
Write-Host "Журнал / Protokoll: $log"
if ($status -eq 'FAIL') { exit 1 }
exit 0
