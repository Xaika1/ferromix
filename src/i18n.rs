use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    #[default]
    De,
    Ru,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::De, Lang::Ru];

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::De => "Deutsch",
            Lang::Ru => "Русский",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::De => "de",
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
        1 => Lang::Ru,
        _ => Lang::De,
    }
}

pub fn is_de() -> bool {
    current() == Lang::De
}

pub fn tr(ru: &'static str, de: &'static str) -> &'static str {
    if is_de() { de } else { ru }
}

macro_rules! trf {
    ($ru:tt, $de:tt $(, $a:expr)* $(,)?) => {
        if $crate::i18n::is_de() { format!($de $(, $a)*) } else { format!($ru $(, $a)*) }
    };
}
