use crate::compositor::Frame;
use crate::i18n::tr;
use crate::input::{InputRuntime, PresentSpec};
use anyhow::{Result, anyhow, bail};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub const DOC_EXTS: [&str; 19] = [
    "pdf", "ppt", "pptx", "pptm", "pps", "ppsx", "ppsm", "pot", "potx", "odp", "key", "doc", "docx", "odt", "rtf", "xls", "xlsx",
    "ods", "txt",
];
pub const PPT_EXTS: [&str; 8] = ["ppt", "pptx", "pptm", "pps", "ppsx", "ppsm", "pot", "potx"];
pub const IMAGE_EXTS: [&str; 7] = ["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif"];

#[derive(Clone)]
enum Slide {
    Pdf { file: PathBuf, page: u32 },
    Image(PathBuf),
    Web(String),
}

impl Slide {
    fn is_web(&self) -> bool {
        matches!(self, Slide::Web(_))
    }
}

struct Cached {
    frame: Frame,
    at: Instant,
}

fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| p.display().to_string())
}

pub fn is_url(s: &str) -> bool {
    let l = s.trim().to_lowercase();
    l.starts_with("http://") || l.starts_with("https://") || l.starts_with("www.") || l.starts_with("file://")
}

fn normalize_url(s: &str) -> String {
    let s = s.trim();
    if s.to_lowercase().starts_with("www.") { format!("https://{s}") } else { s.to_string() }
}

fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|x| x.1).unwrap_or(url);
    rest.split(['/', '?', '#']).next().unwrap_or(rest).to_string()
}

fn exe_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        v.push(dir.clone());
        if let Some(root) = dir.parent() {
            v.push(root.join("poppler").join("bin"));
            v.push(root.join("poppler").join("Library").join("bin"));
        }
    }
    v
}

fn locate(names: &[&str], extra: &[PathBuf]) -> Option<PathBuf> {
    let suffix = if cfg!(windows) { ".exe" } else { "" };
    let mut dirs: Vec<PathBuf> = exe_dirs();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    for n in names {
        for d in &dirs {
            let p = d.join(format!("{n}{suffix}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    extra.iter().find(|p| p.is_file()).cloned()
}

fn program_files() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(|k| std::env::var_os(k).map(PathBuf::from))
        .collect()
}

fn soffice() -> Option<PathBuf> {
    let extra: Vec<PathBuf> = program_files().iter().map(|p| p.join("LibreOffice").join("program").join("soffice.exe")).collect();
    locate(&["soffice", "libreoffice"], &extra)
}

enum Browser {
    Chromium(PathBuf),
    Firefox(PathBuf),
}

fn browser() -> Option<Browser> {
    if let Some(p) = std::env::var_os("FERROMIX_BROWSER").map(PathBuf::from).filter(|p| p.is_file()) {
        let n = file_name(&p).to_lowercase();
        return Some(if n.contains("firefox") { Browser::Firefox(p) } else { Browser::Chromium(p) });
    }
    let mut extra = Vec::new();
    for base in program_files() {
        extra.push(base.join("Microsoft").join("Edge").join("Application").join("msedge.exe"));
        extra.push(base.join("Google").join("Chrome").join("Application").join("chrome.exe"));
        extra.push(base.join("Chromium").join("Application").join("chrome.exe"));
    }
    let chromium = [
        "chromium",
        "chromium-browser",
        "google-chrome-stable",
        "google-chrome",
        "microsoft-edge-stable",
        "microsoft-edge",
        "brave-browser",
        "brave",
        "msedge",
        "chrome",
    ];
    if let Some(p) = locate(&chromium, &extra) {
        return Some(Browser::Chromium(p));
    }
    let ff: Vec<PathBuf> = program_files().iter().map(|p| p.join("Mozilla Firefox").join("firefox.exe")).collect();
    locate(&["firefox"], &ff).map(Browser::Firefox)
}

fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
}

fn run(cmd: &mut Command, timeout: Duration, rt: &InputRuntime) -> Result<()> {
    let mut child = quiet(cmd).spawn()?;
    let start = Instant::now();
    loop {
        if let Some(st) = child.try_wait()? {
            if st.success() {
                return Ok(());
            }
            bail!("{st}");
        }
        if start.elapsed() > timeout || rt.closed.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("timeout");
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn pdf_pages(pdf: &Path) -> Result<u32> {
    let tool = locate(&["pdfinfo"], &[]).ok_or_else(|| anyhow!(no_poppler()))?;
    let mut cmd = Command::new(tool);
    cmd.arg(pdf);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.stdin(Stdio::null()).stderr(Stdio::null()).output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .find_map(|l| l.strip_prefix("Pages:").and_then(|n| n.trim().parse().ok()))
        .ok_or_else(|| anyhow!("pdfinfo: {}", file_name(pdf)))
}

fn no_poppler() -> &'static str {
    tr(
        "не найден pdftoppm/pdfinfo (Poppler): установите пакет poppler",
        "pdftoppm/pdfinfo (Poppler) nicht gefunden: bitte Poppler installieren", "pdftoppm/pdfinfo (Poppler) not found: please install Poppler",
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PptEngine {
    PowerPoint,
    LibreOffice,
    None,
}

pub fn ppt_engine() -> PptEngine {
    static E: std::sync::OnceLock<PptEngine> = std::sync::OnceLock::new();
    *E.get_or_init(|| {
        if has_powerpoint() {
            PptEngine::PowerPoint
        } else if soffice().is_some() {
            PptEngine::LibreOffice
        } else {
            PptEngine::None
        }
    })
}

#[cfg(windows)]
fn has_powerpoint() -> bool {
    let mut cmd = Command::new("reg");
    cmd.args(["query", r"HKCR\PowerPoint.Application\CLSID"]);
    quiet(&mut cmd).status().is_ok_and(|s| s.success())
}

#[cfg(not(windows))]
fn has_powerpoint() -> bool {
    false
}

const PPT_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$app = New-Object -ComObject PowerPoint.Application
$p = $null
try {
    $p = $app.Presentations.Open($env:FMX_PPT_IN, -1, 0, 0)
    $w = [int]$env:FMX_PPT_W
    $h = [int]([math]::Round($w * $p.PageSetup.SlideHeight / $p.PageSetup.SlideWidth))
    $n = 0
    foreach ($s in $p.Slides) {
        if ($s.SlideShowTransition.Hidden -eq -1) { continue }
        $n++
        $s.Export((Join-Path $env:FMX_PPT_OUT ('slide{0:D4}.png' -f $n)), 'PNG', $w, $h)
    }
} finally {
    if ($p) { $p.Close() }
    if ($app.Presentations.Count -eq 0) { $app.Quit() }
    [void][Runtime.InteropServices.Marshal]::ReleaseComObject($app)
}
"#;

fn export_powerpoint(file: &Path, tmp: &Path, w: u32, rt: &InputRuntime) -> Result<Vec<PathBuf>> {
    let out = tmp.join(format!("ppt{}", next_id()));
    std::fs::create_dir_all(&out)?;
    let abs = std::path::absolute(file)?;
    run(
        Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", PPT_SCRIPT])
            .env("FMX_PPT_IN", &abs)
            .env("FMX_PPT_OUT", &out)
            .env("FMX_PPT_W", (w * 3 / 2).max(1280).to_string()),
        Duration::from_secs(300),
        rt,
    )?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(&out)?.flatten().map(|e| e.path()).filter(|p| ext_of(p) == "png").collect();
    files.sort();
    if files.is_empty() {
        bail!("PowerPoint: {}", tr("слайды не выгружены", "keine Folien exportiert", "no slides exported"));
    }
    Ok(files)
}

fn convert_office(file: &Path, tmp: &Path, rt: &InputRuntime) -> Result<PathBuf> {
    let office = soffice().ok_or_else(|| {
        anyhow!(tr(
            "для PowerPoint/ODP/Word нужен Microsoft PowerPoint или LibreOffice (или экспортируйте файл в PDF)",
            "Für PowerPoint/ODP/Word wird Microsoft PowerPoint oder LibreOffice benötigt (oder die Datei als PDF exportieren)", "PowerPoint/ODP/Word need Microsoft PowerPoint or LibreOffice (or export the file to PDF)"
        ))
    })?;
    let out = tmp.join(format!("doc{}", next_id()));
    std::fs::create_dir_all(&out)?;
    let profile = gstreamer::glib::filename_to_uri(tmp.join("lo-profile"), None)?.to_string();
    run(
        Command::new(office)
            .arg(format!("-env:UserInstallation={profile}"))
            .args(["--headless", "--norestore", "--nolockcheck", "--convert-to", "pdf", "--outdir"])
            .arg(&out)
            .arg(file),
        Duration::from_secs(240),
        rt,
    )?;
    std::fs::read_dir(&out)?
        .flatten()
        .map(|e| e.path())
        .find(|p| ext_of(p) == "pdf")
        .ok_or_else(|| anyhow!("LibreOffice: {}", file_name(file)))
}

fn next_id() -> u64 {
    static N: AtomicU64 = AtomicU64::new(0);
    N.fetch_add(1, Ordering::SeqCst)
}

fn expand(spec: &PresentSpec, tmp: &Path, w: u32, rt: &InputRuntime, errors: &mut Vec<String>) -> Vec<(Slide, String)> {
    let mut out = Vec::new();
    for item in spec.items.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if is_url(item) {
            let url = normalize_url(item);
            let label = host_of(&url);
            out.push((Slide::Web(url), label));
            continue;
        }
        let p = PathBuf::from(item);
        if p.is_dir() {
            let mut files: Vec<PathBuf> = std::fs::read_dir(&p)
                .map(|r| r.flatten().map(|e| e.path()).filter(|f| IMAGE_EXTS.contains(&ext_of(f).as_str())).collect())
                .unwrap_or_default();
            files.sort_by_key(|f| file_name(f).to_lowercase());
            for f in files {
                let l = file_name(&f);
                out.push((Slide::Image(f), l));
            }
            continue;
        }
        if !p.is_file() {
            errors.push(format!("{}: {}", tr("не найден", "nicht gefunden", "not found"), item));
            continue;
        }
        let ext = ext_of(&p);
        if IMAGE_EXTS.contains(&ext.as_str()) {
            let l = file_name(&p);
            out.push((Slide::Image(p), l));
            continue;
        }
        if PPT_EXTS.contains(&ext.as_str()) && ppt_engine() == PptEngine::PowerPoint {
            rt.slides.lock().status = format!("PowerPoint: {} {}…", tr("экспорт", "Export", "export"), file_name(&p));
            match export_powerpoint(&p, tmp, w, rt) {
                Ok(files) => {
                    let n = files.len();
                    for (i, f) in files.into_iter().enumerate() {
                        out.push((Slide::Image(f), format!("{} · {}/{n}", file_name(&p), i + 1)));
                    }
                    continue;
                }
                Err(e) if soffice().is_none() => {
                    errors.push(format!("{}: {e:#}", file_name(&p)));
                    continue;
                }
                Err(_) => {}
            }
        }
        let pdf = if ext == "pdf" {
            Ok(p.clone())
        } else {
            rt.slides.lock().status = format!("{} {}…", tr("Конвертация", "Konvertiere", "Converting"), file_name(&p));
            convert_office(&p, tmp, rt)
        };
        match pdf.and_then(|pdf| pdf_pages(&pdf).map(|n| (pdf, n))) {
            Ok((pdf, n)) => {
                for page in 1..=n {
                    out.push((Slide::Pdf { file: pdf.clone(), page }, format!("{} · {page}/{n}", file_name(&p))));
                }
            }
            Err(e) => errors.push(format!("{}: {e:#}", file_name(&p))),
        }
    }
    out
}

fn load_png(path: &Path) -> Result<Frame> {
    let img = image::open(path)?.to_rgba8();
    let (w, h) = img.dimensions();
    Ok(Frame::new(w, h, img.into_raw()))
}

fn render(slide: &Slide, spec: &PresentSpec, tmp: &Path, w: u32, h: u32, rt: &InputRuntime) -> Result<Frame> {
    match slide {
        Slide::Image(p) => {
            let img = image::open(p)?;
            let img = if img.width() > w * 2 || img.height() > h * 2 { img.thumbnail(w * 2, h * 2) } else { img };
            let rgba = img.to_rgba8();
            let (iw, ih) = rgba.dimensions();
            Ok(Frame::new(iw, ih, rgba.into_raw()))
        }
        Slide::Pdf { file, page } => {
            let tool = locate(&["pdftoppm"], &[]).ok_or_else(|| anyhow!(no_poppler()))?;
            let prefix = tmp.join(format!("page{}", next_id()));
            run(
                Command::new(tool)
                    .args(["-png", "-singlefile", "-aa", "yes", "-aaVector", "yes"])
                    .arg("-f")
                    .arg(page.to_string())
                    .arg("-l")
                    .arg(page.to_string())
                    .arg("-scale-to-x")
                    .arg(w.to_string())
                    .arg("-scale-to-y")
                    .arg("-1")
                    .arg(file)
                    .arg(&prefix),
                Duration::from_secs(60),
                rt,
            )?;
            let png = prefix.with_extension("png");
            let f = load_png(&png);
            let _ = std::fs::remove_file(&png);
            f
        }
        Slide::Web(url) => {
            let b = browser().ok_or_else(|| {
                anyhow!(tr(
                    "для сайтов нужен Chromium, Chrome, Edge или Firefox",
                    "Für Webseiten wird Chromium, Chrome, Edge oder Firefox benötigt", "Websites need Chromium, Chrome, Edge or Firefox"
                ))
            })?;
            let page_h = h * spec.web_screens.clamp(1, 10);
            let png = tmp.join(format!("web{}.png", next_id()));
            let profile = tmp.join("browser-profile");
            let mut cmd = match b {
                Browser::Chromium(p) => {
                    let mut c = Command::new(p);
                    c.args([
                        "--headless=new",
                        "--disable-gpu",
                        "--hide-scrollbars",
                        "--mute-audio",
                        "--no-first-run",
                        "--no-default-browser-check",
                        "--disable-extensions",
                        "--force-device-scale-factor=1",
                        "--virtual-time-budget=8000",
                    ])
                    .arg(format!("--user-data-dir={}", profile.display()))
                    .arg(format!("--window-size={w},{page_h}"))
                    .arg(format!("--screenshot={}", png.display()))
                    .arg(url);
                    c
                }
                Browser::Firefox(p) => {
                    let _ = std::fs::create_dir_all(&profile);
                    let mut c = Command::new(p);
                    c.args(["--headless", "--no-remote", "--profile"])
                        .arg(&profile)
                        .arg(format!("--window-size={w},{page_h}"))
                        .arg("--screenshot")
                        .arg(&png)
                        .arg(url);
                    c
                }
            };
            run(&mut cmd, Duration::from_secs(60), rt)?;
            let f = load_png(&png);
            let _ = std::fs::remove_file(&png);
            f
        }
    }
}

fn crop(f: &Frame, y0: u32, vh: u32) -> Frame {
    let row = f.w as usize * 4;
    let s = y0 as usize * row;
    Frame::new(f.w, vh, f.data[s..s + vh as usize * row].to_vec())
}

fn message_frame(w: u32, h: u32) -> Frame {
    Frame::solid(w.max(1), h.max(1), [16, 16, 20, 255])
}

pub fn start(spec: PresentSpec, rt: Arc<InputRuntime>, out_w: u32, out_h: u32) {
    std::thread::Builder::new()
        .name("ferromix-slides".into())
        .spawn(move || worker(spec, rt, out_w.max(16), out_h.max(16)))
        .ok();
}

fn worker(spec: PresentSpec, rt: Arc<InputRuntime>, w: u32, h: u32) {
    let tmp = std::env::temp_dir().join(format!("ferromix-{}-{}", std::process::id(), next_id()));
    let _ = std::fs::create_dir_all(&tmp);
    {
        let mut c = rt.slides.lock();
        c.status = tr("Загрузка…", "Wird geladen…", "Loading…").into();
        c.auto_secs = spec.auto_secs;
        c.wrap = spec.wrap;
    }
    *rt.frame.lock() = Some(message_frame(w, h));
    let mut errors = Vec::new();
    let slides = expand(&spec, &tmp, w, &rt, &mut errors);
    {
        let mut c = rt.slides.lock();
        c.count = slides.len();
        c.labels = slides.iter().map(|s| s.1.clone()).collect();
        if c.index >= c.count {
            c.index = 0;
        }
        c.since = Instant::now();
        c.status = errors.join("; ");
    }
    if slides.is_empty() {
        let msg = if errors.is_empty() { tr("нет слайдов", "keine Folien", "no slides").to_string() } else { errors.join("; ") };
        *rt.error.lock() = Some(msg);
    }
    let mut cache: HashMap<usize, Cached> = HashMap::new();
    let mut failed: HashMap<usize, String> = HashMap::new();
    let mut shown: Option<(usize, u32, u64)> = None;
    let mut generation: u64 = 0;
    while !rt.closed.load(Ordering::SeqCst) && !slides.is_empty() {
        let (index, scroll) = {
            let mut c = rt.slides.lock();
            if c.auto_secs > 0.0 && c.since.elapsed().as_secs_f32() >= c.auto_secs {
                let before = c.index;
                c.next();
                if c.index == before {
                    c.since = Instant::now();
                }
            }
            (c.index.min(slides.len() - 1), c.scroll)
        };
        let slide = &slides[index].0;
        let stale = slide.is_web()
            && spec.web_refresh > 0
            && cache.get(&index).is_some_and(|c| c.at.elapsed().as_secs() >= spec.web_refresh as u64);
        if (!cache.contains_key(&index) && !failed.contains_key(&index)) || stale {
            if !stale {
                rt.slides.lock().status = format!("{} {}…", tr("Загрузка", "Lade", "Loading"), slides[index].1);
            }
            match render(slide, &spec, &tmp, w, h, &rt) {
                Ok(f) => {
                    cache.insert(index, Cached { frame: f, at: Instant::now() });
                    generation += 1;
                    rt.slides.lock().status = errors.join("; ");
                }
                Err(e) => {
                    let msg = format!("{}: {e:#}", slides[index].1);
                    rt.slides.lock().status = msg.clone();
                    failed.insert(index, msg);
                }
            }
            continue;
        }
        if let Some(c) = cache.get(&index) {
            let key = (index, (scroll * 10000.0) as u32, generation);
            if shown != Some(key) {
                let f = &c.frame;
                let vh = ((f.w as f64) * h as f64 / w as f64).round() as u32;
                let scrollable = vh > 0 && f.h > vh + vh / 50 && (slide.is_web() || spec.fit_width);
                let out = if scrollable {
                    let y0 = ((f.h - vh) as f32 * scroll).round() as u32;
                    crop(f, y0.min(f.h - vh), vh)
                } else {
                    f.clone()
                };
                {
                    let mut ctl = rt.slides.lock();
                    ctl.can_scroll = scrollable;
                    ctl.scroll_step = if scrollable { (vh as f32 * 0.5 / (f.h - vh) as f32).min(1.0) } else { 1.0 };
                }
                *rt.frame.lock() = Some(out);
                shown = Some(key);
            }
        } else if let Some(msg) = failed.get(&index) {
            let key = (index, u32::MAX, generation);
            if shown != Some(key) {
                *rt.frame.lock() = Some(message_frame(w, h));
                rt.slides.lock().status = msg.clone();
                shown = Some(key);
            }
        }
        cache.retain(|i, _| i.abs_diff(index) <= 3);
        let ahead = index + 1;
        if ahead < slides.len() && !cache.contains_key(&ahead) && !failed.contains_key(&ahead) && !slides[ahead].0.is_web() {
            if let Ok(f) = render(&slides[ahead].0, &spec, &tmp, w, h, &rt) {
                cache.insert(ahead, Cached { frame: f, at: Instant::now() });
            }
            continue;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
