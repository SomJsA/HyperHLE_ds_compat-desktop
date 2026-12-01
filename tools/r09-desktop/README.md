# Dead Space Mobile 桌面候选 R0.9

| 平台 | 架构 | 开发分支 |
| --- | --- | --- |
| Windows | x86_64 | `main` 的回归基线 |
| Windows | ARM64 | `codex/r0.9-windows-arm64` |
| Linux | x86_64、ARM64 | `codex/r0.9-linux` |
| macOS | Intel x86_64、Apple Silicon | `codex/r0.9-macos` |

各包的 `candidate.json` 记录源码提交、原生二进制架构、散列及本机 CLI 启动结果。候选使用玩家自备的原 IPA。测试使用各包自己的资料目录。

## 启动

- **Windows** 解压后运行 `DeadSpace Launcher.exe`，选择原 IPA 或现有 marker。ARM64 包使用 AnyCPU 启动器，运行时为原生 ARM64。需支持 ARM64 的 Windows 和 .NET Framework 4.8.1。
- **Linux** 解压后运行 `./Start\ Dead\ Space\ Mobile.sh /绝对路径/DeadSpace.ipa`，也可省略 IPA 路径打开内置应用选择器。资料目录默认在 XDG 数据目录的 `DeadSpaceMobile/R0.9`。
- **macOS** 解压后打开 `Dead Space Mobile.app`。经 SDL 创建的 R0.9 资料目录中可放置 `touchHLE_apps`；也可在终端直接运行包内的 `Contents/MacOS/touchHLE` 并传入 IPA 绝对路径。候选 app 使用本地临时签名，正式分发签名与公证另行验收。

Linux 和 macOS 可通过绝对路径环境变量 `TOUCHHLE_USER_DATA_DIR` 指定独立资料目录。并行测试同 Bundle ID 的不同 IPA 时，各用一个目录。Windows 继续使用启动器的 IPA 隔离设置。

## 构建验证

私有仓库的 **R0.9 Desktop Candidate** 工作流由手动触发，可选单一平台或全平台。桌面编译使用仓库锁定的 Dynarmic、libxml2、OpenAL Soft 和 stb，以及内置的 rust-sdl2。云端验证包括可执行文件架构、原生 CLI 启动和打包。原 IPA 的游玩证据单列。

iOS 由独立仓库负责。[独立 iOS 仓库](https://github.com/SomJsA/DeadSpaceLegacy-iOS-NoJIT)
