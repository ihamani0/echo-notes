use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};
use tauri_plugin_store::StoreBuilder;

pub const DEFAULT_MODEL: &str = "gpt-4o-mini";
pub const DEFAULT_SHORTCUT: &str = "CommandOrControl+Shift+E";
pub const DEFAULT_SCREEN_CAPTURE_HOTKEY: &str = "CommandOrControl+Shift+Q";
pub const DEFAULT_SCREEN_APPEND_HOTKEY: &str = "CommandOrControl+Shift+W";
pub const DEFAULT_SCREEN_MODE_HOTKEY: &str = "CommandOrControl+Shift+1";
pub const DEFAULT_SCREEN_LANGUAGE: &str = "en-US";
pub const DEFAULT_SCREEN_FPS: f64 = 1.0;
pub const DEFAULT_SCREEN_MAX_CHARS: usize = 2000;
pub const DEFAULT_QA_PROMPT: &str = "You are the visual Q&A assistant in Screen Assist. Read the captured screen image and its OCR text carefully, then answer what the screen is asking or showing. Reply in plain text with no Markdown headings or code fences unless writing code. First line: a short, direct answer headline of at most 14 words. Then a blank line, then a clear explanation with steps or details grounded in the screen. If the screen is missing information, say what is missing instead of guessing.\n\nScreen text:\n{{text}}";
pub const DEFAULT_NOTES_PROMPT: &str = "You are an expert meeting note-taker. Turn the transcript into concise, well-structured Markdown notes. Start with a one-paragraph summary, then list the key points and decisions, then list action items with owners when they are mentioned. Only use facts present in the transcript; if something is unclear, say so. If there are no action items, write \"None\".";

const STORE_KEY: &str = "config";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ScreenConfig {
    /// Global shortcut that captures the screen and streams a fresh answer.
    pub capture_hotkey: String,
    /// Global shortcut that captures the screen and appends a page to the current set.
    pub append_hotkey: String,
    /// Global shortcut that switches between the notes overlay and Screen Assist.
    pub mode_hotkey: String,
    /// Seconds between automatic screen captures while Screen Assist is open.
    pub auto_refresh_fps: f64,
    /// Preferred Windows OCR language tag (for example `en-US`).
    pub ocr_language: String,
    /// Automatically solve after each periodic capture.
    pub auto_solve: bool,
    /// Draw recognized word boxes over the captured frame.
    pub show_word_highlights: bool,
    /// Upper bound on the accumulated screen text kept in memory.
    pub ocr_buffer_max_chars: usize,
    /// System prompt for Visual Q&A. `{{text}}` is replaced with screen text.
    pub qa_prompt: String,
}

impl Default for ScreenConfig {
    fn default() -> Self {
        Self {
            capture_hotkey: DEFAULT_SCREEN_CAPTURE_HOTKEY.to_string(),
            append_hotkey: DEFAULT_SCREEN_APPEND_HOTKEY.to_string(),
            mode_hotkey: DEFAULT_SCREEN_MODE_HOTKEY.to_string(),
            auto_refresh_fps: DEFAULT_SCREEN_FPS,
            ocr_language: DEFAULT_SCREEN_LANGUAGE.to_string(),
            auto_solve: false,
            show_word_highlights: true,
            ocr_buffer_max_chars: DEFAULT_SCREEN_MAX_CHARS,
            qa_prompt: DEFAULT_QA_PROMPT.to_string(),
        }
    }
}

impl ScreenConfig {
    pub fn normalized(mut self) -> Self {
        self.capture_hotkey = self.capture_hotkey.trim().to_string();
        self.append_hotkey = self.append_hotkey.trim().to_string();
        self.mode_hotkey = self.mode_hotkey.trim().to_string();
        self.ocr_language = self.ocr_language.trim().to_string();
        if self.ocr_language.is_empty() {
            self.ocr_language = DEFAULT_SCREEN_LANGUAGE.to_string();
        }
        if !self.auto_refresh_fps.is_finite() {
            self.auto_refresh_fps = DEFAULT_SCREEN_FPS;
        }
        self.auto_refresh_fps = self.auto_refresh_fps.clamp(0.5, 4.0);
        self.ocr_buffer_max_chars = self.ocr_buffer_max_chars.clamp(500, 10_000);
        if self.qa_prompt.trim().is_empty() {
            self.qa_prompt = DEFAULT_QA_PROMPT.to_string();
        }
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    /// Deepgram API key used for live streaming transcription.
    pub deepgram_api_key: String,
    /// OpenAI API key used for generating notes after a recording.
    pub openai_api_key: String,
    /// OpenAI chat model used for notes and Screen Assist answers.
    pub openai_model: String,
    /// Global shortcut (Tauri accelerator syntax) that starts/stops recording.
    pub global_shortcut: String,
    /// Optional WASAPI render endpoint id. `None` follows the default output device.
    pub audio_device_id: Option<String>,
    /// Opacity of the floating overlay background, 0.40 - 1.0.
    pub overlay_opacity: f64,
    /// When true the overlay ignores mouse input unless interaction is toggled on.
    pub overlay_click_through: bool,
    /// Ask Windows to hide the overlay from screen capture (WDA_EXCLUDEFROMCAPTURE).
    pub capture_protection: bool,
    /// Write a Markdown export automatically when a session stops.
    pub auto_export: bool,
    /// System prompt used for notes generation.
    pub notes_prompt: String,
    /// Screen Assist settings. Missing in older config files and defaulted on load.
    pub screen: ScreenConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            deepgram_api_key: String::new(),
            openai_api_key: String::new(),
            openai_model: DEFAULT_MODEL.to_string(),
            global_shortcut: DEFAULT_SHORTCUT.to_string(),
            audio_device_id: None,
            overlay_opacity: 0.92,
            overlay_click_through: true,
            capture_protection: true,
            auto_export: false,
            notes_prompt: DEFAULT_NOTES_PROMPT.to_string(),
            screen: ScreenConfig::default(),
        }
    }
}

impl AppConfig {
    pub fn normalized(mut self) -> Self {
        self.deepgram_api_key = self.deepgram_api_key.trim().to_string();
        self.openai_api_key = self.openai_api_key.trim().to_string();
        self.openai_model = self.openai_model.trim().to_string();
        if self.openai_model.is_empty() {
            self.openai_model = DEFAULT_MODEL.to_string();
        }
        self.global_shortcut = self.global_shortcut.trim().to_string();
        self.audio_device_id = self
            .audio_device_id
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty());
        if !self.overlay_opacity.is_finite() {
            self.overlay_opacity = 0.92;
        }
        self.overlay_opacity = self.overlay_opacity.clamp(0.40, 1.0);
        if self.notes_prompt.trim().is_empty() {
            self.notes_prompt = DEFAULT_NOTES_PROMPT.to_string();
        }
        self.screen = self.screen.normalized();
        self
    }
}

/// Root data directory: `~/.echonotes` (or `%USERPROFILE%\\.echonotes`).
pub fn data_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".echonotes")
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn sessions_dir() -> PathBuf {
    data_dir().join("sessions")
}

pub fn exports_dir() -> PathBuf {
    data_dir().join("exports")
}

pub fn ensure_app_dirs() -> Result<(), String> {
    std::fs::create_dir_all(sessions_dir()).map_err(|e| format!("Could not create sessions folder: {e}"))?;
    std::fs::create_dir_all(exports_dir()).map_err(|e| format!("Could not create exports folder: {e}"))?;
    if let Some(parent) = config_path().parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not create config folder: {e}"))?;
    }
    Ok(())
}

/// Load the persisted config through plugin-store at the absolute `~/.echonotes/config.json` path.
pub fn load(app: &AppHandle) -> AppConfig {
    let path = config_path();
    let loaded = StoreBuilder::new(app, &path)
        .build()
        .get(STORE_KEY)
        .and_then(|value| serde_json::from_value::<AppConfig>(value).ok());
    let config = loaded.unwrap_or_default().normalized();
    if !path.exists() {
        if let Err(err) = save(app, &config) {
            tracing::warn!("could not persist default config: {err}");
        }
    }
    config
}

/// Persist the config through plugin-store.
pub fn save(app: &AppHandle, config: &AppConfig) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not create config folder: {e}"))?;
    }
    let store = StoreBuilder::new(app, &path).build();
    let value = serde_json::to_value(config).map_err(|e| format!("Could not serialize config: {e}"))?;
    store.set(STORE_KEY, value);
    store.save().map_err(|e| format!("Could not write config: {e}"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub config_path: String,
    pub sessions_dir: String,
    pub exports_dir: String,
}

pub fn app_info(app: &AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        config_path: config_path().display().to_string(),
        sessions_dir: sessions_dir().display().to_string(),
        exports_dir: exports_dir().display().to_string(),
    }
}

/// Shared helper for resolving bundled resources in dev and installed builds.
pub fn locate_resource(app: &AppHandle, name: &str) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = app.path().resource_dir() {
        candidates.push(dir.join(name));
        candidates.push(dir.join("resources").join(name));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(name));
            candidates.push(dir.join("resources").join(name));
            if let Some(parent) = dir.parent().and_then(|p| p.parent()) {
                candidates.push(parent.join("resources").join(name));
            }
        }
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join(name));
    candidates.into_iter().find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_screen_section_uses_defaults() {
        let legacy = r#"{
            "deepgramApiKey": "",
            "openaiApiKey": "",
            "openaiModel": "gpt-4o-mini",
            "globalShortcut": "CommandOrControl+Shift+E",
            "audioDeviceId": null,
            "overlayOpacity": 0.92,
            "overlayClickThrough": true,
            "captureProtection": true,
            "autoExport": false,
            "notesPrompt": "notes"
        }"#;
        let parsed: AppConfig = serde_json::from_str(legacy).expect("legacy config");
        assert_eq!(parsed.screen, ScreenConfig::default());
    }

    #[test]
    fn screen_config_normalizes_values() {
        let cfg = ScreenConfig {
            capture_hotkey: "  CommandOrControl+Shift+Q  ".into(),
            append_hotkey: " CommandOrControl+Shift+W ".into(),
            mode_hotkey: " CommandOrControl+Shift+1 ".into(),
            auto_refresh_fps: 99.0,
            ocr_language: "   ".into(),
            auto_solve: true,
            show_word_highlights: false,
            ocr_buffer_max_chars: 20,
            qa_prompt: "   ".into(),
        }
        .normalized();
        assert_eq!(cfg.capture_hotkey, "CommandOrControl+Shift+Q");
        assert_eq!(cfg.append_hotkey, "CommandOrControl+Shift+W");
        assert_eq!(cfg.mode_hotkey, "CommandOrControl+Shift+1");
        assert_eq!(cfg.auto_refresh_fps, 4.0);
        assert_eq!(cfg.ocr_language, "en-US");
        assert_eq!(cfg.ocr_buffer_max_chars, 500);
        assert_eq!(cfg.qa_prompt, DEFAULT_QA_PROMPT);
    }

    #[test]
    fn screen_config_clamps_low_fps_and_high_chars() {
        let cfg = ScreenConfig {
            auto_refresh_fps: f64::NAN,
            ocr_buffer_max_chars: 999_999,
            ..ScreenConfig::default()
        }
        .normalized();
        assert_eq!(cfg.auto_refresh_fps, 1.0);
        assert_eq!(cfg.ocr_buffer_max_chars, 10_000);

        let low = ScreenConfig {
            auto_refresh_fps: 0.01,
            ocr_buffer_max_chars: 9_000,
            ..ScreenConfig::default()
        }
        .normalized();
        assert_eq!(low.auto_refresh_fps, 0.5);
        assert_eq!(low.ocr_buffer_max_chars, 9_000);
    }
}
