<# :
@echo off
chcp 65001 >nul
set "FMX_SELF=%~f0"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$s=[IO.File]::ReadAllText($env:FMX_SELF,[Text.Encoding]::UTF8); & ([scriptblock]::Create($s)) %*"
set "FMX_RC=%errorlevel%"
echo.
pause
exit /b %FMX_RC%
#>
param(
    [switch]$Yes,
    [switch]$CheckOnly,
    [switch]$NoApp
)

$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$repo = 'Xaika1/ferromix'
$self = $env:FMX_SELF
$here = if ($self) { Split-Path $self } else { (Get-Location).Path }

$lang = switch -Wildcard ((Get-UICulture).Name) { 'ru*' { 'Ru' } 'en*' { 'En' } default { 'De' } }
$cfg = Join-Path $env:APPDATA 'ferromix\settings.json'
if (Test-Path $cfg) {
    $m = [regex]::Match((Get-Content $cfg -Raw -Encoding UTF8), '"language"\s*:\s*"(De|En|Ru)"')
    if ($m.Success) { $lang = $m.Groups[1].Value }
}
function L([string]$de, [string]$en, [string]$ru) {
    switch ($lang) { 'En' { $en } 'Ru' { $ru } default { $de } }
}

$logDir = Join-Path $env:LOCALAPPDATA 'FerroMix\logs'
New-Item -ItemType Directory -Force -Path $logDir | Out-Null
$log = Join-Path $logDir "install-deps-$(Get-Date -Format 'yyyy-MM-dd_HH-mm-ss').log"
$summary = New-Object System.Collections.Generic.List[string]

function Say([string]$s) {
    Add-Content -Path $log -Value $s -Encoding UTF8
    Write-Host $s
}
function Section([string]$s) { Say ""; Say "=== $s ===" }
function Result([string]$name, [string]$state) {
    $line = "  [$state]  $name"
    $summary.Add($line)
    Say $line
}
function Ask([string]$q) {
    if ($CheckOnly) { Say "$q -> -CheckOnly"; return $false }
    if ($Yes) { Say "$q [J/n] -> J"; return $true }
    $a = Read-Host "$q [$(L 'J/n' 'Y/n' 'Д/н')]"
    Add-Content -Path $log -Value "$q -> $a" -Encoding UTF8
    return -not ($a -match '^\s*(n|nein|no|н|нет)\s*$')
}

$winget = Get-Command winget.exe -ErrorAction SilentlyContinue
function WingetInstall([string]$id, [string]$name) {
    if (-not $winget) { return $false }
    Say "  winget install $id"
    & winget.exe install --id $id -e --silent --accept-package-agreements --accept-source-agreements --disable-interactivity 2>&1 |
        Where-Object { $_ -match '\S' -and $_ -notmatch '^\s*[-\\|/]\s*$' -and $_ -notmatch '[█▒]' } |
        ForEach-Object { Add-Content -Path $log -Value "    $_" -Encoding UTF8 }
    $rc = $LASTEXITCODE
    if ($rc -eq 0 -or $rc -eq -1978335189 -or $rc -eq -1978335135) { return $true }
    Say "  winget: $(L 'Fehlercode' 'error code' 'код ошибки') $rc"
    return $false
}
function Download([string]$url, [string]$file) {
    try {
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $file -Headers @{ 'User-Agent' = 'FerroMix-install-deps' }
        return $true
    } catch {
        Say "  $(L 'Download fehlgeschlagen' 'download failed' 'не удалось скачать'): $url — $_"
        return $false
    }
}

Section "FerroMix — $(L 'Komponenten installieren' 'install components' 'установка компонентов')  $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')"
try {
    $os = Get-CimInstance Win32_OperatingSystem
    Say "$($os.Caption) $($os.Version) ($($os.OSArchitecture))"
    if ($os.OSArchitecture -notmatch '64') {
        Say (L 'FerroMix benötigt 64-Bit-Windows.' 'FerroMix requires 64-bit Windows.' 'FerroMix работает только на 64-битной Windows.')
        exit 1
    }
} catch {}
if (-not $winget) {
    Say (L 'winget fehlt — Programme werden direkt heruntergeladen, wo möglich. winget gehört zum «App-Installer» aus dem Microsoft Store.' 'winget is missing — programs are downloaded directly where possible. winget comes with "App Installer" from the Microsoft Store.' 'winget не найден — программы по возможности скачиваются напрямую. winget входит в «Установщик приложений» из Microsoft Store.')
}

Section 'FerroMix'
function FindFerroMix {
    foreach ($d in @($here, (Split-Path $here -ErrorAction SilentlyContinue))) {
        if ($d -and (Test-Path (Join-Path $d 'bin\ferromix.exe'))) { return $d }
    }
    $reg = (Get-ItemProperty 'HKCU:\Software\FerroMix' -ErrorAction SilentlyContinue).InstallDir
    if ($reg -and (Test-Path (Join-Path $reg 'bin\ferromix.exe'))) { return $reg }
    $def = Join-Path $env:LOCALAPPDATA 'Programs\FerroMix'
    if (Test-Path (Join-Path $def 'bin\ferromix.exe')) { return $def }
    return $null
}
$app = FindFerroMix
$latest = $null
try {
    $latest = Invoke-RestMethod -UseBasicParsing -Uri "https://api.github.com/repos/$repo/releases/latest" -Headers @{ 'User-Agent' = 'FerroMix-install-deps' }
} catch {
    Say "  $(L 'GitHub nicht erreichbar' 'GitHub unreachable' 'GitHub недоступен'): $_"
}
$installed = $null
if ($app) {
    $installed = (Get-Item (Join-Path $app 'bin\ferromix.exe')).VersionInfo.ProductVersion
    Say "$(L 'Gefunden' 'Found' 'Найден'): $app  ($installed)"
}
$newest = if ($latest) { $latest.tag_name.TrimStart('v') } else { $null }
$wantApp = $false
if (-not $NoApp -and $latest) {
    if (-not $app) {
        $wantApp = Ask "$(L 'FerroMix ist nicht installiert. Version' 'FerroMix is not installed. Install version' 'FerroMix не установлен. Установить версию') $newest $(L 'installieren?' '?' '?')"
    } elseif ($installed -and $newest -and ([version]$newest -gt [version]$installed)) {
        $wantApp = Ask "$(L 'Neue Version' 'New version' 'Есть новая версия') $newest. $(L 'Aktualisieren?' 'Update?' 'Обновить?')"
    }
}
if ($wantApp) {
    $asset = $latest.assets | Where-Object { $_.name -like '*-Setup-x64.exe' } | Select-Object -First 1
    if ($asset) {
        $setup = Join-Path $env:TEMP $asset.name
        Say "  $(L 'Lade herunter' 'Downloading' 'Скачиваю') $($asset.name) ($([math]::Round($asset.size / 1MB)) MB)…"
        if (Download $asset.browser_download_url $setup) {
            Say "  $(L 'Installiere…' 'Installing…' 'Устанавливаю…')"
            $p = Start-Process -FilePath $setup -ArgumentList '/S' -PassThru -Wait
            Remove-Item $setup -ErrorAction SilentlyContinue
            $app = FindFerroMix
            if ($app -and $p.ExitCode -eq 0) { Result "FerroMix $newest" 'ok' } else { Result "FerroMix $newest" '--' }
        } else {
            Result 'FerroMix' '--'
        }
    }
} elseif ($app) {
    Result "FerroMix $installed" 'ok'
} else {
    Result 'FerroMix' '--'
}
if ($app) {
    $plugins = Join-Path $app 'lib\gstreamer-1.0'
    $core = @('libgstreamer-1.0-0.dll', 'gstreamer-1.0-0.dll') | Where-Object { Test-Path (Join-Path $app "bin\$_") }
    $n = (Get-ChildItem $plugins -Filter *.dll -ErrorAction SilentlyContinue).Count
    if ($core -and $n -gt 100) { Result "GStreamer ($n plugins)" 'ok' } else { Result "GStreamer — $(L 'unvollständig, FerroMix neu installieren' 'incomplete, reinstall FerroMix' 'неполный, переустановите FerroMix')" '--' }
    if (Test-Path (Join-Path $app 'poppler\bin\pdftoppm.exe')) { Result 'Poppler (PDF)' 'ok' } else { Result "Poppler (PDF) — $(L 'FerroMix neu installieren' 'reinstall FerroMix' 'переустановите FerroMix')" '--' }
}

Section 'Microsoft Visual C++ Runtime'
function HasVc {
    $k = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64' -ErrorAction SilentlyContinue
    if (-not $k) { $k = Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\x64' -ErrorAction SilentlyContinue }
    return [bool]($k -and $k.Installed -eq 1)
}
if (HasVc) {
    Result 'Visual C++ 2015–2022 x64' 'ok'
} else {
    $ok = WingetInstall 'Microsoft.VCRedist.2015+.x64' 'Visual C++'
    if (-not $ok) {
        $vc = Join-Path $env:TEMP 'vc_redist.x64.exe'
        if (Download 'https://aka.ms/vs/17/release/vc_redist.x64.exe' $vc) {
            Start-Process -FilePath $vc -ArgumentList '/install', '/quiet', '/norestart' -Wait
            Remove-Item $vc -ErrorAction SilentlyContinue
        }
    }
    if (HasVc) { Result 'Visual C++ 2015–2022 x64' 'ok' } else { Result 'Visual C++ 2015–2022 x64' '--' }
}

Section (L 'Präsentationen' 'Presentations' 'Презентации')
$pf = @($env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:LOCALAPPDATA) | Where-Object { $_ }
function FindOffice { $pf | ForEach-Object { Join-Path $_ 'LibreOffice\program\soffice.exe' } | Where-Object { Test-Path $_ } | Select-Object -First 1 }
$ppt = Test-Path 'Registry::HKEY_CLASSES_ROOT\PowerPoint.Application\CLSID'
$office = FindOffice
if ($ppt) { Result 'Microsoft PowerPoint' 'ok' }
if ($office) {
    Result "LibreOffice: $office" 'ok'
} elseif (-not $ppt) {
    if (Ask (L 'Für PowerPoint-Präsentationen wird PowerPoint oder LibreOffice benötigt. LibreOffice installieren (ca. 350 MB)?' 'PowerPoint presentations need PowerPoint or LibreOffice. Install LibreOffice (about 350 MB)?' 'Для презентаций PowerPoint нужен PowerPoint или LibreOffice. Установить LibreOffice (около 350 МБ)?')) {
        if (-not (WingetInstall 'TheDocumentFoundation.LibreOffice' 'LibreOffice')) {
            Say '  https://www.libreoffice.org/download/download-libreoffice/'
        }
        $office = FindOffice
        if ($office) { Result 'LibreOffice' 'ok' } else { Result 'LibreOffice' '--' }
    } else {
        Result "LibreOffice ($(L 'übersprungen — PDF-Präsentationen funktionieren trotzdem' 'skipped — PDF presentations still work' 'пропущено — PDF-презентации работают и так'))" '--'
    }
}
$browsers = foreach ($b in $pf) {
    Join-Path $b 'Microsoft\Edge\Application\msedge.exe'
    Join-Path $b 'Google\Chrome\Application\chrome.exe'
    Join-Path $b 'Mozilla Firefox\firefox.exe'
}
$browser = $browsers | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($browser) {
    Result "$(L 'Browser' 'Browser' 'Браузер'): $browser" 'ok'
} elseif (Ask (L 'Kein Browser für Webseiten-Eingänge gefunden. Microsoft Edge installieren?' 'No browser for website inputs found. Install Microsoft Edge?' 'Не найден браузер для входов-сайтов. Установить Microsoft Edge?')) {
    if (WingetInstall 'Microsoft.Edge' 'Edge') { Result 'Microsoft Edge' 'ok' } else { Result 'Microsoft Edge' '--' }
}

Section (L 'Grafiktreiber' 'Graphics driver' 'Видеодрайвер')
$gpus = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Where-Object { $_.Name -notmatch 'Basic Display|Remote|Hyper-V|Virtual' })
foreach ($g in $gpus) {
    $date = $null
    try { $date = [datetime]$g.DriverDate } catch {}
    $age = if ($date) { " ($($date.ToString('yyyy-MM-dd')))" } else { '' }
    $old = $date -and ((Get-Date) - $date).TotalDays -gt 730
    Say "  $($g.Name)  $(L 'Treiber' 'driver' 'драйвер') $($g.DriverVersion)$age"
    if ($g.Name -match 'Intel') {
        $q = if ($old) { L 'Der Intel-Treiber ist älter als 2 Jahre — häufige Ursache für Abstürze beim Start. Intel Driver & Support Assistant installieren, um ihn zu aktualisieren?' 'The Intel driver is older than 2 years — a common cause of crashes on start. Install Intel Driver & Support Assistant to update it?' 'Драйверу Intel больше 2 лет — частая причина падения при запуске. Установить Intel Driver & Support Assistant для обновления?' } else { L 'Intel Driver & Support Assistant installieren (Treiber aktuell halten)?' 'Install Intel Driver & Support Assistant (keeps the driver up to date)?' 'Установить Intel Driver & Support Assistant (обновление драйвера)?' }
        if (Ask $q) {
            if (WingetInstall 'Intel.IntelDriverAndSupportAssistant' 'Intel DSA') {
                Result 'Intel Driver & Support Assistant' 'ok'
                Say "  $(L 'Starten Sie ihn danach im Startmenü und installieren Sie den angebotenen Grafiktreiber.' 'Then start it from the Start menu and install the offered graphics driver.' 'Затем откройте его из меню «Пуск» и установите предложенный видеодрайвер.')"
            } else {
                Result 'Intel Driver & Support Assistant' '--'
                Say '  https://www.intel.com/content/www/us/en/support/detect.html'
            }
        }
    } elseif ($old) {
        $url = if ($g.Name -match 'NVIDIA|GeForce|Quadro|RTX') { 'https://www.nvidia.com/drivers' } elseif ($g.Name -match 'AMD|Radeon') { 'https://www.amd.com/support' } else { '' }
        Result "$($g.Name) — $(L 'Treiber älter als 2 Jahre, bitte aktualisieren' 'driver older than 2 years, please update' 'драйверу больше 2 лет, обновите') $url" '--'
    } else {
        Result $g.Name 'ok'
    }
}

Section (L 'Windows-Firewall (Android-Fernsteuerung)' 'Windows Firewall (Android remote)' 'Брандмауэр Windows (пульт Android)')
if ($app) {
    $exe = Join-Path $app 'bin\ferromix.exe'
    $has = $false
    try {
        $has = [bool](Get-NetFirewallApplicationFilter -Program $exe -ErrorAction Stop | Get-NetFirewallRule -ErrorAction SilentlyContinue | Where-Object { $_.Direction -eq 'Inbound' -and $_.Action -eq 'Allow' -and $_.Enabled -eq 'True' })
    } catch {}
    if ($has) {
        Result (L 'Firewall-Regel für FerroMix' 'Firewall rule for FerroMix' 'Правило брандмауэра для FerroMix') 'ok'
    } elseif (Ask (L 'FerroMix im privaten Netzwerk erlauben (Smartphone-Fernsteuerung, Web-Controller)? Dafür sind Administratorrechte nötig.' 'Allow FerroMix on private networks (phone remote, web controller)? Administrator rights are needed.' 'Разрешить FerroMix в частной сети (пульт на телефоне, веб-пульт)? Нужны права администратора.')) {
        $cmd = "New-NetFirewallRule -DisplayName 'FerroMix' -Direction Inbound -Program '$($exe.Replace("'", "''"))' -Action Allow -Profile Private | Out-Null; New-NetFirewallRule -DisplayName 'FerroMix discovery' -Direction Inbound -Protocol UDP -LocalPort 53588 -Action Allow -Profile Private | Out-Null"
        $enc = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($cmd))
        try {
            $p = Start-Process powershell.exe -Verb RunAs -ArgumentList '-NoProfile', '-EncodedCommand', $enc -PassThru -Wait -ErrorAction Stop
            if ($p.ExitCode -eq 0) { Result (L 'Firewall-Regel für FerroMix' 'Firewall rule for FerroMix' 'Правило брандмауэра для FerroMix') 'ok' } else { Result (L 'Firewall-Regel für FerroMix' 'Firewall rule for FerroMix' 'Правило брандмауэра для FerroMix') '--' }
        } catch {
            Result "$(L 'Firewall-Regel' 'Firewall rule' 'Правило брандмауэра') — $(L 'abgebrochen' 'cancelled' 'отменено')" '--'
        }
    }
}

Section (L 'Ergebnis' 'Summary' 'Итог')
$summary | ForEach-Object { Say $_ }
Say ""
Say "$(L 'Protokoll' 'Log' 'Журнал'): $log"
if ($app -and -not $Yes -and -not $CheckOnly) {
    if (Ask (L 'FerroMix jetzt starten?' 'Start FerroMix now?' 'Запустить FerroMix сейчас?')) {
        Start-Process -FilePath (Join-Path $app 'bin\ferromix.exe') -WorkingDirectory (Join-Path $app 'bin')
    }
}
if ($summary | Where-Object { $_ -match '\[--\]' }) { exit 2 }
exit 0
