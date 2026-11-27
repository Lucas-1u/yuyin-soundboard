//! cpal 混音引擎：麦克风采集 + 音效叠加 → 输出到虚拟声卡
use crate::config::{AppConfig, Clip};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleRate, Stream, StreamConfig};
use parking_lot::Mutex;
use rodio::Source;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

const TARGET_RATE: u32 = 48_000;
const MIC_RING_MAX: usize = 48_000 * 2 * 2; // 约 0.2 秒立体声
const MONITOR_RING_MAX: usize = 48_000 * 2 * 2; // 本地监听缓冲，约 0.2 秒立体声

struct ActiveClip {
    samples: Arc<Vec<f32>>,
    pos: usize,
    volume: f32,
}

struct EngineState {
    mic_ring: VecDeque<f32>,
    /// 本地监听缓冲：只放"音效"部分（不含麦克风），避免耳机里听到自己说话产生回声/啸叫
    monitor_ring: VecDeque<f32>,
    active: Vec<ActiveClip>,
    clips: HashMap<String, Arc<Vec<f32>>>,
    mic_volume: f32,
    clip_volume: f32,
    mix_enabled: bool,
    /// 本地监听开关
    monitor_enabled: bool,
}

/// cpal 的 Stream 内部含 *mut ()，不实现 Send。
/// 我们只在创建它的线程上持有并操作，用 unsafe 包装以满足 Tauri State 要求。
#[allow(dead_code)]
struct SendStream(Stream);
unsafe impl Send for SendStream {}

pub struct AudioEngine {
    state: Arc<Mutex<EngineState>>,
    _input: SendStream,
    _output: SendStream,
    /// 本地监听输出流（扬声器/耳机）。设备不可用时为 None，不影响主功能。
    _monitor: Option<SendStream>,
}

/// 列出系统输入/输出设备名
pub fn list_devices() -> (Vec<String>, Vec<String>) {
    let host = cpal::default_host();
    let inputs = host
        .input_devices()
        .map(|ds| ds.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default();
    let outputs = host
        .output_devices()
        .map(|ds| ds.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default();
    (inputs, outputs)
}

fn collect_devices(output: bool) -> Vec<Device> {
    let host = cpal::default_host();
    let ds = if output {
        host.output_devices()
    } else {
        host.input_devices()
    };
    ds.map(|iter| iter.collect()).unwrap_or_default()
}

fn find_device(name: &str, output: bool) -> Option<Device> {
    let devices = collect_devices(output);
    if name.is_empty() {
        return None;
    }
    // 优先精确匹配
    for d in &devices {
        if let Ok(n) = d.name() {
            if n == name {
                return Some(d.clone());
            }
        }
    }
    // 再模糊匹配（不区分大小写）
    let lower = name.to_lowercase();
    for d in &devices {
        if let Ok(n) = d.name() {
            if n.to_lowercase().contains(&lower) {
                return Some(d.clone());
            }
        }
    }
    None
}

/// 把解码后的采样转成 48kHz 立体声交错序列
fn to_stereo_48k(raw: &[f32], channels: usize, src_rate: u32) -> Vec<f32> {
    if channels == 0 || src_rate == 0 {
        return Vec::new();
    }
    let ratio = src_rate as f64 / TARGET_RATE as f64;
    let src_frames = raw.len() / channels;
    let dst_frames = (src_frames as f64 / ratio).ceil() as usize;
    let mut out = Vec::with_capacity(dst_frames * 2);
    for i in 0..dst_frames {
        let src_frame = ((i as f64) * ratio) as usize;
        let base = src_frame * channels;
        if base >= raw.len() {
            break;
        }
        let (l, r) = match channels {
            1 => (raw[base], raw[base]),
            2 => (raw[base], raw[base + 1]),
            _ => {
                // 简单下混：取前两个声道
                let r_idx = (base + 1).min(raw.len() - 1);
                (raw[base], raw[r_idx])
            }
        };
        out.push(l);
        out.push(r);
    }
    out
}

/// 解码音频文件为内存中的 48kHz 立体声采样
pub fn decode_clip(path: &str) -> Result<Vec<f32>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("打开文件失败: {e}"))?;
    let byte_len = file.metadata().map(|m| m.len()).map_err(|e| format!("读取文件信息失败: {e}"))?;
    // rodio 0.21 用 builder 传入 byte_len 并允许 seek，才能正确解码 moov 在尾部的 M4A。
    // 直接用 Decoder::new 会因 byte_len=None 无法 seek 而报 "end of stream"/UnrecognizedFormat。
    let decoder = rodio::decoder::DecoderBuilder::new()
        .with_data(file)
        .with_byte_len(byte_len)
        .with_seekable(true)
        .build()
        .map_err(|e| format!("解码失败（不支持的格式？）: {e}"))?;
    let channels = decoder.channels() as usize;
    let sample_rate = decoder.sample_rate();
    // rodio 0.21 的 Sample = f32（已归一化到 [-1,1]），无需再除以 32768
    let raw: Vec<f32> = decoder.collect();
    if raw.is_empty() {
        return Err("音频文件没有采样数据".into());
    }
    // 峰值归一化到 1.0：部分 AAC 解码峰值会略超 1.0，先归一化避免叠加麦克风后削波
    let peak = raw.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
    let norm = if peak > 1.0 { 1.0 / peak } else { 1.0 };
    let raw: Vec<f32> = if norm < 1.0 {
        raw.into_iter().map(|s| s * norm).collect()
    } else {
        raw
    };
    Ok(to_stereo_48k(&raw, channels, sample_rate))
}

fn stream_config() -> StreamConfig {
    StreamConfig {
        channels: 2,
        sample_rate: SampleRate(TARGET_RATE),
        buffer_size: cpal::BufferSize::Default,
    }
}

impl AudioEngine {
    /// 启动引擎：打开麦克风输入流与虚拟声卡输出流
    pub fn start(config: &AppConfig) -> Result<Self, String> {
        let host = cpal::default_host();

        let input_dev = if config.mic_device.trim().is_empty() {
            host.default_input_device()
                .ok_or_else(|| "没有找到麦克风输入设备".to_string())?
        } else {
            find_device(&config.mic_device, false)
                .ok_or_else(|| format!("找不到麦克风设备: {}", config.mic_device))?
        };

        let output_dev = find_device(&config.output_device, true).ok_or_else(|| {
            format!(
                "找不到输出设备 '{}'。请先安装 VB-CABLE，或在设置里选择正确的输出设备。",
                config.output_device
            )
        })?;

        let in_name = input_dev.name().unwrap_or_default();
        let out_name = output_dev.name().unwrap_or_default();

        // 本地监听设备：未指定则用系统默认输出（扬声器/耳机）
        let monitor_dev = if config.monitor_device.trim().is_empty() {
            host.default_output_device()
        } else {
            find_device(&config.monitor_device, true)
        };

        let state = Arc::new(Mutex::new(EngineState {
            mic_ring: VecDeque::with_capacity(MIC_RING_MAX),
            monitor_ring: VecDeque::with_capacity(MONITOR_RING_MAX),
            active: Vec::new(),
            clips: HashMap::new(),
            mic_volume: config.mic_volume,
            clip_volume: config.clip_volume,
            mix_enabled: config.mix_enabled,
            monitor_enabled: config.monitor_enabled,
        }));

        // 输入回调：麦克风 → 环形缓冲区
        let s_in = state.clone();
        let in_cfg = stream_config();
        let input = input_dev
            .build_input_stream(
                &in_cfg,
                move |data: &[f32], _| {
                    let mut s = s_in.lock();
                    for &v in data {
                        s.mic_ring.push_back(v);
                    }
                    while s.mic_ring.len() > MIC_RING_MAX {
                        s.mic_ring.pop_front();
                    }
                },
                |e| eprintln!("[yuyin] 输入流错误: {e}"),
                None,
            )
            .map_err(|e| format!("打开麦克风 '{}' 失败: {e}", in_name))?;

        // 输出回调：麦克风 + 音效 → 虚拟声卡
        let s_out = state.clone();
        let out_cfg = stream_config();
        let output = output_dev
            .build_output_stream(
                &out_cfg,
                move |data: &mut [f32], _| {
                    let mut s = s_out.lock();
                    for frame in data.chunks_mut(2) {
                        let (ml, mr) = if s.mic_ring.len() >= 2 {
                            (
                                s.mic_ring.pop_front().unwrap_or(0.0),
                                s.mic_ring.pop_front().unwrap_or(0.0),
                            )
                        } else {
                            (0.0, 0.0)
                        };

                        let mut l = ml * s.mic_volume;
                        let mut r = mr * s.mic_volume;

                        let clip_volume = s.clip_volume;
                        let monitor_enabled = s.monitor_enabled;
                        let mut clip_l = 0.0f32;
                        let mut clip_r = 0.0f32;
                        if s.mix_enabled && !s.active.is_empty() {
                            for clip in s.active.iter_mut() {
                                if clip.pos + 1 < clip.samples.len() {
                                    let v = clip.samples[clip.pos] * clip.volume * clip_volume;
                                    let vr = clip.samples[clip.pos + 1] * clip.volume * clip_volume;
                                    l += v;
                                    r += vr;
                                    clip_l += v;
                                    clip_r += vr;
                                    clip.pos += 2;
                                }
                            }
                            s.active.retain(|c| c.pos + 1 < c.samples.len());
                        }

                        // 本地监听缓冲只写音效部分（不含麦克风），避免耳机里听到自己说话产生回声/啸叫
                        // 每帧都写入（静音帧写 0），保证监听流与主输出按相同速率消费，不会累积延迟
                        if monitor_enabled {
                            s.monitor_ring.push_back(clip_l.clamp(-1.0, 1.0));
                            s.monitor_ring.push_back(clip_r.clamp(-1.0, 1.0));
                            while s.monitor_ring.len() > MONITOR_RING_MAX {
                                s.monitor_ring.pop_front();
                                s.monitor_ring.pop_front();
                            }
                        }

                        frame[0] = l.clamp(-1.0, 1.0);
                        if frame.len() > 1 {
                            frame[1] = r.clamp(-1.0, 1.0);
                        }
                    }
                },
                |e| eprintln!("[yuyin] 输出流错误: {e}"),
                None,
            )
            .map_err(|e| format!("打开输出设备 '{}' 失败: {e}", out_name))?;

        // 本地监听输出流：把 monitor_ring 里的音效送到耳机/扬声器
        // 监听设备打不开时静默降级（不影响主输出），所以这里只用 eprintln 而不返回 Err
        let s_mon = state.clone();
        let mon_cfg = stream_config();
        let monitor = if let Some(dev) = monitor_dev {
            let name = dev.name().unwrap_or_else(|_| "未知设备".into());
            match dev.build_output_stream(
                &mon_cfg,
                move |data: &mut [f32], _| {
                    let mut s = s_mon.lock();
                    for frame in data.chunks_mut(2) {
                        let (l, r) = if s.monitor_ring.len() >= 2 {
                            (
                                s.monitor_ring.pop_front().unwrap_or(0.0),
                                s.monitor_ring.pop_front().unwrap_or(0.0),
                            )
                        } else {
                            (0.0, 0.0)
                        };
                        frame[0] = l;
                        if frame.len() > 1 {
                            frame[1] = r;
                        }
                    }
                },
                |e| eprintln!("[yuyin] 监听流错误: {e}"),
                None,
            ) {
                Ok(stream) => match stream.play() {
                    Ok(()) => Some(SendStream(stream)),
                    Err(e) => {
                        eprintln!("[yuyin] 启动本地监听设备 '{name}' 失败，已跳过监听: {e}");
                        None
                    }
                },
                Err(e) => {
                    eprintln!("[yuyin] 打开本地监听设备 '{name}' 失败，已跳过监听: {e}");
                    None
                }
            }
        } else {
            eprintln!("[yuyin] 未找到本地监听设备（默认输出），已跳过监听");
            None
        };

        input.play().map_err(|e| e.to_string())?;
        output.play().map_err(|e| e.to_string())?;

        let engine = Self {
            state,
            _input: SendStream(input),
            _output: SendStream(output),
            _monitor: monitor,
        };
        engine.reload_clips(config);
        Ok(engine)
    }

    /// 重新解码并预加载所有音效到内存
    pub fn reload_clips(&self, config: &AppConfig) -> Vec<String> {
        let mut errs = Vec::new();
        let mut map = HashMap::new();
        for clip in &config.clips {
            match decode_clip(&clip.path) {
                Ok(samples) => {
                    map.insert(clip.id.clone(), Arc::new(samples));
                }
                Err(e) => errs.push(format!("{}: {}", clip.name, e)),
            }
        }
        self.state.lock().clips = map;
        errs
    }

    /// 触发一个音效；exclusive=true 时先停止其他正在播放的音效（切换模式）
    pub fn trigger_exclusive(&self, id: &str, volume: f32, exclusive: bool) {
        let mut s = self.state.lock();
        if exclusive {
            s.active.clear();
        }
        if let Some(samples) = s.clips.get(id).cloned() {
            s.active.push(ActiveClip {
                samples,
                pos: 0,
                volume,
            });
        }
    }

    pub fn stop_all(&self) {
        self.state.lock().active.clear();
    }

    pub fn set_mic_volume(&self, v: f32) {
        self.state.lock().mic_volume = v;
    }

    pub fn set_clip_volume(&self, v: f32) {
        self.state.lock().clip_volume = v;
    }

    pub fn set_mix_enabled(&self, enabled: bool) {
        self.state.lock().mix_enabled = enabled;
    }

    /// 运行时切换本地监听开关（清空缓冲避免切换瞬间旧的音效片段被播放）
    pub fn set_monitor_enabled(&self, enabled: bool) {
        let mut s = self.state.lock();
        s.monitor_enabled = enabled;
        s.monitor_ring.clear();
    }

    /// 校验配置里的音效文件是否都能解码
    pub fn validate_clips(config: &AppConfig) -> Vec<String> {
        config.clips.iter().filter_map(|c: &Clip| decode_clip(&c.path).err().map(|e| format!("{}: {}", c.name, e))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_real_m4a() {
        let path = "D:\\Yuyin\\example\\Video Project.m4a";
        match decode_clip(path) {
            Ok(samples) => {
                println!("OK: {} samples ({} ch, {:.2}s)", samples.len(), 2, samples.len() as f64 / 2.0 / TARGET_RATE as f64);
                assert!(samples.len() > 100_000, "采样数异常偏少");
                let peak = samples.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
                println!("peak={peak:.4}");
                assert!(peak > 0.0, "音频全静音");
            }
            Err(e) => panic!("decode_clip 失败: {e}"),
        }
    }
}
