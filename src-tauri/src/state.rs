use crate::audio::AudioEngine;
use crate::config::AppConfig;
use parking_lot::Mutex;

pub struct AppState {
    pub config: Mutex<AppConfig>,
    pub engine: Mutex<Option<AudioEngine>>,
}
