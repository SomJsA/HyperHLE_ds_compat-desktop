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

## R7 显示设置

Linux 和 macOS 启动器默认选择智能分辨率，使用 SDL 实际绘制像素决定游戏视野，支持 Retina 缩放。原味模式保留 3∶2。自定义可保存输出宽高和 1–4 倍内部倍率。显卡不支持指定独占模式时使用指定尺寸的窗口。实际输出与来宾尺寸可在 `[DSdesktopR7]` 启动日志核对。

CLI 可用 `r09-launcher --display smart`、`--display original` 或 `--display custom 1280x720 2` 保存显示模式，再用 `--launch` 启动。继续沿用 R0.9 用户资料目录与资源导入方式。

## R8 帧率设置

Linux 和 macOS 可在 **Display settings → Frame limit** 选择 30、60、70、90、120、144、165、240、360、480 或 540 FPS，以及两种不限帧模式。命令行可单独执行 `r09-launcher --fps-limit off`、`r09-launcher --fps-limit 60` 或 `r09-launcher --fps-limit 30` 保存设置，再用 `r09-launcher --launch` 启动。显式选择优先于 `touchHLE_options.txt`，没有选择过时保留运行时默认值和已有配置。直接运行 `touchHLE` 或通过 Linux 脚本带 IPA 路径启动时，请使用运行时参数 `--fps-limit=off`。

Unlimited 解除游戏呈现的定时等待，保留驱动的默认同步策略和手动指定的 `TOUCHHLE_DS_FPS_CAP`。选择 **Unlimited (VSync off)** 或运行 `r09-launcher --fps-limit immediate` 会仅对游戏进程请求关闭垂直同步，并清除继承的额外限帧。这个选项可能增加功耗或出现画面撕裂。实际显示帧率仍取决于驱动、桌面合成和显示器。

## R7 桌面打包

R7 桌面测试包使用 `package.py --r7-beta`。如使用经过验证的较早构建，传入 `--runtime-source <提交>`。打包器通过运行时启动输出核对该提交，并记录运行时与打包源码的提交。macOS 可用 `--archive-only` 只交付签名状态已核验的 `.app` 压缩包。

## R8 调试

在「调试 · 帧转储」中选择单帧、连续图像带时间戳或只记帧时间。启动游戏后按 F10 开始，Mac 可能需要按 Fn + F10。数据目录下的 `FrameDumps` 为每次启动单独建文件夹。连续图像最多录两秒或约 256 MiB，单次运行的图像总量上限为 512 MiB。时间模式最多录十秒。录制时再按一次可以提前结束。图像读取会影响帧率，测性能时请选择关闭。CSV 记录交换前的游戏画面时间，不能用来判定显示器实际刷新率。

The Debug menu offers one image, consecutive images with timestamps, and timing only. Press F10 during gameplay to start or stop a recording. On macOS you may need Fn + F10. Each launch gets its own folder in `FrameDumps` under the data directory. Image capture stops after two seconds or about 256 MiB, with a 512 MiB total per launch. Timing runs for up to ten seconds. Disable capture for performance tests. CSV timestamps precede buffer swaps and do not measure physical display refreshes.

日语设置使用日文操作教学。原版日文资源中有占位符，游戏主菜单和缺失文本沿用英文。

The Japanese setting uses Japanese control tutorials. The original Japanese text bank contains placeholders, so the game menus and missing entries use English.

## 构建验证

私有仓库的 **R0.9 Desktop Candidate** 工作流由手动触发，可选单一平台或全平台。桌面编译使用仓库锁定的 Dynarmic、libxml2、OpenAL Soft 和 stb，以及内置的 rust-sdl2。云端验证包括可执行文件架构、原生 CLI 启动和打包。原 IPA 的游玩证据单列。

`all` 和 `macos` 选择 Apple Silicon。需要 Intel Mac 实验包时，显式选择 `macos-x86_64`。Intel 旧包可在私有 RC1 中查阅。当前 macOS 发布与实玩验收以 Apple Silicon 为目标。

iOS 由独立仓库负责。[独立 iOS 仓库](https://github.com/SomJsA/DeadSpaceLegacy-iOS-NoJIT)
