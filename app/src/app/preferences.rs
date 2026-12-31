//! Settings live beside the library, independent of the active project.
use super::{theme::{ThemeMode, WorkspaceTheme}, MotionApp};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq)]
pub(super) struct Settings {
    theme: ThemeMode,
    #[serde(default)]
    workspace_theme: WorkspaceTheme,
    reduce_motion: bool,
    low_quality_preview: bool,
    #[serde(default)]
    preview_mode: crate::playback::Quality,
    #[serde(default)]
    preview_3d_mode: crate::playback::Quality,
    #[serde(default)]
    fly_controls: crate::spatial::FlyControls,
    #[serde(default)]
    show_performance: bool,
    #[serde(default)]
    ram_limit_mib: Option<u32>,
    default_duration: String,
    audio_resampling: String,
}

impl Settings {
    fn from_app(app: &MotionApp) -> Self {
        Self {
            theme: app.theme_mode,
            workspace_theme: app.workspace_theme,
            reduce_motion: app.feed.reduced,
            low_quality_preview: app.low_quality_preview,
            preview_mode: app.preview_mode,
            preview_3d_mode: app.preview_3d_mode,
            fly_controls: app.fly_controls,
            show_performance: app.show_performance,
            ram_limit_mib: app.ram_limit_mib,
            default_duration: app.default_duration.clone(),
            audio_resampling: app.audio_resampling.clone(),
        }
    }
    fn read(dir: &Path) -> io::Result<Self> {
        let path = dir.join("settings.json");
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || meta.len() > 16384 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let value: Self = serde_json::from_slice(&fs::read(path)?)?;
        if !matches!(value.default_duration.as_str(), "1s" | "2s" | "3s" | "5s")
            || !matches!(value.audio_resampling.as_str(), "LOW" | "HIGH" | "ULTRA")
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(value)
    }
    fn save(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&serde_json::to_vec_pretty(self)?)?;
        tmp.as_file().sync_all()?;
        tmp.persist(dir.join("settings.json"))?;
        Ok(())
    }
}

impl MotionApp {
    pub(super) fn load_preferences(&mut self) {
        match Settings::read(&crate::server::projects_dir()) {
            Ok(p) => {
                self.theme_mode = p.theme;
                self.workspace_theme = p.workspace_theme;
                self.preview_3d_mode = p.preview_3d_mode;
                self.fly_controls = p.fly_controls.bounded();
                self.feed.reduced = p.reduce_motion;
                self.preview_mode = if p.low_quality_preview {
                    crate::playback::Quality::Quarter
                } else {
                    p.preview_mode
                };
                self.low_quality_preview = self.preview_mode == crate::playback::Quality::Quarter;
                self.show_performance = p.show_performance;
                self.ram_limit_mib = p.ram_limit_mib.filter(|n| {
                    (exomotion_health::MIN_MIB..=exomotion_health::MAX_MIB).contains(n)
                });
                self.default_duration = p.default_duration;
                self.audio_resampling = p.audio_resampling;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => self.status = format!("Cannot read settings. {e}"),
        }
        self.preferences = Some(Settings::from_app(self));
    }
    pub(super) fn persist_preferences(&mut self) {
        let Some(old) = &self.preferences else { return };
        if old.theme == self.theme_mode
            && old.workspace_theme == self.workspace_theme
            && old.reduce_motion == self.feed.reduced
            && old.preview_mode == self.preview_mode
            && old.preview_3d_mode == self.preview_3d_mode
            && old.fly_controls == self.fly_controls
            && old.low_quality_preview == self.low_quality_preview
            && old.show_performance == self.show_performance
            && old.ram_limit_mib == self.ram_limit_mib
            && old.default_duration == self.default_duration
            && old.audio_resampling == self.audio_resampling
        {
            return;
        }
        let next = Settings::from_app(self);
        if let Err(e) = next.save(&crate::server::projects_dir()) {
            self.status = format!("Cannot save settings. {e}");
        }
        self.preferences = Some(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_survive_reopen_and_invalid_data_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("exocore/ExoMotion");
        let mut app = MotionApp::default();
        for mode in [ThemeMode::Dark, ThemeMode::System, ThemeMode::Light] {
            app.theme_mode = mode;
            app.feed.reduced = true;
            let s = Settings::from_app(&app);
            s.save(&root).unwrap();
            assert!(Settings::read(&root).unwrap() == s);
        }
        app.workspace_theme = WorkspaceTheme::Classic;
        app.preview_mode = crate::playback::Quality::Half;
        app.preview_3d_mode = crate::playback::Quality::Quarter;
        app.ram_limit_mib = Some(768);
        app.fly_controls = serde_json::from_str(r#"{"sensitivity_pct":145}"#).unwrap();
        let prefs = Settings::from_app(&app);
        prefs.save(&root).unwrap();
        assert_eq!(Settings::read(&root).unwrap().ram_limit_mib, Some(768));
        assert_eq!(
            Settings::read(&root).unwrap().preview_mode,
            crate::playback::Quality::Half
        );
        assert_eq!(
            Settings::read(&root).unwrap().preview_3d_mode,
            crate::playback::Quality::Quarter
        );
        assert!(Settings::read(&root).unwrap().fly_controls == app.fly_controls);
        assert_eq!(Settings::read(&root).unwrap().workspace_theme, WorkspaceTheme::Classic);
        let mut legacy = serde_json::to_value(prefs).unwrap();
        legacy.as_object_mut().unwrap().remove("workspace_theme");
        legacy.as_object_mut().unwrap().remove("fly_controls");
        legacy.as_object_mut().unwrap().remove("preview_3d_mode");
        legacy.as_object_mut().unwrap().remove("preview_mode");
        legacy.as_object_mut().unwrap().remove("ram_limit_mib");
        fs::write(root.join("settings.json"), legacy.to_string()).unwrap();
        assert!(
            Settings::read(&root).unwrap().fly_controls == crate::spatial::FlyControls::default()
        );
        assert_eq!(Settings::read(&root).unwrap().ram_limit_mib, None);
        assert_eq!(Settings::read(&root).unwrap().workspace_theme, WorkspaceTheme::Exocore);
        assert_eq!(
            Settings::read(&root).unwrap().preview_3d_mode,
            crate::playback::Quality::Auto
        );
        assert_eq!(
            Settings::read(&root).unwrap().preview_mode,
            crate::playback::Quality::Auto
        );
        fs::write(root.join("settings.json"), "{").unwrap();
        assert!(Settings::read(&root).is_err());
    }
}
