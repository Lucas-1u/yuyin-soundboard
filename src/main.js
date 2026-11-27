import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import "./style.css";

const state = {
  config: null,
  inputs: [],
  outputs: [],
  running: false,
  warnings: [],
};

const app = document.getElementById("app");

function escapeHtml(s) {
  return String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function toast(msg, type = "info") {
  let box = document.getElementById("toast");
  if (!box) {
    box = document.createElement("div");
    box.id = "toast";
    document.body.appendChild(box);
  }
  const el = document.createElement("div");
  el.className = `toast-item ${type}`;
  el.textContent = msg;
  box.appendChild(el);
  setTimeout(() => el.remove(), 4200);
}

async function save() {
  try {
    const warnings = await invoke("save_config", { config: state.config });
    state.warnings = warnings || [];
    if (warnings && warnings.length) {
      toast(`已保存，但有 ${warnings.length} 条警告，请查看底部日志`, "warn");
      render();
    }
  } catch (e) {
    toast(`保存失败: ${e}`, "error");
  }
}

// 在设备列表里找与实际枚举名对应的设备：先精确，再不区分大小写包含匹配。
// cpal 在 Windows 上返回的名字常带括号后缀（如 "CABLE Input (VB-Audio Virtual Cable)"），
// 配置里可能存的是简写 "CABLE Input"，需要模糊匹配才能对上。
function resolveDevice(list, name) {
  if (!name) return null;
  if (list.includes(name)) return name;
  const lower = name.toLowerCase();
  return list.find((n) => n.toLowerCase().includes(lower) || lower.includes(n.toLowerCase())) || null;
}

async function loadAll() {
  try {
    state.config = await invoke("get_config");
    const [inputs, outputs] = await invoke("list_devices");
    state.inputs = inputs;
    state.outputs = outputs;
    // 把配置里的设备名规范化为实际枚举到的完整名，避免"未连接"误报
    const mic = resolveDevice(inputs, state.config.mic_device);
    if (mic) state.config.mic_device = mic;
    const out = resolveDevice(outputs, state.config.output_device);
    if (out) state.config.output_device = out;
    const mon = resolveDevice(outputs, state.config.monitor_device);
    if (mon) state.config.monitor_device = mon;
    state.running = await invoke("is_running");
    render();
  } catch (e) {
    app.innerHTML = `<div class="error">初始化失败: ${escapeHtml(e)}</div>`;
  }
}

function deviceOptions(list, current, allowDefault) {
  let html = allowDefault ? `<option value="">系统默认</option>` : "";
  const resolved = resolveDevice(list, current);
  for (const name of list) {
    const sel = resolved && name === resolved ? " selected" : "";
    html += `<option value="${escapeHtml(name)}"${sel}>${escapeHtml(name)}</option>`;
  }
  if (current && !resolved) {
    html += `<option value="${escapeHtml(current)}" selected>${escapeHtml(current)}（未连接）</option>`;
  }
  return html;
}

function render() {
  const cfg = state.config;
  const clipCards = cfg.clips
    .map(
      (c, i) => `
      <div class="clip-card" data-id="${escapeHtml(c.id)}">
        <div class="clip-head">
          <span class="clip-index">${String(i + 1).padStart(2, "0")}</span>
          <input class="clip-name" value="${escapeHtml(c.name)}" data-field="name" placeholder="音效名称" />
          <button class="btn-play" data-action="play" title="试听">▶</button>
          <button class="btn-icon danger" data-action="delete" title="删除">✕</button>
        </div>
        <div class="clip-row">
          <label>音频文件</label>
          <button class="btn-file" data-action="pick" title="选择音频文件">${escapeHtml(shortPath(c.path))}</button>
        </div>
        <div class="clip-row">
          <label>快捷键</label>
          <input class="hotkey-input" value="${escapeHtml(c.hotkey)}" data-field="hotkey"
                 placeholder="点击后按键（Esc 取消）" data-index="${i}" readonly />
          <span class="hotkey-status" id="hk-${i}"></span>
        </div>
        <div class="clip-row">
          <label>音量</label>
          <input type="range" min="0" max="2" step="0.05" value="${c.volume}" data-field="volume" />
          <span class="vol-val">${Number(c.volume).toFixed(2)}</span>
        </div>
      </div>`
    )
    .join("");

  app.innerHTML = `
    <header class="topbar">
      <div class="brand">
        <span class="logo">🔊</span>
        <div>
          <h1>语印音效板</h1>
          <p>按快捷键，在游戏语音里播放你的音效</p>
        </div>
      </div>
      <div class="engine-control">
        <span class="status-dot ${state.running ? "on" : "off"}"></span>
        <span class="status-text">${state.running ? "引擎运行中" : "引擎已停止"}</span>
        <button id="engine-btn" class="btn-primary ${state.running ? "stop" : ""}">
          ${state.running ? "停止引擎" : "启动引擎"}
        </button>
        <button id="stop-btn" class="btn-secondary">⏹ 中止</button>
      </div>
    </header>

    <main class="layout">
      <section class="panel settings">
        <h2>音频设置</h2>
        <div class="field">
          <label>麦克风（你的真实声音）</label>
          <select id="mic-device">${deviceOptions(state.inputs, cfg.mic_device, true)}</select>
        </div>
        <div class="field">
          <label>输出设备（选 VB-CABLE 的 CABLE Input）</label>
          <select id="output-device">${deviceOptions(state.outputs, cfg.output_device, false)}</select>
        </div>
        <div class="hint">
          游戏语音软件里把麦克风设为 <b>CABLE Output</b>；本程序会把「你的声音 + 音效」混合后送到那里。
        </div>
        <label class="switch-row">
          <input type="checkbox" id="mix-enabled" ${cfg.mix_enabled ? "checked" : ""} />
          <span>启用混音（关闭则只输出麦克风原声）</span>
        </label>
        <label class="switch-row">
          <input type="checkbox" id="exclusive" ${cfg.exclusive ? "checked" : ""} />
          <span>切换模式（按新音效时停止上一个）</span>
        </label>
        <label class="switch-row">
          <input type="checkbox" id="monitor-enabled" ${cfg.monitor_enabled ? "checked" : ""} />
          <span>本地监听（自己也在耳机里听到音效）</span>
        </label>
        <div class="field">
          <label>监听设备（留空 = 系统默认扬声器/耳机）</label>
          <select id="monitor-device">${deviceOptions(state.outputs, cfg.monitor_device, true)}</select>
        </div>
        <div class="hint">
          本地监听只播放音效、不混入你的麦克风声音，避免耳机里听到自己说话产生回声/啸叫。
        </div>
        <div class="field">
          <label>中止快捷键（点击后按键录制，停止所有音效）</label>
          <div style="display:flex;align-items:center;gap:8px">
            <input class="hotkey-input" value="${escapeHtml(cfg.stop_hotkey)}" data-field="stop-hotkey"
                   placeholder="点击后按键（Esc 取消）" data-index="-1" readonly />
            <span class="hotkey-status" id="hk-stop"></span>
          </div>
        </div>
        <div class="field">
          <label>麦克风音量 <span class="vol-val" id="mic-vol-val">${Number(cfg.mic_volume).toFixed(2)}</span></label>
          <input type="range" id="mic-volume" min="0" max="2" step="0.05" value="${cfg.mic_volume}" />
        </div>
        <div class="field">
          <label>音效总音量 <span class="vol-val" id="clip-vol-val">${Number(cfg.clip_volume).toFixed(2)}</span></label>
          <input type="range" id="clip-volume" min="0" max="2" step="0.05" value="${cfg.clip_volume}" />
        </div>
        <button id="refresh-devices" class="btn-secondary">刷新设备列表</button>
      </section>

      <section class="panel clips-panel">
        <div class="clips-header">
          <h2>音效列表 <span class="count">${cfg.clips.length}</span></h2>
          <button id="add-clip" class="btn-primary">+ 添加音效</button>
        </div>
        <div class="clips-grid">
          ${clipCards || '<div class="empty">还没有音效，点击右上角「添加音效」开始。</div>'}
        </div>
      </section>
    </main>

    ${
      state.warnings.length
        ? `<footer class="warnings"><b>警告日志</b>${state.warnings.map((w) => `<div>${escapeHtml(w)}</div>`).join("")}</footer>`
        : ""
    }
  `;

  bindEvents();
  validateAllHotkeys();
}

function shortPath(p) {
  if (!p) return "点击选择音频文件…";
  const parts = p.replace(/\\/g, "/").split("/");
  return parts.slice(-2).join("/");
}

function bindEvents() {
  document.getElementById("engine-btn").onclick = async (e) => {
    const btn = e.currentTarget;
    btn.disabled = true;
    try {
      if (state.running) {
        await invoke("stop_engine");
        state.running = false;
        toast("引擎已停止");
      } else {
        const warnings = await invoke("start_engine");
        state.running = true;
        state.warnings = warnings || [];
        toast("引擎已启动，去游戏里试试快捷键吧", "success");
      }
      render();
    } catch (err) {
      toast(`操作失败: ${err}`, "error");
    } finally {
      btn.disabled = false;
    }
  };

  document.getElementById("stop-btn").onclick = async () => {
    try {
      await invoke("stop_playback");
      toast("已中止当前播放");
    } catch (err) {
      toast(`中止失败: ${err}`, "error");
    }
  };

  document.getElementById("refresh-devices").onclick = async () => {
    const [inputs, outputs] = await invoke("list_devices");
    state.inputs = inputs;
    state.outputs = outputs;
    render();
    toast("设备列表已刷新");
  };

  document.getElementById("add-clip").onclick = async () => {
    const selected = await open({
      multiple: true,
      filters: [{ name: "音频文件", extensions: ["mp3", "wav", "ogg", "flac", "m4a", "aac"] }],
    });
    if (!selected) return;
    const files = Array.isArray(selected) ? selected : [selected];
    for (const path of files) {
      const name = path.replace(/\\/g, "/").split("/").pop().replace(/\.[^.]+$/, "");
      const used = new Set(state.config.clips.map((c) => c.hotkey));
      let hotkey = "";
      for (let n = 1; n <= 99; n++) {
        const candidate = `Ctrl+Alt+${n}`;
        if (!used.has(candidate)) { hotkey = candidate; break; }
      }
      state.config.clips.push({
        id: crypto.randomUUID(),
        name,
        path,
        hotkey,
        volume: 1.0,
      });
    }
    await save();
    render();
    toast(`已添加 ${files.length} 个音效`, "success");
  };

  document.querySelectorAll(".clip-card").forEach((card) => {
    const id = card.dataset.id;
    const clip = state.config.clips.find((c) => c.id === id);

    card.querySelector('[data-action="play"]').onclick = () => {
      invoke("play_clip", { id }).catch((e) => toast(`播放失败: ${e}`, "error"));
    };
    card.querySelector('[data-action="delete"]').onclick = async () => {
      state.config.clips = state.config.clips.filter((c) => c.id !== id);
      await save();
      render();
    };
    card.querySelector('[data-action="pick"]').onclick = async () => {
      const path = await open({
        filters: [{ name: "音频文件", extensions: ["mp3", "wav", "ogg", "flac", "m4a", "aac"] }],
      });
      if (!path) return;
      clip.path = path;
      if (!clip.name || clip.name.startsWith("音轨")) {
        clip.name = path.replace(/\\/g, "/").split("/").pop().replace(/\.[^.]+$/, "");
      }
      await save();
      render();
    };

    card.querySelectorAll("[data-field]").forEach((el) => {
      const field = el.dataset.field;
      if (field === "hotkey") {
        setupHotkeyRecording(el);
        return;
      }
      const handler = async () => {
        let value = el.value;
        if (field === "volume") {
          value = Number(value);
          card.querySelector(".vol-val").textContent = Number(value).toFixed(2);
        }
        clip[field] = value;
        await save();
      };
      el.addEventListener("change", handler);
      if (field === "volume") el.addEventListener("input", handler);
    });
  });

  const mic = document.getElementById("mic-device");
  mic.onchange = async () => { state.config.mic_device = mic.value; await save(); };
  const out = document.getElementById("output-device");
  out.onchange = async () => { state.config.output_device = out.value; await save(); };
  const mix = document.getElementById("mix-enabled");
  mix.onchange = async () => { state.config.mix_enabled = mix.checked; await save(); };
  const exclusive = document.getElementById("exclusive");
  exclusive.onchange = async () => { state.config.exclusive = exclusive.checked; await save(); };
  const monitorEnabled = document.getElementById("monitor-enabled");
  monitorEnabled.onchange = async () => {
    state.config.monitor_enabled = monitorEnabled.checked;
    await save();
    toast(monitorEnabled.checked ? "本地监听已开启" : "本地监听已关闭");
  };
  const monitorDevice = document.getElementById("monitor-device");
  monitorDevice.onchange = async () => {
    state.config.monitor_device = monitorDevice.value;
    await save();
    if (state.running) toast("监听设备已更换，请点一次「停止」再「启动」生效", "warn");
  };

  const stopHk = document.querySelector('[data-field="stop-hotkey"]');
  if (stopHk) setupHotkeyRecording(stopHk);
  const micVol = document.getElementById("mic-volume");
  micVol.oninput = () => { document.getElementById("mic-vol-val").textContent = Number(micVol.value).toFixed(2); };
  micVol.onchange = async () => { state.config.mic_volume = Number(micVol.value); await save(); };
  const clipVol = document.getElementById("clip-volume");
  clipVol.oninput = () => { document.getElementById("clip-vol-val").textContent = Number(clipVol.value).toFixed(2); };
  clipVol.onchange = async () => { state.config.clip_volume = Number(clipVol.value); await save(); };
}

// ===== 快捷键录制：点击输入框后直接按键即可捕获组合键 =====
const MODIFIER_CODES = new Set([
  "ControlLeft", "ControlRight", "AltLeft", "AltRight",
  "ShiftLeft", "ShiftRight", "MetaLeft", "MetaRight", "AltGraph",
]);
const UNSUPPORTED_KEYS = new Set([
  "ContextMenu", "IntlBackslash", "IntlRo", "IntlYen",
]);
let recordingInput = null; // 当前正在录制的 input 元素

function keyNameFromEvent(e) {
  let code = e.code;
  if (!code || MODIFIER_CODES.has(code)) return null;
  if (UNSUPPORTED_KEYS.has(code)) return null;
  // 少数浏览器 code 与 muda 命名差异
  if (code === "OSLeft" || code === "OSRight") return null;
  return code;
}

async function startRecording(el) {
  if (recordingInput && recordingInput !== el) cancelRecording();
  recordingInput = el;
  el.classList.add("recording");
  el.value = "";
  el.placeholder = "请按下组合键…";
  const span = el.parentElement.querySelector(".hotkey-status");
  if (span) {
    span.textContent = "● 录制中";
    span.className = "hotkey-status recording";
  }
  try { await invoke("suspend_hotkeys"); } catch (_) {}
}

function getHotkeyByIndex(idx) {
  return idx === -1 ? (state.config.stop_hotkey || "") : (state.config.clips[idx]?.hotkey || "");
}

function setHotkeyByIndex(idx, value) {
  if (idx === -1) state.config.stop_hotkey = value;
  else state.config.clips[idx].hotkey = value;
}

function cancelRecording() {
  if (!recordingInput) return;
  const el = recordingInput;
  recordingInput = null;
  const idx = Number(el.dataset.index);
  el.value = getHotkeyByIndex(idx);
  el.classList.remove("recording");
  el.placeholder = "点击后按键（Esc 取消）";
  const span = el.parentElement.querySelector(".hotkey-status");
  if (span) validateHotkeyInput(el, el.value);
  invoke("resume_hotkeys").catch(() => {});
}

async function finishRecording(el, combo) {
  recordingInput = null;
  el.value = combo;
  el.classList.remove("recording");
  el.placeholder = "点击后按键（Esc 取消）";
  const idx = Number(el.dataset.index);
  setHotkeyByIndex(idx, combo);
  if (combo) {
    await validateHotkeyInput(el, combo);
    await save();
    const span = el.parentElement.querySelector(".hotkey-status");
    const ok = span && span.classList.contains("ok");
    toast(ok ? `快捷键已设置为 ${combo}` : `快捷键 ${combo} 格式不被支持`, ok ? "success" : "warn");
  } else {
    await save();
    const span = el.parentElement.querySelector(".hotkey-status");
    if (span) { span.textContent = ""; span.className = "hotkey-status"; }
    toast("快捷键已清空", "info");
  }
  await invoke("resume_hotkeys").catch(() => {});
}

function setupHotkeyRecording(el) {
  el.addEventListener("focus", () => startRecording(el));
  el.addEventListener("blur", () => {
    // 失焦时若仍在录制（尚未按出完整组合键），视为取消
    if (recordingInput === el) cancelRecording();
  });
  el.addEventListener("keydown", async (e) => {
    if (recordingInput !== el) return;
    e.preventDefault();
    e.stopPropagation();

    if (e.key === "Escape") {
      cancelRecording();
      el.blur();
      return;
    }
    if (e.key === "Backspace" && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
      // 退格清空：把快捷键置空
      await finishRecording(el, "");
      el.blur();
      return;
    }

    const mods = [];
    if (e.ctrlKey) mods.push("Ctrl");
    if (e.altKey) mods.push("Alt");
    if (e.shiftKey) mods.push("Shift");
    if (e.metaKey) mods.push("Super");

    const key = keyNameFromEvent(e);
    if (!key) {
      // 只按了修饰键：实时预览
      el.value = mods.length ? mods.join("+") + " + …" : "请按下组合键…";
      return;
    }

    const combo = [...mods, key].join("+");
    await finishRecording(el, combo);
    el.blur();
  });
}

async function validateHotkeyInput(el, value) {
  const span = el.parentElement.querySelector(".hotkey-status");
  if (!value.trim()) {
    if (span) span.textContent = "";
    return;
  }
  try {
    const ok = await invoke("validate_hotkey", { hotkey: value });
    if (span) {
      span.textContent = ok ? "✓" : "✗ 格式错误";
      span.className = `hotkey-status ${ok ? "ok" : "bad"}`;
    }
  } catch (_) {}
}

async function validateAllHotkeys() {
  for (const input of document.querySelectorAll(".hotkey-input")) {
    await validateHotkeyInput(input, input.value);
  }
}

listen("clip-stopped", () => {
  document.querySelectorAll(".clip-card.playing").forEach((c) => c.classList.remove("playing"));
  toast("已中止播放");
});

listen("clip-played", (event) => {
  const card = document.querySelector(`.clip-card[data-id="${event.payload}"]`);
  if (card) {
    card.classList.add("playing");
    setTimeout(() => card.classList.remove("playing"), 220);
  }
});

loadAll();
