# 声写 VoxType 使用指南 · Voice typing for Windows

声写 VoxType 是开源的 Windows 10/11 语音输入工具。把光标放在聊天框、文档或编辑器里，按 `Ctrl + Q` 开始听写，再按一次，VoxType 会将最终识别结果粘贴到光标处。

VoxType turns speech into text in Windows apps. Press `Ctrl + Q` to start dictating, then press it again to insert the final transcript. Connect either Doubao ASR or Alibaba Cloud FunASR using your own credentials.

**[下载 Windows x64 安装包 · Download](https://github.com/zkwi/VoxType/releases/latest)** · [项目主页](https://github.com/zkwi/VoxType) · [English README](https://github.com/zkwi/VoxType/blob/main/README.en.md)

## 第一次听写 · First dictation

在 **Assets** 下载 `VoxType_*_x64-setup.exe`。安装后允许 Windows 桌面应用访问麦克风，在「语音与润色服务」中选一种服务，填好凭据并测试连接。打开记事本试说一句，确认出现文字即可开始日常使用。

Install the x64 setup file from **Assets** and allow microphone access in Windows. In **Speech & Polishing**, choose a provider, enter your credentials, and test the connection. Try your first sentence in Notepad.

| 简体中文 | English |
| --- | --- |
| [配置豆包语音控制台 API Key](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Setup-Guide.md#豆包-asr-配置) | [Set up Doubao speech recognition](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Setup-Guide-English.md#doubao-asr-setup) |
| [配置阿里云百炼 FunASR](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Setup-Guide.md#阿里云-funasr-配置) | [Set up Alibaba Cloud FunASR](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Setup-Guide-English.md#alibaba-cloud-funasr-setup) |
| [修改快捷键或启用鼠标中键](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Feature-Guide.md#3-全局触发) | [Change shortcuts or enable middle click](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Feature-Guide-English.md#3-global-triggers) |
| [添加人名和术语热词](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Setup-Guide.md#常用热词) | [Add names and technical terms](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Setup-Guide-English.md#hotwords) |
| [缩短停录后的等待时间](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Feature-Guide.md#15-延迟优化速查) | [Reduce dictation latency](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Feature-Guide-English.md#15-latency-optimization) |
| [录音后没有识别到文字](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Troubleshooting.md#没有识别到文字) | [No text was recognized](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Troubleshooting-English.md#no-text-was-recognized) |
| [有识别结果但没自动粘贴](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Troubleshooting.md#识别成功但没有粘贴) | [Text appears on Home but does not paste](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Troubleshooting-English.md#recognition-works-but-text-is-not-pasted) |

## 常见问题 · Frequently asked questions

### 能离线听写吗？ · Does dictation work offline?

听写需要联网。音频直接发往选定的云端语音识别服务。豆包是默认服务，也可选阿里云。服务商分别管理额度和费用。

Dictation needs an internet connection. Audio goes directly to the selected cloud speech service. Doubao is the default. Each provider sets its own rates and quotas.

### 必须配置大模型吗？ · Do I need an LLM?

普通听写只需语音识别服务。需要整理长段口述时，再[配置 OpenAI 兼容的大模型](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Setup-Guide.md#4-可选配置大模型润色-api)。润色期间再次按触发键，可跳过润色并输出原文。

Basic dictation needs only a speech service. For longer passages you can [configure an OpenAI-compatible model](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Setup-Guide-English.md#4-optional-configure-llm-polishing). Press the recording shortcut during editing to use the original transcript.

### 会发送屏幕内容吗？ · What screen content is shared?

屏幕上下文默认开启。识别时可附带 Windows OCR 文字。启用多模态润色时，默认可发送本轮压缩截图。可在「词库与上下文」中关闭屏幕上下文。最近上下文和自动热词历史默认关闭。[查看数据发送范围](https://github.com/zkwi/VoxType/blob/main/README.md#数据何时发往云端)

Screen context is on by default. Recognition can include text from Windows OCR. If you enable multimodal editing, the model can also receive a compressed screenshot. Turn off screen context in **Vocabulary & Context** to exclude both. Recent context and automatic hotword history start disabled. [Review data sharing](https://github.com/zkwi/VoxType/blob/main/README.en.md#what-goes-to-cloud-services).

## 界面预览 · Interface preview

<img src="https://raw.githubusercontent.com/zkwi/VoxType/main/screenshots/voxtype-0.18.0-home-zh-CN.png" alt="VoxType 中文首页，显示启动方式、配置速览和示例统计" width="820">

在「语音与润色服务」页检查识别连接和可选的润色设置。

Use **Speech & Polishing** to check speech recognition and adjust optional editing.

<img src="https://raw.githubusercontent.com/zkwi/VoxType/main/screenshots/voxtype-0.18.0-services-en.png" alt="VoxType English Speech & Polishing and setup health check" width="820">
