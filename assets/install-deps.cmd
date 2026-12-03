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

$lang = if ((Get-UICulture).Name -like 'ru*') { 'Ru' } else { 'En' }
$cfg = Join-Path $env:APPDATA 'ferromix\settings.json'
if (Test-Path $cfg) {
    $m = [regex]::Match((Get-Content $cfg -Raw -Encoding UTF8), '"language"\s*:\s*"(En|Ru)"')
    if ($m.Success) { $lang = $m.Groups[1].Value }
}
function L([string]$en, [string]$ru) {
    if ($lang -eq 'Ru') { $ru } else { $en }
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
    if ($Yes) { Say "$q [Y/n] -> Y"; return $true }
    $a = Read-Host "$q [$(L 'Y/n' 'Д/н')]"
    Add-Content -Path $log -Value "$q -> $a" -Encoding UTF8
    return -not ($a -match '^\s*(n|no|н|нет)\s*$')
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
    Say "  winget: $(L 'error code' 'код ошибки') $rc"
    return $false
}
function Download([string]$url, [string]$file) {
    try {
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $file -Headers @{ 'User-Agent' = 'FerroMix-install-deps' }
        return $true
    } catch {
        Say "  $(L 'download failed' 'не удалось скачать'): $url — $_"
        return $false
    }
}

Section "FerroMix — $(L 'install components' 'установка компонентов')  $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')"
try {
    $os = Get-CimInstance Win32_OperatingSystem
    Say "$($os.Caption) $($os.Version) ($($os.OSArchitecture))"
    if ($os.OSArchitecture -notmatch '64') {
        Say (L 'FerroMix requires 64-bit Windows.' 'FerroMix работает только на 64-битной Windows.')
        exit 1
    }
} catch {}
if (-not $winget) {
    Say (L 'winget is missing — programs are downloaded directly where possible. winget comes with "App Installer" from the Microsoft Store.' 'winget не найден — программы по возможности скачиваются напрямую. winget входит в «Установщик приложений» из Microsoft Store.')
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
    Say "  $(L 'GitHub unreachable' 'GitHub недоступен'): $_"
}
$installed = $null
if ($app) {
    $installed = (Get-Item (Join-Path $app 'bin\ferromix.exe')).VersionInfo.ProductVersion
    Say "$(L 'Found' 'Найден'): $app  ($installed)"
}
$newest = if ($latest) { $latest.tag_name.TrimStart('v') } else { $null }
$wantApp = $false
if (-not $NoApp -and $latest) {
    if (-not $app) {
        $wantApp = Ask "$(L 'FerroMix is not installed. Install version' 'FerroMix не установлен. Установить версию') $newest $(L '?' '?')"
    } elseif ($installed -and $newest -and ([version]$newest -gt [version]$installed)) {
        $wantApp = Ask "$(L 'New version' 'Есть новая версия') $newest. $(L 'Update?' 'Обновить?')"
    }
}
if ($wantApp) {
    $asset = $latest.assets | Where-Object { $_.name -like '*-Setup-x64.exe' } | Select-Object -First 1
    if ($asset) {
        $setup = Join-Path $env:TEMP $asset.name
        Say "  $(L 'Downloading' 'Скачиваю') $($asset.name) ($([math]::Round($asset.size / 1MB)) MB)…"
        if (Download $asset.browser_download_url $setup) {
            Say "  $(L 'Installing…' 'Устанавливаю…')"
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
    if ($core -and $n -gt 100) { Result "GStreamer ($n plugins)" 'ok' } else { Result "GStreamer — $(L 'incomplete, reinstall FerroMix' 'неполный, переустановите FerroMix')" '--' }
    if (Test-Path (Join-Path $app 'poppler\bin\pdftoppm.exe')) { Result 'Poppler (PDF)' 'ok' } else { Result "Poppler (PDF) — $(L 'reinstall FerroMix' 'переустановите FerroMix')" '--' }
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

Section (L 'Presentations' 'Презентации')
$pf = @($env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:LOCALAPPDATA) | Where-Object { $_ }
function FindOffice { $pf | ForEach-Object { Join-Path $_ 'LibreOffice\program\soffice.exe' } | Where-Object { Test-Path $_ } | Select-Object -First 1 }
$ppt = Test-Path 'Registry::HKEY_CLASSES_ROOT\PowerPoint.Application\CLSID'
$office = FindOffice
if ($ppt) { Result 'Microsoft PowerPoint' 'ok' }
if ($office) {
    Result "LibreOffice: $office" 'ok'
} elseif (-not $ppt) {
    if (Ask (L 'PowerPoint presentations need PowerPoint or LibreOffice. Install LibreOffice (about 350 MB)?' 'Для презентаций PowerPoint нужен PowerPoint или LibreOffice. Установить LibreOffice (около 350 МБ)?')) {
        if (-not (WingetInstall 'TheDocumentFoundation.LibreOffice' 'LibreOffice')) {
            Say '  https://www.libreoffice.org/download/download-libreoffice/'
        }
        $office = FindOffice
        if ($office) { Result 'LibreOffice' 'ok' } else { Result 'LibreOffice' '--' }
    } else {
        Result "LibreOffice ($(L 'skipped — PDF presentations still work' 'пропущено — PDF-презентации работают и так'))" '--'
    }
}
$browsers = foreach ($b in $pf) {
    Join-Path $b 'Microsoft\Edge\Application\msedge.exe'
    Join-Path $b 'Google\Chrome\Application\chrome.exe'
    Join-Path $b 'Mozilla Firefox\firefox.exe'
}
$browser = $browsers | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($browser) {
    Result "$(L 'Browser' 'Браузер'): $browser" 'ok'
} elseif (Ask (L 'No browser for website inputs found. Install Microsoft Edge?' 'Не найден браузер для входов-сайтов. Установить Microsoft Edge?')) {
    if (WingetInstall 'Microsoft.Edge' 'Edge') { Result 'Microsoft Edge' 'ok' } else { Result 'Microsoft Edge' '--' }
}

Section (L 'Graphics driver' 'Видеодрайвер')
$gpus = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Where-Object { $_.Name -notmatch 'Basic Display|Remote|Hyper-V|Virtual' })
foreach ($g in $gpus) {
    $date = $null
    try { $date = [datetime]$g.DriverDate } catch {}
    $age = if ($date) { " ($($date.ToString('yyyy-MM-dd')))" } else { '' }
    $old = $date -and ((Get-Date) - $date).TotalDays -gt 730
    Say "  $($g.Name)  $(L 'driver' 'драйвер') $($g.DriverVersion)$age"
    if ($g.Name -match 'Intel') {
        $q = if ($old) { L 'The Intel driver is older than 2 years — a common cause of crashes on start. Install Intel Driver & Support Assistant to update it?' 'Драйверу Intel больше 2 лет — частая причина падения при запуске. Установить Intel Driver & Support Assistant для обновления?' } else { L 'Install Intel Driver & Support Assistant (keeps the driver up to date)?' 'Установить Intel Driver & Support Assistant (обновление драйвера)?' }
        if (Ask $q) {
            if (WingetInstall 'Intel.IntelDriverAndSupportAssistant' 'Intel DSA') {
                Result 'Intel Driver & Support Assistant' 'ok'
                Say "  $(L 'Then start it from the Start menu and install the offered graphics driver.' 'Затем откройте его из меню «Пуск» и установите предложенный видеодрайвер.')"
            } else {
                Result 'Intel Driver & Support Assistant' '--'
                Say '  https://www.intel.com/content/www/us/en/support/detect.html'
            }
        }
    } elseif ($old) {
        $url = if ($g.Name -match 'NVIDIA|GeForce|Quadro|RTX') { 'https://www.nvidia.com/drivers' } elseif ($g.Name -match 'AMD|Radeon') { 'https://www.amd.com/support' } else { '' }
        Result "$($g.Name) — $(L 'driver older than 2 years, please update' 'драйверу больше 2 лет, обновите') $url" '--'
    } else {
        Result $g.Name 'ok'
    }
}

Section 'Vulkan'
function VulkanCapable([string]$n) {
    if ($n -match 'NVIDIA|GeForce|Quadro|RTX|Tesla') {
        if ($n -match 'GeForce\s+(8|9)\d{3}|GeForce\s+(GT[SX]?\s*)?[1-5]\d{2}M?\b|Quadro\s+(FX|NVS)') { return 'no' }
        return 'yes'
    }
    if ($n -match 'AMD|Radeon|FirePro|ATI') {
        if ($n -match 'Radeon\s+HD\s*[2-6]\d{3}|Radeon\s+HD\s*7[0-6]\d{2}|Radeon\s+X\d|Mobility Radeon') { return 'no' }
        return 'yes'
    }
    if ($n -match 'Intel') {
        if ($n -match 'Arc|Iris(\(R\))?\s*Xe|UHD|Intel\(R\)\s+Graphics|HD Graphics\s+[56]\d{2}\b|Iris(\(R\))?\s*(Plus|Pro)?\s*Graphics\s+[56]\d{2}\b') { return 'yes' }
        if ($n -match 'HD Graphics|Iris|GMA') { return 'no' }
    }
    if ($n -match 'Qualcomm|Adreno') { return 'yes' }
    return 'unknown'
}
function VulkanIcd {
    $names = @()
    $cls = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
    Get-ChildItem $cls -ErrorAction SilentlyContinue | ForEach-Object {
        $p = Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue
        if ($p.VulkanDriverName) { $names += $p.DriverDesc }
    }
    $k = Get-Item 'HKLM:\SOFTWARE\Khronos\Vulkan\Drivers' -ErrorAction SilentlyContinue
    if ($k -and $k.ValueCount -gt 0) { $names += 'Khronos ICD' }
    return $names
}
function GpuProbe {
    if (-not $app) { return $null }
    $exe = Join-Path $app 'bin\ferromix.exe'
    $ver = (Get-Item $exe).VersionInfo.ProductVersion
    try { if ([version]$ver -lt [version]'0.3.3') { return $null } } catch { return $null }
    $out = Join-Path $env:TEMP "ferromix-gpu-$PID.json"
    Remove-Item $out -ErrorAction SilentlyContinue
    try {
        $p = Start-Process -FilePath $exe -ArgumentList '--gpu-info', "`"$out`"" -WorkingDirectory (Split-Path $exe) -WindowStyle Hidden -PassThru
        if (-not $p.WaitForExit(30000)) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; return 'hang' }
        if ($p.ExitCode -ne 0 -or -not (Test-Path $out)) { return ('crash 0x{0:X8}' -f $p.ExitCode) }
        $j = Get-Content $out -Raw -Encoding UTF8 | ConvertFrom-Json
        Remove-Item $out -ErrorAction SilentlyContinue
        return $j
    } catch { return $null }
}
function IsProbe($p) { return [bool]($p -and -not ($p -is [string]) -and $null -ne $p.vulkan) }
function VulkanState {
    $probe = GpuProbe
    $loader = Test-Path (Join-Path $env:windir 'System32\vulkan-1.dll')
    $icd = @(VulkanIcd)
    $ok = if (IsProbe $probe) { [bool]$probe.vulkan } else { $loader -and $icd.Count -gt 0 }
    return [pscustomobject]@{ Probe = $probe; Loader = $loader; Icd = $icd; Ok = $ok }
}
function InstallVulkanRt {
    if (WingetInstall 'KhronosGroup.VulkanRT' 'Vulkan Runtime') { return $true }
    $url = 'https://sdk.lunarg.com/sdk/download/1.4.363.0/windows/VulkanRT-X64-1.4.363.0-Installer.exe'
    $sha = '3F03BDA2522D1D10D05461CE8A47364F9AF6F5DC8642B7C45E43943DBA164303'
    $file = Join-Path $env:TEMP 'VulkanRT-X64-Installer.exe'
    if (-not (Download $url $file)) { return $false }
    if ((Get-FileHash $file -Algorithm SHA256).Hash -ne $sha) {
        Say "  $(L 'checksum mismatch' 'контрольная сумма не совпадает')"
        Remove-Item $file -ErrorAction SilentlyContinue
        return $false
    }
    try {
        $p = Start-Process -FilePath $file -ArgumentList '/S' -Verb RunAs -PassThru -Wait -ErrorAction Stop
        return $p.ExitCode -eq 0
    } catch {
        Say "  $(L 'cancelled' 'отменено')"
        return $false
    } finally {
        Remove-Item $file -ErrorAction SilentlyContinue
    }
}
$capable = @($gpus | ForEach-Object { [pscustomobject]@{ Name = $_.Name; Cap = (VulkanCapable $_.Name) } })
foreach ($c in $capable) {
    $txt = switch ($c.Cap) { 'yes' { L 'supports Vulkan' 'поддерживает Vulkan' } 'no' { L 'does not support Vulkan' 'не поддерживает Vulkan' } default { L 'Vulkan support unknown' 'поддержка Vulkan неизвестна' } }
    Say "  $($c.Name): $txt"
}
$vs = VulkanState
Say "  vulkan-1.dll: $(if ($vs.Loader) { 'ok' } else { '--' });  ICD: $(if ($vs.Icd.Count) { $vs.Icd -join ', ' } else { '--' })"
if ($vs.Probe -and -not (IsProbe $vs.Probe)) { Say "  $(L 'Graphics probe' 'Проверка графики'): $($vs.Probe)" }
$hasCapable = [bool]($capable | Where-Object { $_.Cap -ne 'no' })
if ($gpus.Count -eq 0) {
    Result "Vulkan — $(L 'no graphics driver installed (only "Microsoft Basic Display"), please install the vendor driver' 'видеодрайвер не установлен (только «Базовый видеоадаптер Microsoft»), установите драйвер производителя')" '--'
} elseif ($vs.Ok) {
    $names = if (IsProbe $vs.Probe) { ($vs.Probe.adapters.vulkan | Where-Object { $_.type -ne 'cpu' } | ForEach-Object { $_.name }) -join ', ' } else { $vs.Icd -join ', ' }
    Result "Vulkan: $names" 'ok'
} elseif (-not $hasCapable) {
    $fallback = if ((IsProbe $vs.Probe) -and $vs.Probe.dx12) { 'DirectX 12' } else { 'DirectX 12 / OpenGL' }
    Result "Vulkan — $(L 'not supported by the graphics card, FerroMix uses' 'видеокарта не поддерживает, FerroMix использует') $fallback" 'ok'
} else {
    if (-not $vs.Loader) {
        if (Ask (L 'The graphics card supports Vulkan, but the Vulkan runtime is missing. Install Vulkan Runtime (administrator rights needed)?' 'Видеокарта поддерживает Vulkan, но среды Vulkan нет. Установить Vulkan Runtime (нужны права администратора)?')) {
            if (InstallVulkanRt) { Say "  Vulkan Runtime: ok" } else { Say "  Vulkan Runtime: --" }
            $vs = VulkanState
        }
    }
    if ($vs.Ok) {
        Result 'Vulkan' 'ok'
    } elseif ($vs.Loader -and $vs.Icd.Count -eq 0) {
        $links = ($capable | Where-Object { $_.Cap -ne 'no' } | ForEach-Object {
            if ($_.Name -match 'NVIDIA|GeForce|Quadro|RTX') { 'https://www.nvidia.com/drivers' }
            elseif ($_.Name -match 'AMD|Radeon') { 'https://www.amd.com/support' }
            elseif ($_.Name -match 'Intel') { 'https://www.intel.com/content/www/us/en/support/detect.html' }
        } | Select-Object -Unique) -join ' '
        Result "Vulkan — $(L 'the graphics driver has no Vulkan driver, please install the vendor driver' 'в видеодрайвере нет Vulkan, установите драйвер с сайта производителя') $links" '--'
    } else {
        Result "Vulkan — $(L 'not available, FerroMix uses DirectX 12 / OpenGL' 'недоступен, FerroMix использует DirectX 12 / OpenGL')" '--'
    }
}

Section (L 'Windows Firewall (Android remote)' 'Брандмауэр Windows (пульт Android)')
if ($app) {
    $exe = Join-Path $app 'bin\ferromix.exe'
    $has = $false
    try {
        $has = [bool](Get-NetFirewallApplicationFilter -Program $exe -ErrorAction Stop | Get-NetFirewallRule -ErrorAction SilentlyContinue | Where-Object { $_.Direction -eq 'Inbound' -and $_.Action -eq 'Allow' -and $_.Enabled -eq 'True' })
    } catch {}
    if ($has) {
        Result (L 'Firewall rule for FerroMix' 'Правило брандмауэра для FerroMix') 'ok'
    } elseif (Ask (L 'Allow FerroMix on private networks (phone remote, web controller)? Administrator rights are needed.' 'Разрешить FerroMix в частной сети (пульт на телефоне, веб-пульт)? Нужны права администратора.')) {
        $cmd = "New-NetFirewallRule -DisplayName 'FerroMix' -Direction Inbound -Program '$($exe.Replace("'", "''"))' -Action Allow -Profile Private | Out-Null; New-NetFirewallRule -DisplayName 'FerroMix discovery' -Direction Inbound -Protocol UDP -LocalPort 53588 -Action Allow -Profile Private | Out-Null"
        $enc = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($cmd))
        try {
            $p = Start-Process powershell.exe -Verb RunAs -ArgumentList '-NoProfile', '-EncodedCommand', $enc -PassThru -Wait -ErrorAction Stop
            if ($p.ExitCode -eq 0) { Result (L 'Firewall rule for FerroMix' 'Правило брандмауэра для FerroMix') 'ok' } else { Result (L 'Firewall rule for FerroMix' 'Правило брандмауэра для FerroMix') '--' }
        } catch {
            Result "$(L 'Firewall rule' 'Правило брандмауэра') — $(L 'cancelled' 'отменено')" '--'
        }
    }
}

Section (L 'Summary' 'Итог')
$summary | ForEach-Object { Say $_ }
Say ""
Say "$(L 'Log' 'Журнал'): $log"
if ($app -and -not $Yes -and -not $CheckOnly) {
    if (Ask (L 'Start FerroMix now?' 'Запустить FerroMix сейчас?')) {
        Start-Process -FilePath (Join-Path $app 'bin\ferromix.exe') -WorkingDirectory (Join-Path $app 'bin')
    }
}
if ($summary | Where-Object { $_ -match '\[--\]' }) { exit 2 }
exit 0
