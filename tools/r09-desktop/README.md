# Dead Space Mobile 桌面候选 R0.9

| 平台 | 架构 | 开发分支 |
| --- | --- | --- |
| Windows | x86_64 | `main` 的回归基线 |
| Windows | ARM64 | `codex/r0.9-windows-arm64` |
| Linux | x86_64、ARM64 | `codex/r0.9-linux` |
| macOS | Apple Silicon ARM64 | `codex/r0.9-macos` |

各包的 `candidate.json` 记录源码提交、原生二进制架构、散列及本机 CLI 启动结果。测试使用各包自己的资料目录。

## 适配范围

- WinARM、Linux 和 macOS 的目标输入为自备原版 1.3.34 IPA，以及内含同版 IPA 和高清纹理的 `vandal.marker`。
- 三端的安装包均只提供宿主和启动器。WinARM 复用 PC 的资源安装界面。Linux 和 macOS 的启动器可导入原 IPA 或匹配的 marker，并把选中的纹理档传给运行时。游戏内纹理生效须以平台实测判断。
- 四个 0.9 包目前为私有测试草稿。Windows x86_64 的公众发布和旧 IPA 回归由 [PC 发布线](https://github.com/SomJsA/HyperHLE_ds_compat-pc/releases)负责。WinX86 保留为共用源码的构建和回归目标。

## 安装与启动

- **Windows ARM64** 运行 `DeadSpaceMobile-R0.9-Windows-ARM64-Setup.exe`，选择原 IPA 或现有 marker。完成后可从开始菜单或桌面打开 R0.9 启动器。需要 Windows ARM64 和 .NET Framework 4.8.1，启动器为 AnyCPU，游戏运行时为原生 ARM64。安装目录、GameData、Documents、快捷方式和卸载登记均使用独立的 R0.9 标识。
- **Linux x86_64／ARM64** Debian 或 Ubuntu 上用软件安装器打开匹配架构的 `.deb`，或执行 `sudo apt install ./包名.deb`。安装后从应用菜单打开 **Dead Space Mobile R0.9**，导入资源后点 **Launch game**。便携包仍支持 `./Start\ Dead\ Space\ Mobile.sh /绝对路径/DeadSpace.ipa`，无参数时打开启动器。资料目录默认在 XDG 数据目录的 `DeadSpaceMobile/R0.9`。
- **macOS Apple Silicon** 打开 `.pkg` 安装到 Applications，再打开 **Dead Space Mobile.app** 进入资源与显示设置。终端直启仍可运行 `Contents/MacOS/touchHLE`，并传入 IPA 绝对路径。候选 app 使用临时签名，正式安装包签名与公证待独立完成。原有资料目录继续使用 `~/Library/Application Support/SomJsA/DeadSpaceMobile-R0.9`。

Linux 和 macOS 的启动器支持导入原版 1.3.34、选择 marker 的 2×／4×／6× 纹理、窗口模式、帧率和打开资料目录。安装器更新程序文件，已导入资源、配置和存档留在用户资料目录。可通过绝对路径 `TOUCHHLE_USER_DATA_DIR` 指定测试目录。Windows 继续沿用 PC 启动器的配置、输入设置及存档功能。

## 构建验证

私有仓库的 **R0.9 Desktop Candidate** 工作流由手动触发，可选单一平台或全平台。桌面编译使用仓库锁定的 Dynarmic、libxml2、OpenAL Soft 和 stb，以及内置的 rust-sdl2。云端验证包括可执行文件架构、原生 CLI 启动和打包。原 IPA 的游玩证据单列。

`all` 和 `macos` 选择 Apple Silicon。需要 Intel Mac 实验包时，显式选择 `macos-x86_64`。Intel 旧包可在私有 RC1 中查阅。当前 macOS 发布与实玩验收以 Apple Silicon 为目标。

iOS 由独立仓库负责。[独立 iOS 仓库](https://github.com/SomJsA/DeadSpaceLegacy-iOS-NoJIT)
