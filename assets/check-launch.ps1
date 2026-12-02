param(
    [switch]$Quick,
    [string]$Exe = "",
    [int]$Timeout = 30
)

$ErrorActionPreference = 'Continue'
$root = $PSScriptRoot
if (-not $Exe) { $Exe = Join-Path $root 'bin\ferromix.exe' }

$cfg = Join-Path $env:APPDATA 'ferromix\settings.json'
$lang = 'De'
if (Test-Path $cfg) {
    $m = [regex]::Match((Get-Content $cfg -Raw -Encoding UTF8), '"language"\s*:\s*"(De|En|Ru)"')
    if ($m.Success) { $lang = $m.Groups[1].Value }
}
function L([string]$de, [string]$en, [string]$ru) {
    switch ($lang) { 'En' { $en } 'Ru' { $ru } default { $de } }
}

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

Section "FerroMix — $(L 'Startprüfung' 'launch check' 'проверка запуска')  $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')"
if (-not (Test-Path $Exe)) {
    Say "$(L 'FEHLER: nicht gefunden' 'ERROR: not found' 'ОШИБКА: не найден') $Exe"
    exit 1
}
$item = Get-Item $Exe
Say "$(L 'Datei:    ' 'File:     ' 'Файл:     ') $Exe"
Say "$(L 'Geändert: ' 'Modified: ' 'Изменён:  ') $($item.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss'))  ($([math]::Round($item.Length / 1MB, 1)) MB)"
if ($item.VersionInfo.ProductVersion) { Say "$(L 'Version:  ' 'Version:  ' 'Версия:   ') $($item.VersionInfo.ProductVersion)" }

Section (L 'System' 'System' 'Система')
try {
    $os = Get-CimInstance Win32_OperatingSystem
    Say "$(L 'OS:       ' 'OS:       ' 'ОС:       ') $($os.Caption) $($os.Version) ($($os.OSArchitecture))"
    Say "$(L 'Speicher: ' 'Memory:   ' 'Память:   ') $([math]::Round($os.TotalVisibleMemorySize / 1MB, 1)) GB / $([math]::Round($os.FreePhysicalMemory / 1MB, 1)) GB $(L 'frei' 'free' 'свободно')"
    foreach ($g in Get-CimInstance Win32_VideoController) {
        Say "GPU:       $($g.Name)  $(L 'Treiber' 'driver' 'драйвер') $($g.DriverVersion)"
    }
} catch {
    Say "$(L 'Systeminformationen nicht verfügbar' 'System information unavailable' 'Сведения о системе недоступны'): $_"
}

Section (L 'Windows-Updates' 'Windows updates' 'Обновления Windows')
$updateRecent = $false
$rebootPending = $false
try {
    $hot = Get-HotFix -ErrorAction Stop | Where-Object { $_.InstalledOn } | Sort-Object InstalledOn -Descending | Select-Object -First 5
    foreach ($h in $hot) {
        Say "  $($h.InstalledOn.ToString('yyyy-MM-dd'))  $($h.HotFixID)  $($h.Description)"
    }
    if ($hot) {
        $days = [int]((Get-Date) - $hot[0].InstalledOn).TotalDays
        Say "$(L 'Letztes Update vor' 'Last update' 'Последнее обновление') $days $(L 'Tagen' 'days ago' 'дн. назад')"
        if ($days -le 3) { $updateRecent = $true }
    }
} catch {
    Say "$(L 'Liste der Updates nicht verfügbar' 'Update list unavailable' 'Список обновлений недоступен'): $_"
}
try {
    $wu = Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-WindowsUpdateClient'; StartTime = (Get-Date).AddDays(-7) } -ErrorAction Stop |
        Where-Object { $_.Id -in 19, 20 } | Select-Object -First 8
    foreach ($e in $wu) {
        $state = if ($e.Id -eq 19) { L 'installiert' 'installed' 'установлено' } else { L 'FEHLER' 'FAILED' 'ОШИБКА' }
        $name = [regex]::Match($e.Message, '(?:: |«|")([^«"]*?(KB\d+)[^»"]*)').Groups[1].Value
        if (-not $name) { $name = ($e.Message -split "`n")[0] }
        Say "  [$($e.TimeCreated.ToString('yyyy-MM-dd HH:mm'))] $state  $($name.Trim())"
        if ($e.Id -eq 19 -and $e.TimeCreated -gt (Get-Date).AddDays(-3)) { $updateRecent = $true }
    }
} catch {
    if ($_.FullyQualifiedErrorId -notlike 'NoMatchingEventsFound*') {
        Say "$(L 'Update-Protokoll nicht verfügbar' 'Update log unavailable' 'Журнал обновлений недоступен'): $_"
    }
}
$rebootKeys = @(
    'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired',
    'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending'
)
foreach ($k in $rebootKeys) { if (Test-Path $k) { $rebootPending = $true } }
try {
    $boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
    Say "$(L 'Letzter Neustart' 'Last restart' 'Последняя перезагрузка'): $($boot.ToString('yyyy-MM-dd HH:mm'))"
} catch {}
Check (L 'Kein Neustart nach Update ausstehend' 'No restart pending after update' 'Перезагрузка после обновления не требуется') (-not $rebootPending) (L 'Windows wartet auf einen Neustart — bitte PC neu starten' 'Windows is waiting for a restart — please restart the PC' 'Windows ждёт перезагрузки — перезагрузите ПК')
$wuService = Get-Service -Name wuauserv -ErrorAction SilentlyContinue
$installer = Get-Process -Name TiWorker, TrustedInstaller, MoUsoCoreWorker -ErrorAction SilentlyContinue
Check (L 'Keine Update-Installation läuft gerade' 'No update installation running right now' 'Сейчас обновления не устанавливаются') (-not $installer) (L 'Windows installiert gerade Updates — warten und neu starten' 'Windows is installing updates — wait and restart' 'Windows сейчас ставит обновления — дождитесь и перезагрузите ПК')
if ($wuService) { Say "wuauserv: $($wuService.Status)" }

Section (L 'Programmdateien' 'Program files' 'Файлы программы')
$plugins = Join-Path $root 'lib\gstreamer-1.0'
function FindDll([string]$dir, [string]$name) {
    foreach ($n in @("lib$name.dll", "$name.dll")) {
        if (Test-Path (Join-Path $dir $n)) { return $n }
    }
    return $null
}
$bin = Join-Path $root 'bin'
$core = FindDll $bin 'gstreamer-1.0-0'
Check "bin\*.dll: $((Get-ChildItem $bin -Filter *.dll -ErrorAction SilentlyContinue).Count), $core" ([bool]$core)
Check "lib\gstreamer-1.0: $((Get-ChildItem $plugins -Filter *.dll -ErrorAction SilentlyContinue).Count) plugins" (Test-Path $plugins)
foreach ($p in @('gstcoreelements', 'gstplayback', 'gstvideotestsrc', 'gstvideoconvertscale', 'gstapp', 'gstaudioconvert',
                 'gstisomp4', 'gstmatroska', 'gstflv', 'gstmpegtsmux', 'gstx264', 'gstlibav', 'gstrtmp2', 'gstsrt',
                 'gstd3d11', 'gstwasapi', 'gstmediafoundation')) {
    $f = FindDll $plugins $p
    if ($f) { Check $f $true } else { Check $p $false }
}
Check "gst-plugin-scanner" (Test-Path (Join-Path $root 'libexec\gstreamer-1.0\gst-plugin-scanner.exe'))

Section (L 'Präsentationen' 'Presentations' 'Презентации')
$pdftoppm = Join-Path $root 'poppler\bin\pdftoppm.exe'
Check "Poppler pdftoppm (PDF)" (Test-Path $pdftoppm) (L 'PDF-Präsentationen funktionieren nicht' 'PDF presentations will not work' 'PDF-презентации работать не будут')
$ppt = Test-Path 'Registry::HKEY_CLASSES_ROOT\PowerPoint.Application\CLSID'
Check "Microsoft PowerPoint (PowerPoint)" $ppt (L 'dann wird LibreOffice benötigt' 'LibreOffice is needed instead' 'тогда нужен LibreOffice')
$pf = @($env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:LOCALAPPDATA) | Where-Object { $_ }
$office = $pf | ForEach-Object { Join-Path $_ 'LibreOffice\program\soffice.exe' } | Where-Object { Test-Path $_ } | Select-Object -First 1
Check "LibreOffice (PowerPoint/ODP): $office" ([bool]$office) (L 'optional' 'optional' 'необязательно')
$browsers = foreach ($b in $pf) {
    Join-Path $b 'Microsoft\Edge\Application\msedge.exe'
    Join-Path $b 'Google\Chrome\Application\chrome.exe'
    Join-Path $b 'Mozilla Firefox\firefox.exe'
}
$browser = $browsers | Where-Object { Test-Path $_ } | Select-Object -First 1
Check "$(L 'Browser für Webseiten' 'Browser for websites' 'Браузер для сайтов'): $browser" ([bool]$browser)

Section (L 'Einstellungen' 'Settings' 'Настройки')
if (Test-Path $cfg) {
    Say $cfg
    $text = Get-Content $cfg -Raw -Encoding UTF8
    $text = [regex]::Replace($text, '("key"\s*:\s*")[^"]+"', '$1***"')
    $text = [regex]::Replace($text, '("remote_pin"\s*:\s*")[^"]+"', '$1***"')
    Say $text
} else {
    Say "$cfg — $(L 'fehlt (Standardeinstellungen)' 'missing (defaults will be used)' 'нет (будут настройки по умолчанию)')"
}

Section (L 'Start' 'Launch' 'Запуск')
if (-not $env:GST_DEBUG) { $env:GST_DEBUG = '2' }
$env:RUST_BACKTRACE = '1'
Say "GST_DEBUG=$($env:GST_DEBUG) RUST_BACKTRACE=1"
$start = Get-Date
$proc = Start-Process -FilePath $Exe -WorkingDirectory (Split-Path $Exe) -RedirectStandardOutput $appOut -RedirectStandardError $appErr -PassThru
$null = $proc.Handle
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
                Say "$(L 'Web-API antwortet auf Port' 'Web API responds on port' 'Веб-API отвечает на порту') $port"
                Say "$(L 'Status' 'State' 'Состояние'): $($r.Content)"
                break
            }
        } catch {}
    }
    Start-Sleep -Milliseconds 500
}

$secs = [int]((Get-Date) - $start).TotalSeconds
$result = L 'ERGEBNIS' 'RESULT' 'РЕЗУЛЬТАТ'
if ($status -eq 'OK') {
    Say "${result}: OK — $(L 'FerroMix gestartet in' 'FerroMix started in' 'FerroMix запущен за') $secs s"
} elseif (-not $proc.HasExited) {
    $status = 'RUNNING'
    Say "${result}: $(L 'Prozess läuft, aber die Web-API antwortete nicht innerhalb von' 'process is running, but the web API did not respond within' 'процесс работает, но веб-API не ответил за') $Timeout s ($(L 'API in den Optionen aus oder Port belegt' 'API disabled in options or port in use' 'API выключен в настройках или порт занят'))"
} else {
    Say "${result}: FAIL — $(L 'Prozess wurde beim Start beendet' 'process exited during startup' 'процесс завершился при запуске')"
}

if ($Quick -and -not $proc.HasExited) {
    Say "-Quick: $(L 'FerroMix wird geschlossen' 'closing FerroMix' 'закрываю FerroMix')"
    $null = $proc.CloseMainWindow()
    if (-not $proc.WaitForExit(10000)) { Stop-Process -Id $proc.Id -Force }
} elseif (-not $proc.HasExited) {
    Say (L 'FerroMix läuft. Schließen Sie das Programmfenster — das Protokoll wird dann vervollständigt.' 'FerroMix is running. Close the program window — the log will be completed automatically.' 'FerroMix работает. Закройте окно программы — журнал допишется автоматически.')
}
$proc.WaitForExit()

Section (L 'Beendet' 'Finished' 'Завершение')
$proc.Refresh()
$code = $proc.ExitCode
if ($null -eq $code) {
    Say "$(L 'Exit-Code' 'Exit code' 'Код выхода'): ?  ($(L 'Laufzeit' 'run time' 'время работы') $([int]((Get-Date) - $start).TotalSeconds) s)"
} else {
    $hex = '0x{0:X8}' -f ([int64]$code -band 4294967295)
    Say "$(L 'Exit-Code' 'Exit code' 'Код выхода'): $code ($hex)  ($(L 'Laufzeit' 'run time' 'время работы') $([int]((Get-Date) - $start).TotalSeconds) s)"
    $known = @{
        '0xC0000135' = (L 'DLL nicht gefunden' 'DLL not found' 'не найдена DLL')
        '0xC0000139' = (L 'Einsprungpunkt in einer DLL nicht gefunden (falsche DLL-Version)' 'entry point not found in a DLL (wrong DLL version)' 'в DLL нет нужной функции (не та версия DLL)')
        '0xC0000142' = (L 'DLL-Initialisierung fehlgeschlagen' 'DLL initialization failed' 'ошибка инициализации DLL')
        '0xC000007B' = (L 'falsche DLL-Architektur (32/64 Bit)' 'wrong DLL architecture (32/64 bit)' 'DLL не той разрядности (32/64)')
        '0xC0000005' = (L 'Speicherzugriffsverletzung (oft Grafiktreiber)' 'access violation (often the graphics driver)' 'нарушение доступа к памяти (часто видеодрайвер)')
        '0xC0000409' = (L 'Stapelpufferüberlauf / Abbruch' 'stack buffer overrun / abort' 'аварийная остановка (stack buffer overrun / abort)')
        '0xC000001D' = (L 'unzulässiger Prozessorbefehl' 'illegal instruction' 'недопустимая инструкция процессора')
        '0x00000065' = (L 'Rust-Panik' 'Rust panic' 'паника Rust')
    }
    if ($known.ContainsKey($hex)) { Say "  -> $($known[$hex])" }
    if ($code -ne 0 -and ($rebootPending -or $updateRecent)) {
        Say "  -> $(L 'Kürzlich wurde ein Windows-Update installiert oder ein Neustart steht aus. Bitte PC neu starten, Windows Update bis zum Ende laufen lassen und den Grafiktreiber prüfen, dann erneut testen.' 'A Windows update was installed recently or a restart is pending. Restart the PC, let Windows Update finish and check the graphics driver, then test again.' 'Недавно ставилось обновление Windows или ждёт перезагрузка. Перезагрузите ПК, дайте Windows Update закончить, проверьте видеодрайвер и повторите проверку.')"
    }
}

Section (L 'Windows-Ereignisprotokoll' 'Windows event log' 'Журнал событий Windows')
if ($code) { Start-Sleep -Seconds 2 }
try {
    $events = Get-WinEvent -FilterHashtable @{ LogName = 'Application'; StartTime = $start.AddSeconds(-5) } -ErrorAction Stop |
        Where-Object { $_.ProviderName -in @('Application Error', 'Windows Error Reporting', 'SideBySide', 'Application Hang') -and $_.Message -match 'ferromix' } |
        Select-Object -First 3
    if ($events) {
        foreach ($e in $events) {
            Say "[$($e.TimeCreated.ToString('HH:mm:ss'))] $($e.ProviderName) ($($e.Id))"
            Say $e.Message
            Say ""
        }
    } else {
        Say (L 'keine Einträge zu ferromix.exe' 'no entries for ferromix.exe' 'записей о ferromix.exe нет')
    }
} catch {
    if ($_.FullyQualifiedErrorId -like 'NoMatchingEventsFound*') {
        Say (L 'keine Einträge zu ferromix.exe' 'no entries for ferromix.exe' 'записей о ferromix.exe нет')
    } else {
        Say "$(L 'nicht verfügbar' 'unavailable' 'недоступен'): $_"
    }
}

Section (L 'Programmausgabe' 'Program output' 'Вывод программы')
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
Write-Host "$(L 'Protokoll' 'Log' 'Журнал'): $log"
if ($status -eq 'FAIL') { exit 1 }
exit 0
