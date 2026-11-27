use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// 音效列表
    pub clips: Vec<Clip>,
    /// 麦克风输入设备名（空字符串表示系统默认）
    pub mic_device: String,
    /// 输出设备名（通常是 CABLE Input）
    pub output_device: String,
    /// 是否启用混音（关闭时直通麦克风）
    pub mix_enabled: bool,
    /// 麦克风音量 0.0 - 2.0
    pub mic_volume: f32,
    /// 音效音量 0.0 - 2.0
    pub clip_volume: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    pub id: String,
    /// 显示名称
    pub name: String,
    /// 音频文件绝对路径
    pub path: String,
    /// 全局热键，如 "Ctrl+Alt+1"
    pub hotkey: String,
    /// 单个音效音量倍率
    pub volume: f32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            clips: Vec::new(),
            mic_device: String::new(),
            output_device: "CABLE Input (VB-Audio Virtual Cable)".into(),
            mix_enabled: true,
            mic_volume: 1.0,
            clip_volume: 1.0,
        }
    }
}

impl Default for Clip {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            path: String::new(),
            hotkey: String::new(),
            volume: 1.0,
        }
    }
}

impl AppConfig {
    pub fn path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("yuyin-soundboard").join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }
}
