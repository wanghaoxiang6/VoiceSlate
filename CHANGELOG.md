# Changelog

All notable changes to this fork will be documented in this file.

## 0.1.28 · Windows 主分支源码

- 在历史记录中添加「以后问我」、主题时间线、每周回顾和带密码的可迁移备份。
- 保留右侧 Alt 与 F8 录音、默认 Cloud Opus 识别、长文本粘贴和空润色回退。新旧设置合并时保护已选麦克风和服务。
- 纠错建议需确认后应用。私密输入与回顾进展不会额外投递声纹样本。
- [合并与验证说明](docs/voiceslate-growth/INTEGRATION-0.1.28.md)列出了源码、安装包和回退的区别。

## v0.1.0 - 2026-05-08

### Added

- Volcengine STT support with fast and higher-accuracy modes
- Local correction history
- Usage summary and monthly API cost estimates
- Windows fallback hotkey support with `F8`
- Public-release attribution and handoff docs

### Changed

- Rebranded the public fork as `VoiceSlate`
- Switched the default workflow to local-first BYOK usage
- Improved Windows focus restoration and output behavior
- Updated GitHub templates and release metadata for this fork

### Notes

- `Right Alt` remains available but may vary across Windows setups
- `F8` is the stable fallback hotkey
