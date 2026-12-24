use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Auto,
    Dark,
    Light,
    Monochrome,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub homepage: String,
    pub search_url: String,
    pub search_suggestions: bool,
    pub suggestion_url: String,
    pub theme: Theme,
    pub ascii_borders: bool,
    pub javascript: bool,
    /// Report mouse clicks and wheel to the browser. Shift selects text while on.
    pub mouse: bool,
    pub limits: crate::limits::Limits,
    /// Own keys for reading mode: the typed character on the left acts as the one on the right.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub keys: std::collections::BTreeMap<String, String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            homepage: String::new(),
            search_url: "https://duckduckgo.com/html/?q={query}".into(),
            search_suggestions: false,
            suggestion_url: "https://duckduckgo.com/ac/?q={query}&type=list".into(),
            theme: Theme::Auto,
            ascii_borders: false,
            javascript: true,
            mouse: true,
            limits: Default::default(),
            keys: Default::default(),
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<()> {
        self.limits.validate()?;
        let single = |s: &String| s.chars().count() == 1 && !s.chars().any(char::is_control);
        if self.keys.len() > 64 || !self.keys.iter().all(|(a, b)| single(a) && single(b)) {
            bail!("[keys] maps single characters to single characters");
        }
        crate::suggestions::endpoint(&self.suggestion_url)?;
        if !self.homepage.is_empty() {
            crate::normalize_address(&self.homepage).context("Invalid homepage")?;
        }
        if self.search_url.matches("{query}").count() != 1 {
            bail!("Search URL must contain exactly one {{query}} placeholder");
        }
        crate::normalize_address(&self.search_url.replace("{query}", "test"))
            .context("Invalid search URL")?;
        if self.homepage.len() > 8192 || self.search_url.len() > 8192 {
            bail!("Setting exceeds length limit");
        }
        Ok(())
    }
    /// The key the profile wants `typed` to act as.
    pub fn remapped(&self, typed: char) -> Option<char> {
        self.keys
            .get(typed.encode_utf8(&mut [0; 4]) as &str)?
            .chars()
            .next()
    }
    pub fn destination(&self, input: &str) -> Result<String> {
        let input = input.trim();
        if input.is_empty() {
            bail!("Enter a website or search query");
        }
        if input.contains("://")
            || (!input.contains(char::is_whitespace)
                && (input.contains('.')
                    || input.contains(':')
                    || input.contains('/')
                    || input == "localhost"))
        {
            return crate::normalize_address(input);
        }
        let query: String = url::form_urlencoded::byte_serialize(input.as_bytes()).collect();
        crate::normalize_address(&self.search_url.replace("{query}", &query))
    }
}
pub fn path(profile: &str) -> Result<PathBuf> {
    if !crate::profiles::valid_name(profile) {
        bail!("Invalid profile name");
    }
    let base = if let Some(p) = std::env::var_os("XDG_CONFIG_HOME") {
        PathBuf::from(p)
    } else {
        PathBuf::from(std::env::var_os("HOME").context("HOME unavailable")?).join(".config")
    };
    Ok(base
        .join("metis/profiles")
        .join(profile)
        .join("config.toml"))
}
pub fn load(path: &Path) -> Result<Settings> {
    let text = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(e) => return Err(e.into()),
    };
    if text.len() > 65_536 {
        bail!("Settings file too large");
    }
    let settings: Settings = toml::from_str(&text).context("Invalid settings TOML")?;
    settings.validate()?;
    Ok(settings)
}
pub fn save(path: &Path, settings: &Settings) -> Result<()> {
    settings.validate()?;
    let parent = path.parent().context("Missing config directory")?;
    fs::create_dir_all(parent)?;
    let temp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&temp)?;
    let result = (|| -> Result<()> {
        file.write_all(toml::to_string_pretty(settings)?.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temp, path)?;
        fs::File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
pub fn border(ascii: bool) -> ratatui::symbols::border::Set<'static> {
    if ascii
        || std::env::var("TERM").is_ok_and(|s| s == "linux" || s == "dumb" || s.starts_with("vt"))
    {
        ratatui::symbols::border::Set {
            top_left: "+",
            top_right: "+",
            bottom_left: "+",
            bottom_right: "+",
            vertical_left: "|",
            vertical_right: "|",
            horizontal_top: "-",
            horizontal_bottom: "-",
        }
    } else {
        ratatui::symbols::border::PLAIN
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_encoding_and_scheme_checks() {
        let settings = Settings::default();
        assert_eq!(
            url::Url::parse(&settings.destination("rust & linux").unwrap())
                .unwrap()
                .query_pairs()
                .find(|(k, _)| k == "q")
                .unwrap()
                .1,
            "rust & linux"
        );
        assert_eq!(
            settings.destination("github.com").unwrap(),
            "https://github.com/"
        );
        assert!(settings.destination("file:///etc/passwd").is_err());
    }
    #[test]
    fn round_trip_and_failed_save_preserves_previous() {
        let dir = std::env::temp_dir().join(format!("metis-settings-{}", std::process::id()));
        let path = dir.join("config.toml");
        let mut settings = Settings::default();
        save(&path, &settings).unwrap();
        settings.search_url = "invalid".into();
        assert!(save(&path, &settings).is_err());
        assert_eq!(
            load(&path).unwrap().search_url,
            Settings::default().search_url
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
