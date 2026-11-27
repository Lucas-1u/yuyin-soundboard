# 语印音效板

按快捷键，在你的游戏语音里播放提前下载好的音效，同时保留你自己的麦克风声音。

**原理**：程序把「真实麦克风 + 音效」混音后输出到 VB-CABLE 虚拟声卡，游戏语音软件把 CABLE Output 当作麦克风。全程不碰游戏进程，不注入、不 Hook，所以不会被反作弊检测。

## 一、安装依赖（只需一次）

1. 下载并安装 [VB-CABLE](https://vb-audio.com/Cable/index.htm)（驱动包约 1.3 MB）。
   - 安装后重启电脑，系统里会出现 `CABLE Input`（播放设备）和 `CABLE Output`（录音设备）。
2. 安装 [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)（Win11 自带，Win10 一般需要）。

## 二、配置步骤

1. 启动「语印音效板」，点击「启动引擎」。
2. 在游戏语音软件（Discord / QQ / 微信 / TS 等）的麦克风设置里，选择 **CABLE Output**。
3. 回到本程序：
   - 麦克风：选你真实的麦克风
   - 输出设备：选 **CABLE Input**
   - 保持「启用混音」勾选
4. 点击「+ 添加音效」，选择 mp3/wav/ogg/flac/m4a 文件。
5. 给每个音效设置快捷键：**点击快捷键输入框**，然后直接在键盘上按下你想要的组合（例如先按 Ctrl+Alt 再按 1），程序会自动读取并填入。按 Esc 取消录制，按退格清空。默认从 Ctrl+Alt+1 开始。

> 想听到自己的声音？在语音软件里开启「耳机监听 / 回放音量」即可。

## 三、开发 / 构建

```bash
npm install
npm run icons       # 生成占位图标
npm run tauri dev   # 开发模式
npm run tauri build # 打包成安装包
```

## 四、技术栈

- Tauri 2（中文 UI）+ Rust
- cpal：麦克风采集 / 虚拟声卡输出
- rodio：音频文件解码（mp3/wav/ogg/flac/m4a/aac）
- tauri-plugin-global-shortcut：全局热键

## 五、常见问题

- **按快捷键没声音**：确认引擎已启动；确认语音软件麦克风选的是 CABLE Output。
- **只有音效没有我的声音**：确认「启用混音」已勾选，且麦克风设备选对。
- **只有我的声音没有音效**：把音效音量调大；确认音效文件格式受支持。
- **热键没反应**：可能被其他软件占用，换一个组合键试试。
