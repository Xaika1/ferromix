use crate::i18n::tr;
use eframe::egui;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::process::Command;
use std::sync::LazyLock;

const LATEST_URL: &str = "https://api.github.com/repos/Xaika1/ferromix/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/Xaika1/ferromix/releases/latest";

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Installing,
    Failed(String),
}

#[derive(Clone, Debug, Default)]
pub struct Release {
    pub version: String,
    pub page: String,
    pub setup_url: String,
    pub setup_size: u64,
    pub setup_sha256: String,
}

pub struct State {
    pub phase: Phase,
    pub release: Option<Release>,
    pub dismissed: bool,
    pub manual: bool,
}

static STATE: LazyLock<Mutex<State>> =
    LazyLock::new(|| Mutex::new(State { phase: Phase::Idle, release: None, dismissed: false, manual: false }));
static CTX: LazyLock<Mutex<Option<egui::Context>>> = LazyLock::new(|| Mutex::new(None));

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn snapshot() -> (Phase, Option<Release>, bool, bool) {
    let s = STATE.lock();
    (s.phase.clone(), s.release.clone(), s.dismissed, s.manual)
}

pub fn dismiss() {
    STATE.lock().dismissed = true;
}

fn set_phase(p: Phase) {
    STATE.lock().phase = p;
    if let Some(ctx) = CTX.lock().as_ref() {
        ctx.request_repaint();
    }
}

pub fn set_context(ctx: &egui::Context) {
    *CTX.lock() = Some(ctx.clone());
}

fn parse_version(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .map_while(|p| p.parse::<u64>().ok())
        .collect()
}

pub fn is_newer(remote: &str, local: &str) -> bool {
    let (mut r, mut l) = (parse_version(remote), parse_version(local));
    let n = r.len().max(l.len());
    r.resize(n, 0);
    l.resize(n, 0);
    !r.is_empty() && r > l
}

fn command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

fn curl() -> Command {
    let mut c = if cfg!(windows) {
        let sys = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let p = PathBuf::from(sys).join("System32").join("curl.exe");
        command(&p.to_string_lossy())
    } else {
        command("curl")
    };
    c.args(["-fsSL", "--retry", "2", "-A", concat!("FerroMix/", env!("CARGO_PKG_VERSION"))]);
    c
}

fn fetch_latest() -> Result<Release, String> {
    let out = curl()
        .args(["--max-time", "20", "-H", "Accept: application/vnd.github+json", LATEST_URL])
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { tr("нет связи с GitHub", "keine Verbindung zu GitHub", "no connection to GitHub").into() } else { err });
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().unwrap_or_default();
    let mut r = Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        page: v["html_url"].as_str().unwrap_or(RELEASES_PAGE).to_string(),
        ..Default::default()
    };
    if let Some(assets) = v["assets"].as_array() {
        for a in assets {
            let name = a["name"].as_str().unwrap_or_default();
            if name.ends_with("-Setup-x64.exe") {
                r.setup_url = a["browser_download_url"].as_str().unwrap_or_default().to_string();
                r.setup_size = a["size"].as_u64().unwrap_or(0);
                r.setup_sha256 = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or_default().to_lowercase();
            }
        }
    }
    if r.version.is_empty() {
        return Err(tr("в ответе GitHub нет версии", "GitHub-Antwort enthält keine Version", "GitHub response has no version").into());
    }
    Ok(r)
}

pub fn check(manual: bool) {
    {
        let mut s = STATE.lock();
        if matches!(s.phase, Phase::Checking | Phase::Downloading | Phase::Installing) {
            return;
        }
        s.phase = Phase::Checking;
        s.manual = manual;
        if manual {
            s.dismissed = false;
        }
    }
    std::thread::Builder::new()
        .name("ferromix-update".into())
        .spawn(|| match fetch_latest() {
            Ok(r) => {
                let newer = is_newer(&r.version, current_version());
                STATE.lock().release = Some(r);
                set_phase(if newer { Phase::Available } else { Phase::UpToDate });
            }
            Err(e) => set_phase(Phase::Failed(e)),
        })
        .ok();
}

pub fn can_self_install() -> bool {
    cfg!(windows) && install_root().is_some_and(|r| r.join("uninstall.exe").exists())
}

fn install_root() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent()?.parent().map(|p| p.to_path_buf())
}

fn sha256_file(path: &std::path::Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn download(r: &Release) -> Result<PathBuf, String> {
    if r.setup_url.is_empty() {
        return Err(tr("в релизе нет установщика", "Release enthält keinen Installer", "release has no installer").into());
    }
    let dir = std::env::temp_dir().join("FerroMix-update");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join(format!("FerroMix-{}-Setup-x64.exe", r.version));
    let _ = std::fs::remove_file(&file);
    let out = curl()
        .args(["--max-time", "900", "-o"])
        .arg(&file)
        .arg(&r.setup_url)
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let size = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
    if r.setup_size > 0 && size != r.setup_size {
        let _ = std::fs::remove_file(&file);
        return Err(trf!("размер файла {size} вместо {}", "Dateigröße {size} statt {}", "file size {size} instead of {}", r.setup_size));
    }
    if !r.setup_sha256.is_empty() && sha256_file(&file).as_deref() != Some(r.setup_sha256.as_str()) {
        let _ = std::fs::remove_file(&file);
        return Err(tr("контрольная сумма не совпадает", "Prüfsumme stimmt nicht", "checksum mismatch").into());
    }
    Ok(file)
}

fn ps_quote(p: &std::path::Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "''"))
}

fn launch_installer(setup: &std::path::Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let script = format!(
        "Wait-Process -Id {} -Timeout 120 -ErrorAction SilentlyContinue; Start-Process -FilePath {} -ArgumentList '/S' -Wait; Start-Process -FilePath {}",
        std::process::id(),
        ps_quote(setup),
        ps_quote(&exe)
    );
    command("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-Command", &script])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("powershell: {e}"))
}

pub fn install() {
    let release = {
        let mut s = STATE.lock();
        if s.phase != Phase::Available {
            return;
        }
        s.phase = Phase::Downloading;
        s.release.clone()
    };
    let Some(r) = release else { return };
    std::thread::Builder::new()
        .name("ferromix-update-dl".into())
        .spawn(move || match download(&r).and_then(|f| launch_installer(&f)) {
            Ok(()) => {
                set_phase(Phase::Installing);
                if let Some(ctx) = CTX.lock().as_ref() {
                    ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
                }
            }
            Err(e) => {
                set_phase(Phase::Failed(e));
                STATE.lock().manual = true;
            }
        })
        .ok();
}

pub fn status_json() -> String {
    let (phase, rel, _, _) = snapshot();
    let (state, error) = match &phase {
        Phase::Idle => ("idle", ""),
        Phase::Checking => ("checking", ""),
        Phase::UpToDate => ("uptodate", ""),
        Phase::Available => ("available", ""),
        Phase::Downloading => ("downloading", ""),
        Phase::Installing => ("installing", ""),
        Phase::Failed(e) => ("failed", e.as_str()),
    };
    serde_json::json!({
        "current": current_version(),
        "latest": rel.as_ref().map(|r| r.version.clone()),
        "state": state,
        "error": error,
        "page": rel.as_ref().map(|r| r.page.clone()).unwrap_or_else(|| RELEASES_PAGE.into()),
        "selfInstall": can_self_install(),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn versions() {
        assert!(is_newer("v0.3.2", "0.3.1"));
        assert!(is_newer("0.4", "0.3.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("v0.3.1", "0.3.1"));
        assert!(!is_newer("0.3.0", "0.3.1"));
        assert!(!is_newer("", "0.3.1"));
        assert!(!is_newer("0.3.1.0", "0.3.1"));
    }
}
