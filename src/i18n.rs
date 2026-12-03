use serde::{Deserialize, Deserializer, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Serialize, PartialEq, Eq, Debug)]
pub enum Lang {
    Ru,
    En,
}

impl Default for Lang {
    fn default() -> Self {
        system()
    }
}

impl<'de> Deserialize<'de> for Lang {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Ok(match s.to_lowercase().as_str() {
            "ru" => Lang::Ru,
            "en" => Lang::En,
            _ => system(),
        })
    }
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Ru, Lang::En];

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Ru => "Русский",
            Lang::En => "English",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
        }
    }
}

#[cfg(windows)]
fn system_locale() -> String {
    let mut buf = [0u16; 85];
    let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 1 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize - 1])
}

#[cfg(not(windows))]
fn system_locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default()
}

pub fn system() -> Lang {
    if system_locale().to_lowercase().starts_with("ru") { Lang::Ru } else { Lang::En }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::En,
        _ => Lang::Ru,
    }
}

pub fn tr(ru: &'static str, en: &'static str) -> &'static str {
    match current() {
        Lang::Ru => ru,
        Lang::En => en,
    }
}

macro_rules! trf {
    ($ru:tt, $en:tt $(, $a:expr)* $(,)?) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::Ru => format!($ru $(, $a)*),
            $crate::i18n::Lang::En => format!($en $(, $a)*),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::Lang;

    #[test]
    fn old_german_setting_keeps_other_settings() {
        let s: crate::studio::Settings = serde_json::from_str(r#"{"language":"De","api_port":9999,"fps":50}"#).unwrap();
        assert_eq!(s.api_port, 9999);
        assert_eq!(s.fps, 50);
        assert_eq!(s.language, super::system());
        let r: Lang = serde_json::from_str(r#""Ru""#).unwrap();
        assert_eq!(r, Lang::Ru);
        let e: Lang = serde_json::from_str(r#""En""#).unwrap();
        assert_eq!(e, Lang::En);
    }
}
