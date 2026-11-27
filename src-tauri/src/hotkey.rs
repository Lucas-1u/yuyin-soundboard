//! 全局热键注册：热键字符串 → 触发对应音效
use crate::config::AppConfig;
use tauri::Manager;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

/// 根据当前配置重新注册所有全局热键
pub fn reregister(app: &tauri::AppHandle) -> Result<Vec<String>, String> {
    let gs = app.global_shortcut();
    gs.unregister_all().map_err(|e| e.to_string())?;

    let (clips, stop_hotkey): (Vec<_>, String) = {
        let state = app.try_state::<crate::state::AppState>();
        match state {
            Some(s) => {
                let cfg = s.config.lock();
                (cfg.clips.clone(), cfg.stop_hotkey.clone())
            }
            None => {
                let cfg = AppConfig::load();
                (cfg.clips, cfg.stop_hotkey)
            }
        }
    };

    let mut failed = Vec::new();
    // 先注册停止键，避免被音效热键抢占
    if !stop_hotkey.trim().is_empty() {
        if let Err(e) = gs.register(stop_hotkey.as_str()) {
            failed.push(format!("停止热键 ({stop_hotkey}) 注册失败: {e}"));
        }
    }
    for clip in clips {
        if clip.hotkey.trim().is_empty() {
            continue;
        }
        match gs.register(clip.hotkey.as_str()) {
            Ok(_) => {}
            Err(e) => failed.push(format!("{} ({}) 注册失败: {e}", clip.name, clip.hotkey)),
        }
    }
    Ok(failed)
}

/// 校验热键字符串是否合法
pub fn is_valid(hotkey: &str) -> bool {
    hotkey.parse::<Shortcut>().is_ok()
}
