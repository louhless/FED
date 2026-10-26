use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub accent: [u8; 3],
    pub font_family: String,
    pub font_size: f32,
    pub tab_width: usize,
    pub insert_spaces: bool,
    pub word_wrap: bool,
    pub line_numbers: bool,
    pub autosave: bool,
    pub sidebar_visible: bool,
    pub shortcuts: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "Midnight".into(),
            accent: [129, 151, 255],
            font_family: "Bundled Mono".into(),
            font_size: 14.0,
            tab_width: 4,
            insert_spaces: true,
            word_wrap: false,
            line_numbers: true,
            autosave: false,
            sidebar_visible: true,
            shortcuts: [
                ("new", "N"),
                ("open", "O"),
                ("save", "S"),
                ("find", "F"),
                ("goto", "G"),
                ("sidebar", "B"),
            ]
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
            .into(),
        }
    }
}

impl Settings {
    pub fn path() -> PathBuf {
        if let Some(path) = std::env::current_exe()
            .ok()
            .and_then(|exe| portable_path(&exe))
        {
            return path;
        }
        directories::ProjectDirs::from("dev", "louhless", "FED")
            .map(|dirs| dirs.config_dir().join("settings.toml"))
            .unwrap_or_else(|| PathBuf::from("fed-settings.toml"))
    }
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path).context("Cannot read FED settings")?;
        let mut settings: Self =
            toml::from_str(&text).context("Invalid settings.toml; the file was preserved")?;
        settings.font_size = if settings.font_size.is_finite() {
            settings.font_size.clamp(10.0, 32.0)
        } else {
            14.0
        };
        settings.tab_width = settings.tab_width.clamp(1, 16);
        Ok(settings)
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        let parent = path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(toml::to_string_pretty(self)?.as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}

// A portable binary must not write preferences into the user's installed profile.
fn portable_path(executable: &Path) -> Option<PathBuf> {
    executable
        .file_stem()?
        .to_str()?
        .to_ascii_lowercase()
        .ends_with("_portable")
        .then(|| {
            executable
                .parent()
                .map(|parent| parent.join("data/settings.toml"))
        })
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_preferences_stay_beside_the_executable() {
        assert_eq!(
            portable_path(Path::new("usb/FED_alpha_1a_portable.exe")),
            Some(PathBuf::from("usb/data/settings.toml"))
        );
        assert_eq!(
            portable_path(Path::new("usb/FED_PORTABLE.EXE")),
            Some(PathBuf::from("usb/data/settings.toml"))
        );
        assert_eq!(portable_path(Path::new("installed/FED.exe")), None);
    }
    #[test]
    fn settings_roundtrip_and_migration_defaults() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.toml");
        let settings = Settings {
            font_size: 18.0,
            autosave: true,
            ..Default::default()
        };
        settings.save(&path)?;
        let restored = Settings::load(&path)?;
        assert_eq!(restored.font_size, 18.0);
        assert!(restored.autosave);
        std::fs::write(&path, "font_size = 999\ntab_width = 0")?;
        let migrated = Settings::load(&path)?;
        assert_eq!(migrated.font_size, 32.0);
        assert_eq!(migrated.tab_width, 1);
        assert!(migrated.line_numbers);
        Ok(())
    }
}
