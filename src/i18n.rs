//! English and Thai. Each piece of text keeps both languages side by side where it's used:
//! `t("Paste", "วาง")`. The language is global so messages built on worker threads (download
//! errors, install progress) come out in the chosen language too.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Lang {
    En,
    Th,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn get() -> Lang {
    if CURRENT.load(Ordering::Relaxed) == Lang::Th as u8 { Lang::Th } else { Lang::En }
}

/// The text for the current language.
pub fn t(en: &'static str, th: &'static str) -> &'static str {
    match get() {
        Lang::En => en,
        Lang::Th => th,
    }
}

/// Same for text with values in it, where word order differs between the languages.
pub fn tf(en: String, th: String) -> String {
    match get() {
        Lang::En => en,
        Lang::Th => th,
    }
}

/// Thai when Windows' display language is Thai, otherwise English.
pub fn system_default() -> Lang {
    #[cfg(windows)]
    {
        // Primary language id of the UI language; LANG_THAI is 0x1E.
        let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
        if id & 0x3ff == 0x1e {
            return Lang::Th;
        }
    }
    Lang::En
}
