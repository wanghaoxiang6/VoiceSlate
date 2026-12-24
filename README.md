# VoiceSlate

**把说的话写进当前窗口，把值得再问的那一句留给未来的自己。**

VoiceSlate 是一款面向 Windows 的桌面语音输入工具。把光标放在聊天框、笔记或文档里，按快捷键说话，识别出的文字就能回到光标所在的位置。需要时可以再用 AI 整理措辞。

[使用说明](#第一次听写) · [我的成长](#我的成长) · [资料与隐私](#资料与隐私) · [版本下载](https://github.com/wanghaoxiang6/VoiceSlate/releases) · [MIT 许可](LICENSE)

> **当前主分支 · Windows 0.1.28**　语音输入和「我的成长」现已合并。这里提供源码，下载页暂未发布对应安装包。使用旧版时看不到成长入口。
>
> [本次合并说明](docs/voiceslate-growth/INTEGRATION-0.1.28.md) · [原主分支留档](https://github.com/wanghaoxiang6/VoiceSlate/tree/archive/pre-growth-0.1.28) · [更新记录](CHANGELOG.md)

## 第一次听写

1. 打开设置里的语音识别。默认选用 Cloud Opus，由本机服务转发给火山语音。可使用已配置的服务，或填入自己的服务密钥并保存。只想保留原话，可以关闭 AI 润色。
2. 打开记事本，点一下空白处。按一次右侧 `Alt` 开始录音，说「这周先找五位读者聊聊，再决定是否做专栏」。
3. 再按一次结束。检查记事本里的文字，也可以打开「历史记录」核对结果。

快捷键和按键方式以设置为准。使用默认设置时，`F8` 也可以开始和结束录音。历史里有文字、目标窗口却没收到时，先确认光标仍在可输入的位置。

**经常认错同一个词？** 在历史记录里更正文字，再去语音识别设置查看「纠错建议」。只确认值得重复替换的词。录音时会保留首次识别，后续输出先应用确认过的规则，再按需润色。润色结果为空时保留识别文字。

## 我的成长

**Windows 0.1.28 体验功能，默认关闭。** 假设你上周说过要找五位读者聊聊。这周你可以回到那句话，记下「已经聊了三位，他们更想看真实案例」。以后再看，当时的想法、做决定的原因和后来的进展都在一起。

![“后来呢？”展示读者访谈的原话、原因和后续进展，使用虚构示例](docs/images/growth-follow-up.png)

### 试一次「后来呢？」

1. 打开「历史记录」，在想跟进的那句话旁点 **以后问我**。第一次使用时，按提示开启个人成长。
2. 写下想回顾的事，选好日期，点 **确认保存**。想马上体验就选今天。开启后不会自动把全部旧记录加入成长。
3. 打开「历史记录 → 我的成长 → 后来呢？」，点 **补充进展**。可以打字，也可以点 **说说进展**，停止后先看预览。选择「进行中」「已完成」「改主意」或「暂时搁置」后确认保存。

保存后，进展会出现在原话下面。补充进展的语音不会粘贴到其他窗口。还没想好时可以点「过几天」或「不再问」。

| 想知道什么 | 去哪里看 |
| --- | --- |
| 最近反复提到什么？ | [主题时间线](docs/images/growth-topics.png) 按记录条数和出现天数统计，点开主题能回到原话。 |
| 这周哪些事有了变化？ | [每周回顾](docs/images/growth-weekly.png) 汇总最近七天的记录和你确认过的进展。 |
| 哪些话可以留下？ | [资料与隐私](docs/images/growth-privacy.png) 可选择加入范围、排除应用、设置保留时间或暂停保存。 |

以上界面均使用虚构数据。[项目计划](docs/voiceslate-growth/PLAN.md)记录最初目标，[执行台账](docs/voiceslate-growth/TRACKER.md)和[验证记录](docs/voiceslate-growth/VERIFICATION-0.1.28.md)说明当前进度。

## 资料与隐私

成长回顾在本机整理，不会为此额外上传历史或长期保存录音。**听写和润色仍按你的设置运行**，使用云端服务时，音频或文字会发送给相应服务商。

可选的声纹样本采集默认关闭。主动开启后，符合条件的普通听写会在本机额外保存声音样本。私密输入和回顾进展不进入该采集流程。

备份入口在「历史记录 → 我的成长 → 资料与隐私」。

- **保留文字**　默认保留到你主动删除，超过 5,000 条也不会仅因数量被清理。可另选 30、90 或 365 天，到期会一并清除关联回顾。
- **本机恢复**　自动恢复点依赖当前 Windows 使用者，最多保留最近 7 个有变更的日期。恢复前可预览，只补入缺失记录，跳过已有记录和本机标记为已删除的记录。
- **换电脑**　选择「另存加密备份」，设置至少 10 个字符的密码，保管好 `.vsl` 文件和密码。备份包含历史文字和进展，不含录音、登录信息和服务密钥。密码遗忘后无法找回。
- **导出阅读**　「完整文字导出」生成可直接阅读的 JSON 文件，内容是明文，不能用来恢复。工作数据库也没有整体加密，请妥善保管这些文件。
- **从 0.1.27 升级**　首次启动会从 `voiceslate.db` 建立独立的 `voiceslate-growth.db`，保留旧库。之后两个版本各自新增的记录不会自动同步。回到旧版前，请先在新版另存加密备份。

## 从源码构建和验证

使用 Windows x64、Node.js 24、Rust 的 MSVC 工具链、Visual Studio C++ 生成工具和 WebView2。下面的命令在项目根目录执行。运行时使用本机安装的 Node.js，仓库不附带可执行文件。请使用独立的 Windows 测试环境，避免共用日常资料。

```powershell
npm ci
npm run prepare:desktop
npm run build
npm test -- --maxWorkers=3
node scripts/check-desktop-service.mjs
Set-Location src-tauri
cargo test --locked
cargo build --release --locked --features custom-protocol --bin voiceslate
```

生成的程序位于 `src-tauri/target/release/voiceslate.exe`。请保留同目录中的 `resources`、启动脚本和其他运行文件，单独复制程序会缺少本机服务。完整安装和签名流程仍需单独验证。可选的[声纹辅助服务](scripts/voiceprint_service.py)使用 [Resemblyzer](https://github.com/resemble-ai/Resemblyzer)，用于筛选参与个性化学习的内容，不能保证多人说话时只识别一个人。

本版保留了提示词、翻译、记忆和截图功能。儿童实验模块未随本次桌面功能验收，第三方素材未随仓库分发。启动、语音服务、回填和回归要求见[运行约定](docs/VOICE_RUNTIME_CONTRACT_zh.md)。

## 项目资料

[更新记录](CHANGELOG.md) · [首版说明](docs/releases/v0.1.0.md) · [安全反馈](SECURITY.md) · [项目方向](VISION.md)

VoiceSlate 基于 [OpenTypeless](https://github.com/tover0314-w/opentypeless) 开发，沿用 MIT 许可。详见 [NOTICE](NOTICE) 和 [LICENSE](LICENSE)。
