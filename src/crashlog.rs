use crate::i18n::tr;
use parking_lot::Mutex;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const KEEP_SESSIONS: usize = 10;
const KEEP_CRASHES: usize = 10;
const KEEP_DUMPS: usize = 3;

static LOG: Mutex<Option<File>> = Mutex::new(None);
static SESSION_LOG: OnceLock<PathBuf> = OnceLock::new();
static MARKER: OnceLock<PathBuf> = OnceLock::new();
static THREAD_PANIC: Mutex<Option<(String, PathBuf)>> = Mutex::new(None);
static PREVIOUS: Mutex<Option<Previous>> = Mutex::new(None);

#[derive(Clone, Debug)]
pub struct Previous {
    pub when: String,
    pub log: PathBuf,
    pub crash: Option<PathBuf>,
    pub summary: String,
}

pub fn logs_dir() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var("LOCALAPPDATA").map(|d| PathBuf::from(d).join("FerroMix")).unwrap_or_else(|_| PathBuf::from("."))
    } else {
        std::env::var("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".local").join("state"))
            .join("ferromix")
    };
    base.join("logs")
}

fn stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string()
}

fn prune(dir: &Path, prefix: &str, ext: &str, keep: usize) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| {
            r.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let n = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    n.starts_with(prefix) && n.ends_with(ext)
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    if files.len() > keep {
        for f in &files[..files.len() - keep] {
            let _ = std::fs::remove_file(f);
        }
    }
}

const EVENT_LABELS: [&str; 6] = ["Ошибка программы:", "Program error:", "Исключение Windows:", "Windows exception:", "Сигнал:", "Signal:"];

fn is_event(l: &str) -> bool {
    EVENT_LABELS.iter().any(|p| l.starts_with(p))
}

fn header(title: &str) -> String {
    let args: Vec<String> = std::env::args().skip(1).collect();
    format!(
        "FerroMix {} — {title}\n{} {}\n{} {} {}\nPID: {}\n{} {}\n",
        env!("CARGO_PKG_VERSION"),
        tr("Время:", "Time:"),
        now(),
        tr("Система:", "System:"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::process::id(),
        tr("Параметры запуска:", "Arguments:"),
        args.join(" ")
    )
}

fn crash_title() -> &'static str {
    tr("отчёт о сбое", "crash report")
}

fn session_line() -> String {
    format!("{} {}", tr("Журнал сеанса:", "Session log:"), session_log().map(|p| p.display().to_string()).unwrap_or_default())
}

fn gpu_line() -> String {
    format!("{} {}", tr("Видеокарта:", "Graphics card:"), crate::gpu::active())
}

pub fn write(line: &str) {
    if let Some(f) = LOG.lock().as_mut() {
        let _ = writeln!(f, "{} {line}", now());
        let _ = f.flush();
    }
}

pub fn session_log() -> Option<PathBuf> {
    SESSION_LOG.get().cloned()
}

pub fn thread_panic() -> Option<(String, PathBuf)> {
    THREAD_PANIC.lock().clone()
}

pub fn previous() -> Option<Previous> {
    PREVIOUS.lock().clone()
}

pub fn dismiss_previous() {
    *PREVIOUS.lock() = None;
}

fn alive(pid: u32) -> bool {
    let Ok(mut sys) = sysinfo::System::new() else { return false };
    let p = sysinfo::Pid::from_u32(pid);
    sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[p]), true);
    sys.process(p).is_some()
}

fn find_previous(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut found: Option<Previous> = None;
    for e in rd.flatten() {
        let path = e.path();
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let Some(pid) = name.strip_prefix("session-").and_then(|n| n.strip_suffix(".run")).and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        if pid == std::process::id() || alive(pid) {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        let mut lines = text.lines();
        let log = PathBuf::from(lines.next().unwrap_or_default());
        let when = lines.next().unwrap_or_default().to_string();
        let mut crashes: Vec<(PathBuf, String)> = Vec::new();
        for c in std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default() {
            let n = c.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if !(n.starts_with("crash-") && n.ends_with(&format!("-{pid}.log"))) {
                continue;
            }
            let t = std::fs::read_to_string(&c).unwrap_or_default();
            match t.lines().find(|l| is_event(l)) {
                Some(l) => crashes.push((c, l.to_string())),
                None => {
                    let _ = std::fs::remove_file(&c);
                }
            }
        }
        crashes.sort();
        let (crash, summary) = match crashes.pop() {
            Some((c, s)) => (Some(c), s),
            None => (None, String::new()),
        };
        let p = Previous { when, log, crash, summary };
        if found.as_ref().is_none_or(|f| p.when > f.when) {
            found = Some(p);
        }
    }
    *PREVIOUS.lock() = found;
}

fn crash_path(dir: &Path) -> PathBuf {
    dir.join(format!("crash-{}-{}.log", stamp(), std::process::id()))
}

fn install_panic_hook(dir: PathBuf) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current().name().unwrap_or("main").to_string();
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "?".into());
        let loc = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
        let bt = std::backtrace::Backtrace::force_capture();
        let path = crash_path(&dir);
        let text = format!(
            "{}{} {msg}\n{} {thread}\n{} {loc}\n{}\n{}\n\n{} {}\n\n{}\n{bt}\n",
            header(crash_title()),
            tr("Ошибка программы:", "Program error:"),
            tr("Поток:", "Thread:"),
            tr("Место в коде:", "Location:"),
            gpu_line(),
            session_line(),
            tr("Что делать:", "What to do:"),
            tr(
                "сохраните проект, перезапустите FerroMix и отправьте этот файл разработчику.",
                "save the project, restart FerroMix and send this file to the developer."
            ),
            tr("Стек вызовов:", "Backtrace:")
        );
        let _ = std::fs::write(&path, &text);
        write(&trf!(
            "ОШИБКА ПРОГРАММЫ в потоке {thread}: {msg} ({loc}) — отчёт: {}",
            "PROGRAM ERROR in thread {thread}: {msg} ({loc}) — report: {}",
            path.display()
        ));
        if thread != "main" {
            *THREAD_PANIC.lock() = Some((format!("{thread}: {msg}"), path));
        }
        default(info);
    }));
}

pub fn init_gui() {
    let dir = logs_dir();
    let _ = std::fs::create_dir_all(&dir);
    prune(&dir, "ferromix-", ".log", KEEP_SESSIONS - 1);
    prune(&dir, "crash-", ".log", KEEP_CRASHES);
    prune(&dir, "crash-", ".dmp", KEEP_DUMPS);
    find_previous(&dir);
    let path = dir.join(format!("ferromix-{}.log", stamp()));
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = write!(f, "{}", header(tr("журнал сеанса", "session log")));
        *LOG.lock() = Some(f);
        let _ = SESSION_LOG.set(path.clone());
    }
    let marker = dir.join(format!("session-{}.run", std::process::id()));
    let _ = std::fs::write(&marker, format!("{}\n{}\n", path.display(), now()));
    let _ = MARKER.set(marker);
    install_panic_hook(dir.clone());
    native::install(&dir);
    if let Some(p) = previous() {
        write(&trf!(
            "Предыдущий запуск ({}) завершился аварийно: {} {}",
            "The previous session ({}) ended unexpectedly: {} {}",
            p.when,
            p.crash.as_ref().map(|c| c.display().to_string()).unwrap_or_else(|| p.log.display().to_string()),
            p.summary
        ));
    }
}

pub fn clean_exit() {
    write(tr("Выход из программы", "Program closed"));
    if let Some(m) = MARKER.get() {
        let _ = std::fs::remove_file(m);
    }
}

pub fn open_folder(path: &Path) {
    let target = if path.is_file() { path.parent().unwrap_or(path) } else { path };
    #[cfg(windows)]
    let r = if path.is_file() {
        std::process::Command::new("explorer.exe").arg(format!("/select,{}", path.display())).spawn()
    } else {
        std::process::Command::new("explorer.exe").arg(target).spawn()
    };
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(target).spawn();
    let _ = r;
}

#[cfg(windows)]
mod native {
    use crate::i18n::tr;
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, HMODULE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CREATE_ALWAYS, CreateFileW, FILE_ATTRIBUTE_NORMAL};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        EXCEPTION_POINTERS, MINIDUMP_EXCEPTION_INFORMATION, MiniDumpNormal, MiniDumpWithIndirectlyReferencedMemory,
        MiniDumpWithThreadInfo, MiniDumpWriteDump, SetUnhandledExceptionFilter,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId};

    static DIR: OnceLock<PathBuf> = OnceLock::new();

    fn code_name(code: u32) -> &'static str {
        match code {
            0xC0000005 => tr("нарушение доступа к памяти", "memory access violation"),
            0xC0000135 => tr("не найдена DLL", "DLL not found"),
            0xC000001D => tr("недопустимая инструкция процессора", "illegal CPU instruction"),
            0xC0000094 => tr("деление на ноль", "division by zero"),
            0xC00000FD => tr("переполнение стека", "stack overflow"),
            0xC0000409 => tr("повреждение стека", "stack buffer overrun"),
            0xC0000374 => tr("повреждение кучи", "heap corruption"),
            0x80000003 => tr("точка останова", "breakpoint"),
            0xE06D7363 => tr("исключение C++ в сторонней библиотеке", "C++ exception in a third-party library"),
            _ => tr("неизвестный код", "unknown code"),
        }
    }

    fn is_gpu_driver(module: &str) -> bool {
        let m = module.to_lowercase();
        ["ig9icd", "ig7icd", "ig75icd", "igvk", "igd10", "igd12", "igdumd", "igxelp", "igc64", "nvoglv", "nvwgf2", "nvd3dum", "nvgpucomp", "nvlddmkm", "vulkan-1", "atio6", "atig6", "aticfx", "amdvlk", "amdxc", "amdxx", "amd_ags", "d3d12core", "dxgi.dll", "opengl32"]
            .iter()
            .any(|d| m.contains(d))
    }

    fn advice(module: &str) -> &'static str {
        if is_gpu_driver(module) {
            tr(
                "сбой в видеодрайвере. Обновите драйвер видеокарты (FerroMix-install-deps.cmd поможет) или выберите другую графику: Настройки → Параметры → Графика (DirectX 12 / OpenGL).",
                "crash in the graphics driver. Update the graphics driver (FerroMix-install-deps.cmd helps) or choose another renderer: Settings → Options → Graphics (DirectX 12 / OpenGL).",
            )
        } else if module.to_lowercase().contains("gst") {
            tr(
                "сбой в модуле GStreamer. Переустановите FerroMix; если повторяется — отправьте этот файл и файл .dmp разработчику.",
                "crash in a GStreamer module. Reinstall FerroMix; if it happens again, send this file and the .dmp file to the developer.",
            )
        } else {
            tr(
                "перезапустите FerroMix; если повторяется — отправьте этот файл и файл .dmp разработчику.",
                "restart FerroMix; if it happens again, send this file and the .dmp file to the developer.",
            )
        }
    }

    fn module_of(addr: *const core::ffi::c_void) -> String {
        unsafe {
            let mut m: HMODULE = std::ptr::null_mut();
            let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
            if GetModuleHandleExW(flags, addr as *const u16, &mut m) == 0 {
                return "?".into();
            }
            let mut buf = [0u16; 520];
            let n = GetModuleFileNameW(m, buf.as_mut_ptr(), buf.len() as u32) as usize;
            let name = String::from_utf16_lossy(&buf[..n]);
            format!("{name} +0x{:x}", addr as usize - m as usize)
        }
    }

    fn wide(p: &Path) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    static ENTERED: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
        if ENTERED.swap(true, Ordering::SeqCst) {
            return 0;
        }
        let Some(dir) = DIR.get() else { return 0 };
        let (code, addr) = unsafe {
            let rec = (*info).ExceptionRecord;
            if rec.is_null() { (0u32, std::ptr::null()) } else { ((*rec).ExceptionCode as u32, (*rec).ExceptionAddress as *const _) }
        };
        let module = module_of(addr);
        let base = super::crash_path(dir);
        let dump = base.with_extension("dmp");
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        let text = format!(
            "{}{} 0x{code:08X} ({})\n{} {addr:p}\n{} {module}\n{} {thread}\n{}\n{}\n\n{} {}\n",
            super::header(super::crash_title()),
            tr("Исключение Windows:", "Windows exception:"),
            code_name(code),
            tr("Адрес:", "Address:"),
            tr("Модуль:", "Module:"),
            tr("Поток:", "Thread:"),
            super::gpu_line(),
            super::session_line(),
            tr("Что делать:", "What to do:"),
            advice(&module),
        );
        let _ = std::fs::write(&base, &text);
        super::write(&trf!(
            "СБОЙ 0x{code:08X} ({}) в {module} — отчёт: {}",
            "CRASH 0x{code:08X} ({}) in {module} — report: {}",
            code_name(code),
            base.display()
        ));
        let mut dumped = false;
        unsafe {
            let name = wide(&dump);
            let h = CreateFileW(name.as_ptr(), GENERIC_WRITE, 0, std::ptr::null(), CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, std::ptr::null_mut());
            if h != INVALID_HANDLE_VALUE {
                let ex = MINIDUMP_EXCEPTION_INFORMATION { ThreadId: GetCurrentThreadId(), ExceptionPointers: info as *mut _, ClientPointers: 0 };
                dumped = MiniDumpWriteDump(
                    GetCurrentProcess(),
                    GetCurrentProcessId(),
                    h,
                    MiniDumpNormal | MiniDumpWithThreadInfo | MiniDumpWithIndirectlyReferencedMemory,
                    &ex,
                    std::ptr::null(),
                    std::ptr::null(),
                ) != 0;
                CloseHandle(h);
            }
        }
        if dumped {
            let _ = std::fs::write(&base, format!("{text}{} {}\n", tr("Дамп памяти:", "Memory dump:"), dump.display()));
        } else {
            let _ = std::fs::remove_file(&dump);
        }
        0
    }

    pub fn install(dir: &Path) {
        let _ = DIR.set(dir.to_path_buf());
        unsafe {
            SetUnhandledExceptionFilter(Some(filter));
        }
    }
}

#[cfg(unix)]
mod native {
    use crate::i18n::tr;
    use std::path::Path;
    use std::sync::OnceLock;

    static FD: OnceLock<i32> = OnceLock::new();
    static LINES: OnceLock<Vec<(i32, Vec<u8>)>> = OnceLock::new();
    static mut OLD: [Option<libc::sigaction>; 32] = [None; 32];
    const SIGNALS: [i32; 5] = [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGABRT];

    fn describe(s: i32) -> String {
        let (name, what) = match s {
            libc::SIGSEGV => ("SIGSEGV", tr("ошибка доступа к памяти", "memory access error")),
            libc::SIGBUS => ("SIGBUS", tr("ошибка шины", "bus error")),
            libc::SIGILL => ("SIGILL", tr("недопустимая инструкция процессора", "illegal CPU instruction")),
            libc::SIGFPE => ("SIGFPE", tr("арифметическая ошибка", "arithmetic error")),
            _ => ("SIGABRT", tr("аварийное завершение", "abort")),
        };
        format!(
            "{} {name} ({what})\n\n{} {}\n",
            tr("Сигнал:", "Signal:"),
            tr("Что делать:", "What to do:"),
            tr(
                "перезапустите FerroMix; подробности — coredumpctl info ferromix. Если повторяется — отправьте этот файл разработчику.",
                "restart FerroMix; details — coredumpctl info ferromix. If it happens again, send this file to the developer."
            )
        )
    }

    extern "C" fn handler(sig: i32, info: *mut libc::siginfo_t, ctx: *mut libc::c_void) {
        if let (Some(&fd), Some(lines)) = (FD.get(), LINES.get())
            && let Some((_, line)) = lines.iter().find(|(s, _)| *s == sig)
        {
            unsafe {
                let _ = libc::write(fd, line.as_ptr() as *const _, line.len());
            }
        }
        unsafe {
            let old = (*std::ptr::addr_of!(OLD))[sig as usize];
            match old {
                Some(o) if o.sa_sigaction != libc::SIG_DFL && o.sa_sigaction != libc::SIG_IGN => {
                    if o.sa_flags & libc::SA_SIGINFO != 0 {
                        let f: extern "C" fn(i32, *mut libc::siginfo_t, *mut libc::c_void) = std::mem::transmute(o.sa_sigaction);
                        f(sig, info, ctx);
                    } else {
                        let f: extern "C" fn(i32) = std::mem::transmute(o.sa_sigaction);
                        f(sig);
                    }
                }
                _ => {}
            }
            libc::signal(sig, libc::SIG_DFL);
            libc::raise(sig);
        }
    }

    pub fn install(dir: &Path) {
        use std::os::fd::IntoRawFd;
        let path = super::crash_path(dir);
        let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else { return };
        let _ = std::io::Write::write_all(
            &mut f,
            format!("{}{}\n", super::header(super::crash_title()), super::session_line()).as_bytes(),
        );
        let _ = LINES.set(SIGNALS.iter().map(|&s| (s, describe(s).into_bytes())).collect());
        let _ = FD.set(f.into_raw_fd());
        SIGNAL_FILE.set(path).ok();
        unsafe {
            for s in SIGNALS {
                let mut act: libc::sigaction = std::mem::zeroed();
                act.sa_sigaction = handler as *const () as usize;
                act.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
                libc::sigemptyset(&mut act.sa_mask);
                let mut old: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(s, &act, &mut old) == 0 {
                    (*std::ptr::addr_of_mut!(OLD))[s as usize] = Some(old);
                }
            }
        }
    }

    pub static SIGNAL_FILE: OnceLock<std::path::PathBuf> = OnceLock::new();

    pub fn cleanup() {
        if let Some(p) = SIGNAL_FILE.get() {
            let t = std::fs::read_to_string(p).unwrap_or_default();
            if !t.lines().any(super::is_event) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

#[cfg(not(any(windows, unix)))]
mod native {
    pub fn install(_dir: &std::path::Path) {}
}

pub fn finish() {
    #[cfg(unix)]
    native::cleanup();
    clean_exit();
}
