mod audio;
mod config;
mod hotkey;
mod state;

use audio::AudioEngine;
use config::AppConfig;
use state::AppState;
use tauri::{Manager, Emitter};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

#[tauri::command]
fn get_config(state: tauri::State<'_, AppState>) -> AppConfig {
    state.config.lock().clone()
}

#[tauri::command]
fn save_config(
    config: AppConfig,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<String>, String> {
    config.save()?;
    let mut warnings = Vec::new();

    let old_monitor_device = state.config.lock().monitor_device.clone();
    {
        let mut cfg = state.config.lock();
        *cfg = config.clone();
    }

    // 引擎运行中：同步音量/开关并重新加载音效
    {
        let engine = state.engine.lock();
        if let Some(e) = engine.as_ref() {
            e.set_mic_volume(config.mic_volume);
            e.set_clip_volume(config.clip_volume);
            e.set_mix_enabled(config.mix_enabled);
            e.set_monitor_enabled(config.monitor_enabled);
            warnings.extend(e.reload_clips(&config));
            if old_monitor_device != config.monitor_device {
                // 监听设备在引擎启动时绑定，运行中改设备需重启引擎才生效
                warnings.push("监听设备已更换，请点一次「停止」再「启动」使新设备生效".into());
            }
        }
    }

    // 重新注册热键
    warnings.extend(hotkey::reregister(&app)?);
    Ok(warnings)
}

#[tauri::command]
fn list_devices() -> (Vec<String>, Vec<String>) {
    audio::list_devices()
}

#[tauri::command]
fn validate_hotkey(hotkey: String) -> bool {
    hotkey::is_valid(&hotkey)
}

/// 录制快捷键时先暂停全局热键，避免按下的键立刻触发音效
#[tauri::command]
fn suspend_hotkeys(app: tauri::AppHandle) -> Result<(), String> {
    app.global_shortcut().unregister_all().map_err(|e| e.to_string())
}

/// 录制结束后恢复所有全局热键
#[tauri::command]
fn resume_hotkeys(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    hotkey::reregister(&app)
}

#[tauri::command]
fn start_engine(state: tauri::State<'_, AppState>) -> Result<Vec<String>, String> {
    let config = state.config.lock().clone();
    let warnings = AudioEngine::validate_clips(&config);
    let engine = AudioEngine::start(&config)?;
    *state.engine.lock() = Some(engine);
    Ok(warnings)
}

#[tauri::command]
fn stop_engine(state: tauri::State<'_, AppState>) {
    let mut guard = state.engine.lock();
    if let Some(engine) = guard.as_ref() {
        engine.stop_all();
    }
    *guard = None;
}

#[tauri::command]
fn is_running(state: tauri::State<'_, AppState>) -> bool {
    state.engine.lock().is_some()
}

#[tauri::command]
fn play_clip(id: String, state: tauri::State<'_, AppState>) {
    let cfg = state.config.lock().clone();
    if let Some(clip) = cfg.clips.iter().find(|c| c.id == id) {
        if let Some(e) = state.engine.lock().as_ref() {
            e.trigger_exclusive(&clip.id, clip.volume, cfg.exclusive);
        }
    }
}

#[tauri::command]
fn stop_playback(state: tauri::State<'_, AppState>) {
    if let Some(e) = state.engine.lock().as_ref() {
        e.stop_all();
    }
}

#[tauri::command]
fn stop_all(state: tauri::State<'_, AppState>) {
    if let Some(e) = state.engine.lock().as_ref() {
        e.stop_all();
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    use tauri_plugin_global_shortcut::ShortcutState;
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let state = app.state::<AppState>();
                    let cfg = state.config.lock();

                    // 停止热键优先：按一下立刻中止所有正在播放的音效
                    let is_stop = cfg
                        .stop_hotkey
                        .parse::<tauri_plugin_global_shortcut::Shortcut>()
                        .map(|s| s == *shortcut)
                        .unwrap_or(false);
                    if is_stop {
                        drop(cfg);
                        if let Some(e) = state.engine.lock().as_ref() {
                            e.stop_all();
                        }
                        let _ = app.emit("clip-stopped", ());
                        return;
                    }

                    if let Some(clip) = cfg.clips.iter().find(|c| {
                        c.hotkey
                            .parse::<tauri_plugin_global_shortcut::Shortcut>()
                            .map(|s| s == *shortcut)
                            .unwrap_or(false)
                    }) {
                        let id = clip.id.clone();
                        let volume = clip.volume;
                        let exclusive = cfg.exclusive;
                        drop(cfg);
                        if let Some(e) = state.engine.lock().as_ref() {
                            e.trigger_exclusive(&id, volume, exclusive);
                            let _ = app.emit("clip-played", &id);
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            let config = AppConfig::load();
            app.manage(AppState {
                config: parking_lot::Mutex::new(config),
                engine: parking_lot::Mutex::new(None),
            });
            if let Err(e) = hotkey::reregister(app.handle()) {
                eprintln!("[yuyin] 热键注册警告: {e}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            list_devices,
            validate_hotkey,
            suspend_hotkeys,
            resume_hotkeys,
            start_engine,
            stop_engine,
            is_running,
            play_clip,
            stop_playback,
            stop_all,
        ])
        .run(tauri::generate_context!())
        .expect("启动语印音效板失败");
}
