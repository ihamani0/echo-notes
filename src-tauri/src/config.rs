use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};
use tauri_plugin_store::StoreBuilder;

pub const DEFAULT_MODEL: &str = "gpt-4o-mini";
pub const DEFAULT_SHORTCUT: &str = "CommandOrControl+Shift+E";
pub const DEFAULT_SCREEN_CAPTURE_HOTKEY: &str = "CommandOrControl+Shift+Q";
pub const DEFAULT_SCREEN_ADD_PAGE_HOTKEY: &str = "CommandOrControl+Shift+A";
pub const DEFAULT_SCREEN_SOLVE_HOTKEY: &str = "CommandOrControl+Shift+S";
pub const DEFAULT_SCREEN_MODE_HOTKEY: &str = "CommandOrControl+Shift+1";
pub const DEFAULT_SCREEN_LOOP_HOTKEY: &str = "CommandOrControl+Shift+L";
pub const DEFAULT_PAGES_MAX: u32 = 6;
pub const DEFAULT_AUTO_SOLVE: bool = true;
pub const DEFAULT_VISION_MODEL: &str = "gpt-4o-mini";
pub const DEFAULT_VISION_DETAIL: &str = "low";
pub const DEFAULT_CAPTURE_FPS: f64 = 1.0;
pub const DEFAULT_JPEG_QUALITY: u8 = 70;
pub const DEFAULT_DEDUPE_THRESHOLD: u32 = 6;
pub const DEFAULT_VISION_MAX_TOKENS: u32 = 300;
pub const DEFAULT_VISION_PROMPT: &str = "You are the Screen Assist vision assistant. Read the captured screen image and answer what the screen is asking or showing. Reply in exactly two lines:\nLine 1: the direct answer only — a letter, number, short word, or code identifier. No prefix and no punctuation.\nLine 2: one short sentence of reasoning (maximum 25 words).\nIf the screen contains no question, reply \"N/A\" on line 1 and a one-sentence description on line 2.";
pub const DEFAULT_NOTES_PROMPT: &str = "You are an expert meeting note-taker. Turn the transcript into concise, well-structured Markdown notes. Start with a one-paragraph summary, then list the key points and decisions, then list action items with owners when they are mentioned. Only use facts present in the transcript; if something is unclear, say so. If there are no action items, write \"None\".";

const STORE_KEY: &str = "config";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ScreenConfig {
    /// Global shortcut that captures the screen and streams a fresh answer.
    pub capture_hotkey: String,
    /// Global shortcut that adds a capture to the current Pages set without solving.
    #[serde(alias = "frameHotkey")]
    pub add_page_hotkey: String,
    /// Global shortcut that asks the vision model about the current Pages set.
    pub solve_hotkey: String,
    /// Global shortcut that switches between the notes overlay and Screen Assist.
    pub mode_hotkey: String,
    /// Global shortcut that toggles the periodic capture-and-solve loop.
    pub loop_hotkey: String,
    /// Maximum number of Pages kept in one Screen Assist request (1 - 10).
    pub pages_max: u32,
    /// When true, the screen loop asks the vision model when the frame changes.
    pub auto_solve: bool,
    /// Captures per second used by the automatic screen loop (0.5 - 4.0).
    pub capture_fps: f64,
    /// OpenAI multimodal model used for Screen Assist answers.
    pub vision_model: String,
    /// OpenAI image detail hint: `low`, `high`, or `auto`.
    pub vision_detail: String,
    /// JPEG quality used for the image sent to OpenAI, 30-90.
    pub jpeg_quality: u8,
    /// Maximum 64-bit dhash distance that still counts as an unchanged frame.
    pub dedupe_threshold: u32,
    /// Upper bound on answer tokens returned by the vision model.
    pub max_tokens: u32,
    /// System prompt sent with every vision request.
    pub vision_prompt: String,
}

impl Default for ScreenConfig {
    fn default() -> Self {
        Self {
            capture_hotkey: DEFAULT_SCREEN_CAPTURE_HOTKEY.to_string(),
            add_page_hotkey: DEFAULT_SCREEN_ADD_PAGE_HOTKEY.to_string(),
            solve_hotkey: DEFAULT_SCREEN_SOLVE_HOTKEY.to_string(),
            mode_hotkey: DEFAULT_SCREEN_MODE_HOTKEY.to_string(),
            loop_hotkey: DEFAULT_SCREEN_LOOP_HOTKEY.to_string(),
            pages_max: DEFAULT_PAGES_MAX,
            auto_solve: DEFAULT_AUTO_SOLVE,
            capture_fps: DEFAULT_CAPTURE_FPS,
            vision_model: DEFAULT_VISION_MODEL.to_string(),
            vision_detail: DEFAULT_VISION_DETAIL.to_string(),
            jpeg_quality: DEFAULT_JPEG_QUALITY,
            dedupe_threshold: DEFAULT_DEDUPE_THRESHOLD,
            max_tokens: DEFAULT_VISION_MAX_TOKENS,
            vision_prompt: DEFAULT_VISION_PROMPT.to_string(),
        }
    }
}

impl ScreenConfig {
    pub fn normalized(mut self) -> Self {
        self.capture_hotkey = self.capture_hotkey.trim().to_string();
        self.add_page_hotkey = self.add_page_hotkey.trim().to_string();
        self.solve_hotkey = self.solve_hotkey.trim().to_string();
        self.mode_hotkey = self.mode_hotkey.trim().to_string();
        self.loop_hotkey = self.loop_hotkey.trim().to_string();
        self.pages_max = self.pages_max.clamp(1, 10);
        self.vision_model = self.vision_model.trim().to_string();
        if self.vision_model.is_empty() {
            self.vision_model = DEFAULT_VISION_MODEL.to_string();
        }
        self.vision_detail = self.vision_detail.trim().to_lowercase();
        if !matches!(self.vision_detail.as_str(), "low" | "high" | "auto") {
            self.vision_detail = DEFAULT_VISION_DETAIL.to_string();
        }
        if !self.capture_fps.is_finite() {
            self.capture_fps = DEFAULT_CAPTURE_FPS;
        }
        self.capture_fps = self.capture_fps.clamp(0.5, 4.0);
        self.jpeg_quality = self.jpeg_quality.clamp(30, 90);
        self.dedupe_threshold = self.dedupe_threshold.min(32);
        self.max_tokens = self.max_tokens.clamp(50, 1000);
        if self.vision_prompt.trim().is_empty() {
            self.vision_prompt = DEFAULT_VISION_PROMPT.to_string();
        }
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    /// Deepgram API key used for live streaming transcription.
    pub deepgram_api_key: String,
    /// OpenAI API key used for notes generation and Screen Assist answers.
    pub openai_api_key: String,
    /// OpenAI chat model used for notes generation.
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

/// Root data directory: `~/.echonotes` (or `%USERPROFILE%\.echonotes`).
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
            add_page_hotkey: " CommandOrControl+Shift+A ".into(),
            solve_hotkey: " CommandOrControl+Shift+S ".into(),
            mode_hotkey: " CommandOrControl+Shift+1 ".into(),
            loop_hotkey: " CommandOrControl+Shift+L ".into(),
            pages_max: 99,
            auto_solve: false,
            capture_fps: 99.0,
            vision_model: "   ".into(),
            vision_detail: " Ultra ".into(),
            jpeg_quality: 5,
            dedupe_threshold: 999,
            max_tokens: 5,
            vision_prompt: "   ".into(),
        }
        .normalized();
        assert_eq!(cfg.capture_hotkey, "CommandOrControl+Shift+Q");
        assert_eq!(cfg.add_page_hotkey, "CommandOrControl+Shift+A");
        assert_eq!(cfg.solve_hotkey, "CommandOrControl+Shift+S");
        assert_eq!(cfg.mode_hotkey, "CommandOrControl+Shift+1");
        assert_eq!(cfg.loop_hotkey, "CommandOrControl+Shift+L");
        assert_eq!(cfg.pages_max, 10);
        assert!(!cfg.auto_solve);
        assert_eq!(cfg.capture_fps, 4.0);
        assert_eq!(cfg.vision_model, DEFAULT_VISION_MODEL);
        assert_eq!(cfg.vision_detail, DEFAULT_VISION_DETAIL);
        assert_eq!(cfg.jpeg_quality, 30);
        assert_eq!(cfg.dedupe_threshold, 32);
        assert_eq!(cfg.max_tokens, 50);
        assert_eq!(cfg.vision_prompt, DEFAULT_VISION_PROMPT);
    }

    #[test]
    fn legacy_frame_hotkey_maps_to_add_page() {
        let legacy = r#"{ "frameHotkey": "CommandOrControl+Shift+W" }"#;
        let parsed: ScreenConfig = serde_json::from_str(legacy).expect("legacy screen config");
        assert_eq!(parsed.add_page_hotkey, "CommandOrControl+Shift+W");
        assert_eq!(parsed.solve_hotkey, DEFAULT_SCREEN_SOLVE_HOTKEY);
        assert_eq!(parsed.pages_max, DEFAULT_PAGES_MAX);
        assert!(parsed.auto_solve);
    }

    #[test]
    fn pages_max_clamps_to_supported_range() {
        let low = ScreenConfig {
            pages_max: 0,
            ..ScreenConfig::default()
        }
        .normalized();
        assert_eq!(low.pages_max, 1);
        let high = ScreenConfig {
            pages_max: 11,
            ..ScreenConfig::default()
        }
        .normalized();
        assert_eq!(high.pages_max, 10);
    }

    #[test]
    fn screen_config_clamps_low_fps_and_high_quality() {
        let cfg = ScreenConfig {
            capture_fps: f64::NAN,
            jpeg_quality: 250,
            max_tokens: 5_000,
            ..ScreenConfig::default()
        }
        .normalized();
        assert_eq!(cfg.capture_fps, 1.0);
        assert_eq!(cfg.jpeg_quality, 90);
        assert_eq!(cfg.max_tokens, 1000);

        let low = ScreenConfig {
            capture_fps: 0.01,
            jpeg_quality: 1,
            ..ScreenConfig::default()
        }
        .normalized();
        assert_eq!(low.capture_fps, 0.5);
        assert_eq!(low.jpeg_quality, 30);
    }
}
