use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;
use std::sync::OnceLock;

pub const RENDERERS: [&str; 4] = ["auto", "vulkan", "dx12", "opengl"];

static ACTIVE: OnceLock<String> = OnceLock::new();

pub fn set_active(info: &wgpu::AdapterInfo) {
    let _ = ACTIVE.set(format!("{} — {}", backend_name(info.backend), info.name));
}

pub fn active() -> String {
    ACTIVE.get().cloned().unwrap_or_default()
}

pub fn backend_name(b: wgpu::Backend) -> &'static str {
    match b {
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Dx12 => "DirectX 12",
        wgpu::Backend::Metal => "Metal",
        wgpu::Backend::Gl => "OpenGL",
        wgpu::Backend::BrowserWebGpu => "WebGPU",
        _ => "?",
    }
}

fn device_type(t: wgpu::DeviceType) -> &'static str {
    match t {
        wgpu::DeviceType::DiscreteGpu => "discrete",
        wgpu::DeviceType::IntegratedGpu => "integrated",
        wgpu::DeviceType::VirtualGpu => "virtual",
        wgpu::DeviceType::Cpu => "cpu",
        wgpu::DeviceType::Other => "other",
    }
}

fn adapters(backends: wgpu::Backends) -> Vec<wgpu::AdapterInfo> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        flags: wgpu::InstanceFlags::empty(),
        backend_options: wgpu::BackendOptions::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        display: None,
    });
    pollster::block_on(instance.enumerate_adapters(backends)).iter().map(|a| a.get_info()).collect()
}

fn hardware(backends: wgpu::Backends) -> bool {
    adapters(backends).iter().any(|a| a.device_type != wgpu::DeviceType::Cpu)
}

fn requested() -> String {
    std::env::var("FERROMIX_RENDERER")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| crate::preset::load_settings().renderer)
        .trim()
        .to_lowercase()
}

pub fn choose_backends() -> wgpu::Backends {
    if let Some(b) = wgpu::Backends::from_env() {
        return b;
    }
    match requested().as_str() {
        "vulkan" => wgpu::Backends::VULKAN,
        "dx12" if cfg!(windows) => wgpu::Backends::DX12,
        "opengl" | "gl" => wgpu::Backends::GL,
        _ => {
            if hardware(wgpu::Backends::VULKAN) {
                wgpu::Backends::VULKAN
            } else if cfg!(windows) && hardware(wgpu::Backends::DX12) {
                wgpu::Backends::DX12
            } else if cfg!(target_os = "macos") {
                wgpu::Backends::METAL
            } else {
                wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::GL
            }
        }
    }
}

pub fn configuration() -> WgpuConfiguration {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = choose_backends();
    WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(setup), ..Default::default() }
}

pub fn info_json() -> String {
    let list = |b: wgpu::Backends| -> Vec<serde_json::Value> {
        adapters(b)
            .iter()
            .map(|a| {
                serde_json::json!({
                    "name": a.name,
                    "type": device_type(a.device_type),
                    "vendor": format!("0x{:04x}", a.vendor),
                    "driver": a.driver,
                    "driverInfo": a.driver_info,
                })
            })
            .collect()
    };
    let vulkan = list(wgpu::Backends::VULKAN);
    let dx12 = if cfg!(windows) { list(wgpu::Backends::DX12) } else { Vec::new() };
    let hw = |v: &[serde_json::Value]| v.iter().any(|a| a["type"] != "cpu");
    let chosen = choose_backends();
    let renderer = if chosen == wgpu::Backends::VULKAN {
        "vulkan"
    } else if chosen == wgpu::Backends::DX12 {
        "dx12"
    } else if chosen == wgpu::Backends::GL {
        "opengl"
    } else if chosen == wgpu::Backends::METAL {
        "metal"
    } else {
        "auto"
    };
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "vulkan": hw(&vulkan),
        "dx12": hw(&dx12),
        "renderer": renderer,
        "adapters": { "vulkan": vulkan, "dx12": dx12 },
    })
    .to_string()
}

pub fn run_info(out: Option<&str>) -> i32 {
    let json = info_json();
    match out {
        Some(path) => match std::fs::write(path, &json) {
            Ok(()) => 0,
            Err(_) => 1,
        },
        None => {
            println!("{json}");
            0
        }
    }
}
