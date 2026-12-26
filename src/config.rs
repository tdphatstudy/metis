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
    pub language: crate::i18n::Language,
    pub ascii_borders: bool,
    pub javascript: bool,
    /// Report mouse clicks and wheel to the browser. Shift selects text while on.
    pub mouse: bool,
    pub limits: crate::limits::Limits,
    /// Hosts rendered with the Expanded budget while the session is Standard.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub expanded_sites: Vec<String>,
    /// Give a page that does not fit the Standard budget the Expanded one for this session.
    pub auto_expand: bool,
    /// Pictures are drawn in the page, where the terminal has colours for them.
    pub pictures: bool,
    pub data_saver: bool,
    /// Search shortcuts: `w = "https://…?q={query}"` makes "w rust" in the address box search there.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub search_keywords: std::collections::BTreeMap<String, String>,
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
            language: Default::default(),
            ascii_borders: false,
            javascript: true,
            mouse: true,
            limits: Default::default(),
            expanded_sites: Vec::new(),
            auto_expand: true,
            pictures: true,
            data_saver: false,
            search_keywords: Default::default(),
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
        if self.expanded_sites.len() > 64 || self.expanded_sites.iter().any(|s| s.len() > 253) {
            bail!("Too many or too long expanded_sites");
        }
        crate::suggestions::endpoint(&self.suggestion_url)?;
        if !self.homepage.is_empty() {
            crate::normalize_address(&self.homepage).context("Invalid homepage")?;
        }
        search_template(&self.search_url).context("Invalid search URL")?;
        let word = |s: &String| {
            (1..=32).contains(&s.len()) && s.chars().all(|c| c.is_alphanumeric() || c == '-')
        };
        if self.search_keywords.len() > 64 || !self.search_keywords.keys().all(word) {
            bail!("[search_keywords] takes up to 64 names of letters, digits and '-'");
        }
        for (name, template) in &self.search_keywords {
            search_template(template).with_context(|| format!("Invalid search keyword {name}"))?;
        }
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
        let (template, input) = input
            .split_once(char::is_whitespace)
            .and_then(|(word, rest)| Some((self.search_keywords.get(word)?, rest.trim_start())))
            .unwrap_or((&self.search_url, input));
        let query: String = url::form_urlencoded::byte_serialize(input.as_bytes()).collect();
        crate::normalize_address(&template.replace("{query}", &query))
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
fn search_template(template: &str) -> Result<()> {
    if template.len() > 8192 || template.matches("{query}").count() != 1 {
        bail!("Search URL must contain exactly one {{query}} placeholder");
    }
    crate::normalize_address(&template.replace("{query}", "test"))?;
    Ok(())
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
    let mut settings: Settings = toml::from_str(&text).context("Invalid settings TOML")?;
    // Profiles written while 32 files was the only ceiling carry it in Expanded mode too.
    let expanded = crate::limits::ResourceMode::Expanded;
    if settings.limits.mode == expanded && settings.limits.resource_count == 32 {
        settings.limits.resource_count = crate::limits::Limits::for_mode(expanded).resource_count;
    }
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
    fn a_saved_expanded_profile_gets_the_file_count_of_its_mode() {
        let temp = crate::scratch::Scratch::new("config-files").unwrap();
        let path = temp.path().join("config.toml");
        let count = |limits: &str| {
            std::fs::write(&path, format!("[limits]\n{limits}")).unwrap();
            load(&path).unwrap().limits.resource_count
        };
        let expanded = "mode = \"expanded\"\nworker_memory_mb = 384\n";
        assert_eq!(count(&format!("{expanded}resource_count = 32\n")), 128);
        // One chosen by hand below that stays, and Standard keeps its ceiling.
        assert_eq!(count(&format!("{expanded}resource_count = 20\n")), 20);
        assert_eq!(count("resource_count = 32\n"), 32);
    }
    #[test]
    fn a_keyword_searches_its_own_site_and_only_with_words_after_it() {
        let mut settings = Settings::default();
        let wiki = "https://wiki.example/find?q={query}";
        settings.search_keywords.insert("w".into(), wiki.into());
        settings.validate().unwrap();
        assert_eq!(
            settings.destination("w rust  book").unwrap(),
            "https://wiki.example/find?q=rust++book"
        );
        for plain in ["w", "what is rust"] {
            let address = settings.destination(plain).unwrap();
            assert!(address.starts_with("https://duckduckgo.com/"), "{address}");
        }
        for (name, template) in [("a b", wiki), ("", wiki), ("x", "https://x.example/")] {
            let mut bad = settings.clone();
            bad.search_keywords.insert(name.into(), template.into());
            assert!(bad.validate().is_err(), "{name}");
        }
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
