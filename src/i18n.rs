use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    #[default]
    De,
    En,
    Ru,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::De, Lang::En, Lang::Ru];

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::De => "Deutsch",
            Lang::En => "English",
            Lang::Ru => "Русский",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::De => "de",
            Lang::En => "en",
            Lang::Ru => "ru",
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::En,
        2 => Lang::Ru,
        _ => Lang::De,
    }
}

pub fn tr(ru: &'static str, de: &'static str, en: &'static str) -> &'static str {
    match current() {
        Lang::De => de,
        Lang::En => en,
        Lang::Ru => ru,
    }
}

macro_rules! trf {
    ($ru:tt, $de:tt, $en:tt $(, $a:expr)* $(,)?) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::De => format!($de $(, $a)*),
            $crate::i18n::Lang::En => format!($en $(, $a)*),
            $crate::i18n::Lang::Ru => format!($ru $(, $a)*),
        }
    };
}
