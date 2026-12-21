use std::{env, fs, io, path::PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Lang {
    Fr,
    En,
}

impl Lang {
    pub fn from_locale(locale: &str) -> Option<Self> {
        match locale.split(['_', '-', '.', '@']).next()?.to_ascii_lowercase().as_str() {
            "fr" => Some(Self::Fr),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    fn system() -> Self {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter()
            .filter_map(|key| env::var(key).ok()).find(|value| !value.is_empty());
        // GNU LANGUAGE only overrides a locale with translation enabled.
        if locale.as_deref().is_some_and(|s| matches!(s.split('.').next(), Some("C" | "POSIX"))) {
            return Self::En;
        }
        env::var("LANGUAGE").ok().and_then(|s| s.split(':').find_map(Self::from_locale))
            .or_else(|| locale.as_deref().and_then(Self::from_locale)).unwrap_or(Self::En)
    }

    pub const fn text<'a>(self, fr: &'a str, en: &'a str) -> &'a str {
        match self { Self::Fr => fr, Self::En => en }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Preference {
    System,
    Fr,
    En,
}

impl Preference {
    fn path() -> PathBuf {
        gtk::glib::user_config_dir().join("rustout/language")
    }

    fn parse(value: &str) -> Self {
        match value.trim() {
            "fr" => Self::Fr,
            "en" => Self::En,
            _ => Self::System,
        }
    }

    pub fn load() -> Self {
        fs::read_to_string(Self::path()).map_or(Self::System, |value| Self::parse(&value))
    }

    pub fn save(self) -> io::Result<()> {
        self.save_at(Self::path())
    }

    fn save_at(self, path: PathBuf) -> io::Result<()> {
        let dir = path.parent().expect("preference directory");
        fs::create_dir_all(dir)?;
        gtk::glib::file_set_contents(&path, format!("{}\n", self.id()).as_bytes())
            .map_err(io::Error::other)
    }

    pub const fn id(self) -> &'static str {
        match self { Self::System => "system", Self::Fr => "fr", Self::En => "en" }
    }

    pub fn from_id(id: &str) -> Self {
        Self::parse(id)
    }

    pub fn language(self) -> Lang {
        match self { Self::System => Lang::system(), Self::Fr => Lang::Fr, Self::En => Lang::En }
    }
}

// Format each language independently so placeholders stay checked by Rust.
#[macro_export]
macro_rules! localized {
    ($lang:expr, $fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $lang {
            $crate::i18n::Lang::Fr => format!($fr $(, $arg)*),
            $crate::i18n::Lang::En => format!($en $(, $arg)*),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_supported_locale_variants() {
        assert_eq!(Lang::from_locale("fr_FR.UTF-8"), Some(Lang::Fr));
        assert_eq!(Lang::from_locale("fr-CA"), Some(Lang::Fr));
        assert_eq!(Lang::from_locale("en_GB@variant"), Some(Lang::En));
        assert_eq!(Lang::from_locale("de_DE"), None);
    }

    #[test]
    fn explicit_choices_and_invalid_settings() {
        assert_eq!(Preference::from_id("fr\n").language(), Lang::Fr);
        assert_eq!(Preference::from_id("en\n").language(), Lang::En);
        assert_eq!(Preference::from_id("invalid"), Preference::System);
    }
}
