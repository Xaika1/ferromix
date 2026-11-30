use crate::i18n::tr;
use crate::studio::{Preset, Settings};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub fn config_dir() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."))
    } else {
        std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".config"))
    };
    base.join("ferromix")
}

fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn load_settings() -> Settings {
    std::fs::read_to_string(settings_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_settings(s: &Settings) {
    let _ = std::fs::create_dir_all(config_dir());
    if let Ok(t) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(settings_path(), t);
    }
}

pub fn save_preset(path: &Path, p: &Preset) -> Result<()> {
    let t = serde_json::to_string_pretty(p)?;
    std::fs::write(path, t).with_context(|| trf!("не удалось записать {}", "{} konnte nicht geschrieben werden", "could not write {}", path.display()))
}

pub fn load_preset(path: &Path) -> Result<Preset> {
    let t = std::fs::read_to_string(path).with_context(|| trf!("не удалось прочитать {}", "{} konnte nicht gelesen werden", "could not read {}", path.display()))?;
    serde_json::from_str(&t).context(tr("файл проекта повреждён", "Projektdatei ist beschädigt", "project file is corrupted"))
}
