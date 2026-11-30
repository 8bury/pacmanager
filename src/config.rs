//! User settings kept in `$XDG_CONFIG_HOME/pacmanager/config.json`.
//!
//! The file is written atomically through a temporary file and a rename, so a
//! crash never leaves a half written configuration behind. When `config.json`
//! does not exist, the theme stored by older versions in `pacmanager/theme` is
//! still honoured.
use crate::i18n::LangPreference;
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ThemeSetting {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Config {
    #[serde(default)]
    pub theme: ThemeSetting,
    #[serde(default)]
    pub language: LangPreference,
    #[serde(default)]
    pub terminal: Option<String>,
    #[serde(default)]
    pub aur_helper: Option<String>,
    /// Links of the Arch news the user opened or dismissed, oldest first.
    #[serde(default)]
    pub news_read: Vec<String>,
    /// Ids of the maintenance sections that are expanded.
    #[serde(default)]
    pub maintenance_open: Vec<String>,
}

fn config_root() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
}

pub fn config_path() -> Option<PathBuf> {
    config_root().map(|root| root.join("pacmanager/config.json"))
}

pub fn legacy_theme_path() -> Option<PathBuf> {
    config_root().map(|root| root.join("pacmanager/theme"))
}

fn parse_theme(value: &str) -> ThemeSetting {
    match value.trim().to_ascii_lowercase().as_str() {
        "light" => ThemeSetting::Light,
        "dark" => ThemeSetting::Dark,
        _ => ThemeSetting::System,
    }
}

pub fn load() -> Config {
    let legacy = legacy_theme_path();
    match config_path() {
        Some(path) => load_from(&path, legacy.as_deref()),
        None => Config::default(),
    }
}

/// Reads the settings at `config_path`. A missing or unreadable file falls back
/// to `legacy_theme_path`, and then to the defaults.
pub fn load_from(config_path: &Path, legacy_theme_path: Option<&Path>) -> Config {
    if let Some(config) = fs::read_to_string(config_path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
    {
        return config;
    }
    let theme = legacy_theme_path
        .and_then(|legacy| fs::read_to_string(legacy).ok())
        .map(|value| parse_theme(&value))
        .unwrap_or_default();
    Config {
        theme,
        ..Config::default()
    }
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map_or_else(|| OsString::from("config.json"), |name| name.to_os_string());
    name.push(format!(".{}.tmp", std::process::id()));
    path.with_file_name(name)
}

pub fn save(config: &Config) -> Result<(), String> {
    let path = config_path().ok_or("Não foi possível localizar a pasta de configuração")?;
    save_to(&path, config)
}

/// Writes `config` to `path` through a temporary file and a rename.
pub fn save_to(path: &Path, config: &Config) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(config)
        .map_err(|error| format!("Não foi possível preparar as configurações: {error}"))?;
    text.push('\n');
    let parent = path.parent().ok_or("Caminho de configuração inválido")?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Não foi possível criar a pasta de configuração: {error}"))?;
    let temporary = temporary_path(path);
    fs::write(&temporary, text)
        .map_err(|error| format!("Não foi possível gravar as configurações: {error}"))?;
    fs::rename(&temporary, path).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        format!("Não foi possível salvar as configurações: {error}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "pacmanager-config-test-{}-{id}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("temp dir is created");
            Self(path)
        }

        fn join(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn full_config() -> Config {
        Config {
            theme: ThemeSetting::Dark,
            language: LangPreference::PtBr,
            terminal: Some("kitty".into()),
            aur_helper: Some("yay".into()),
            news_read: vec!["https://archlinux.org/news/one/".into()],
            maintenance_open: vec!["cache".into(), "orphans".into()],
        }
    }

    #[test]
    fn config_path_sits_in_the_xdg_config_directory() {
        let expected_root = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
        match (config_path(), legacy_theme_path()) {
            (Some(config), Some(legacy)) => {
                let root = expected_root.expect("the config root is available");
                assert_eq!(config, root.join("pacmanager/config.json"));
                assert_eq!(legacy, root.join("pacmanager/theme"));
            }
            (None, None) => assert!(expected_root.is_none()),
            other => panic!("config_path and legacy_theme_path disagree: {other:?}"),
        }
    }

    #[test]
    fn save_then_load_round_trips_every_field() {
        let dir = TempDir::new();
        let path = dir.join("nested/pacmanager/config.json");
        save_to(&path, &full_config()).expect("config is saved");
        assert!(path.is_file(), "save_to creates the parent folders");
        assert_eq!(load_from(&path, None), full_config());
    }

    #[test]
    fn save_uses_json_and_leaves_no_temporary_file() {
        let dir = TempDir::new();
        let path = dir.join("config.json");
        save_to(&path, &full_config()).expect("config is saved");
        let text = fs::read_to_string(&path).expect("config is readable");
        assert!(text.ends_with('\n'));
        assert!(text.contains("\"theme\": \"Dark\""));
        assert!(text.contains("\"language\": \"PtBr\""));
        assert!(text.contains("\"terminal\": \"kitty\""));
        let names: Vec<_> = fs::read_dir(&dir.0)
            .expect("temp dir is readable")
            .map(|entry| entry.expect("entry is readable").file_name())
            .collect();
        assert_eq!(names, vec![OsString::from("config.json")]);
    }

    #[test]
    fn load_without_any_file_uses_the_defaults() {
        let dir = TempDir::new();
        let config = load_from(&dir.join("config.json"), Some(&dir.join("theme")));
        assert_eq!(config, Config::default());
        assert_eq!(config.theme, ThemeSetting::System);
        assert_eq!(config.language, LangPreference::System);
        assert_eq!(config.terminal, None);
        assert_eq!(config.aur_helper, None);
    }

    #[test]
    fn load_falls_back_to_the_legacy_theme_file() {
        let dir = TempDir::new();
        let legacy = dir.join("theme");
        let config_path = dir.join("config.json");
        for (value, theme) in [
            ("dark\n", ThemeSetting::Dark),
            ("light", ThemeSetting::Light),
            ("system", ThemeSetting::System),
            ("DARK", ThemeSetting::Dark),
            ("something else", ThemeSetting::System),
        ] {
            fs::write(&legacy, value).expect("legacy theme is written");
            let config = load_from(&config_path, Some(&legacy));
            assert_eq!(config.theme, theme, "legacy value {value:?}");
            assert_eq!(config.language, LangPreference::System);
            assert_eq!(config.terminal, None);
        }
    }

    #[test]
    fn config_file_wins_over_the_legacy_theme() {
        let dir = TempDir::new();
        let legacy = dir.join("theme");
        let config_path = dir.join("config.json");
        fs::write(&legacy, "dark").expect("legacy theme is written");
        fs::write(&config_path, "{\"theme\": \"Light\"}").expect("config is written");
        let config = load_from(&config_path, Some(&legacy));
        assert_eq!(config.theme, ThemeSetting::Light);
        assert_eq!(config.language, LangPreference::System);
    }

    #[test]
    fn missing_fields_use_the_defaults() {
        let dir = TempDir::new();
        let path = dir.join("config.json");
        fs::write(&path, "{\"terminal\": null, \"aur_helper\": \"paru\"}")
            .expect("config is written");
        let config = load_from(&path, None);
        assert_eq!(
            config,
            Config {
                aur_helper: Some("paru".into()),
                ..Config::default()
            }
        );
        fs::write(&path, "{}").expect("config is written");
        assert_eq!(load_from(&path, None), Config::default());
    }

    #[test]
    fn invalid_json_falls_back_to_the_legacy_theme() {
        let dir = TempDir::new();
        let legacy = dir.join("theme");
        let path = dir.join("config.json");
        fs::write(&legacy, "light").expect("legacy theme is written");
        for broken in ["not json", "null", "[1, 2]", "{\"theme\": \"Purple\"}"] {
            fs::write(&path, broken).expect("config is written");
            let config = load_from(&path, Some(&legacy));
            assert_eq!(config.theme, ThemeSetting::Light, "content {broken:?}");
            assert_eq!(config.language, LangPreference::System);
        }
    }

    #[test]
    fn broken_legacy_file_is_ignored() {
        let dir = TempDir::new();
        let legacy = dir.join("theme");
        fs::create_dir_all(&legacy).expect("legacy path is a directory");
        let config = load_from(&dir.join("config.json"), Some(&legacy));
        assert_eq!(config, Config::default());
    }

    #[test]
    fn save_to_reports_a_path_that_cannot_be_written() {
        let dir = TempDir::new();
        let path = dir.join("config.json");
        fs::create_dir_all(&path).expect("the target path is taken by a directory");
        let error = save_to(&path, &full_config()).expect_err("the save fails");
        assert!(error.contains("configurações"), "unexpected error: {error}");
    }

    #[test]
    fn serialized_shape_is_stable() {
        let json = serde_json::to_string(&Config::default()).expect("config is serialized");
        assert_eq!(
            json,
            "{\"theme\":\"System\",\"language\":\"System\",\"terminal\":null,\"aur_helper\":null,\
             \"news_read\":[],\"maintenance_open\":[]}"
        );
        let parsed: Config = serde_json::from_str(&json).expect("config is parsed");
        assert_eq!(parsed, Config::default());
    }

    #[test]
    fn old_config_without_the_new_lists_still_loads() {
        let dir = TempDir::new();
        let path = dir.join("config.json");
        fs::write(
            &path,
            "{\"theme\":\"Dark\",\"language\":\"PtBr\",\"terminal\":\"kitty\",\"aur_helper\":\"yay\"}",
        )
        .expect("config is written");
        let config = load_from(&path, None);
        assert_eq!(config.theme, ThemeSetting::Dark);
        assert!(config.news_read.is_empty());
        assert!(config.maintenance_open.is_empty());

        fs::write(&path, "{}").expect("config is written");
        let config = load_from(&path, None);
        assert!(config.news_read.is_empty());
        assert!(config.maintenance_open.is_empty());
    }

    #[test]
    fn news_and_maintenance_state_round_trip() {
        let dir = TempDir::new();
        let path = dir.join("config.json");
        save_to(&path, &full_config()).expect("config is saved");
        let config = load_from(&path, None);
        assert_eq!(
            config.news_read,
            vec!["https://archlinux.org/news/one/".to_string()]
        );
        assert_eq!(config.maintenance_open, vec!["cache", "orphans"]);
        assert_eq!(config, full_config());
    }
}
