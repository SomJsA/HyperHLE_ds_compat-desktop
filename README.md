# HyperHLE_ds_compat-desktop

Dead Space Mobile 的桌面兼容层源码，Windows、Linux 和 macOS 共用开发与构建矩阵。

**R7公开测试版**提供 Linux x86_64 和 macOS Apple Silicon 下载。Linux 的 DEB 安装、菜单和进关在 Debian 虚拟机验证，软件渲染实测宽屏第一章。macOS 在 M1 实测智能分辨率、原味横屏和第一章。Linux 真机 GPU／Wayland 和 Mac Retina 2× 尚待测试。桌面包需要自备原版 1.3.34 IPA 或兼容的 `vandal.marker`。 [R7 下载和测试说明](https://github.com/SomJsA/DeadSpaceMobile-Restored/releases/tag/20261211-r7-desktop-beta1)

The **R7 Public Beta** is available for Linux x86_64 and Apple Silicon macOS. The Linux DEB install, menus, and chapter entry were tested in a Debian VM, with widescreen Chapter 1 tested under software rendering. An M1 Mac was used to test Smart Resolution, original landscape mode, and Chapter 1. Native Linux GPU and Wayland testing and Mac Retina 2× testing are pending. Bring your own original 1.3.34 IPA or a compatible `vandal.marker`. [R7 downloads and test notes](https://github.com/SomJsA/DeadSpaceMobile-Restored/releases/tag/20261211-r7-desktop-beta1)

[五平台入口与问题反馈 / All platforms and issue reports](https://github.com/SomJsA/DeadSpaceMobile-Restored) · [历史 0.9 桌面文档 / Historical 0.9 desktop documentation](tools/r09-desktop/README.md)

# HyperHLE

**HyperHLE** is an independent fork of the touchHLE project. To avoid any confusion with the upstream repository, please review the key characteristics and context of this fork below.

---

Hey everyone, HyperHLE hasn't received any updates for three months now, but KlugKlugTG has picked up where I left off—games run better there. Here is the link to his fork https://github.com/KlugKlugTG/HyperHLE-Fork

## Key Features
* **Clean Codebase:** Developed completely independently without using or copying any code from touchHLE's GerritHub.
* **Completely Independent:** HyperHLE is a standalone project. It is **not** supported, endorsed, or maintained by the original touchHLE developers.

---

## Community

Join the [HyperHLE Discord server](discord.gg/ZpEkAV47H9) to discuss the project and get involved.

---

## Thanks

We stand on the shoulders of giants. Even despite our past differences and the strict boundaries between our communities, we still acknowledge the foundational work done by the creators. Thank you to:

* **The original touchHLE project contributors** (including **hikari_no_yume/ciciplusplus**), who designed the codebase, frameworks, and architecture that made early iOS emulation a reality.
* Everyone who has contributed to the original project or supported its contributors financially.
* The authors of and contributors to the many libraries used by this ecosystem: [dynarmic](https://github.com/merryhime/dynarmic), [rust-macho](https://github.com/flier/rust-macho), [SDL](https://libsdl.org/), [rust-sdl2](https://github.com/Rust-SDL2/rust-sdl2), [stb\_image](https://github.com/nothings/stb), Imagination Technologies' [PVRTC decompressor](https://github.com/powervr-graphics/Native_SDK/blob/master/framework/PVRCore/texture/PVRTDecompress.cpp), [openal-soft](https://github.com/kcat/openal-soft), [hound](https://github.com/ruuda/hound), [caf](https://github.com/rustaudio/caf), [Symphonia](https://github.com/pdeljanov/Symphonia), [RustType](https://gitlab.redox-os.org/redox-os/rusttype), [the Liberation fonts](https://github.com/liberationfonts/liberation-fonts), [the Noto CJK fonts](https://github.com/googlefonts/noto-cjk), [rust-plist](https://github.com/ebarnard/rust-plist), [nibarchive](https://github.com/michaelwright235/nibarchive), [quick-xml](https://github.com/tafia/quick-xml), [gl-rs](https://github.com/brendanzab/gl-rs), [cargo-license](https://github.com/onur/cargo-license), [cc-rs](https://github.com/rust-lang/cc-rs), [cmake-rs](https://github.com/rust-lang/cmake-rs), [cargo-ndk](https://github.com/bbqsrc/cargo-ndk), [cargo-ndk-android-gradle](https://github.com/willir/cargo-ndk-android-gradle), [md-5 and sha1](https://github.com/RustCrypto/hashes), [yore](https://github.com/bonega/yore), [encoding_rs](https://github.com/hsivonen/encoding_rs), [corosensei](https://github.com/Amanieu/corosensei) and the Rust standard library.
* The Skyline emulator project (RIP), for writing the file management workaround for newer Android versions.
* The [Rust project](https://www.rust-lang.org/) generally.
* The various people out there who've documented the iPhone OS platform, officially or otherwise.
* The iOS hacking/jailbreaking community.
* The Free Software Foundation, for making libgcc and libstdc++ copyleft.
* The National Security Agency of the United States of America, for [Ghidra](https://ghidra-sre.org/).
* [GerritForge](http://www.gerritforge.com/) for providing free Gerrit hosting.
* The many contributors to [Gerrit](https://www.gerritcodereview.com/); and all friends who took an interest in the project.
* Developers of early iPhone OS apps and Apple/NeXT for creating such fantastic platforms.

---

## About this fork (`HyperHLE_ds_compat`)

This repository is an **unofficial fork** of
[HyperHLE](https://github.com/HyperHLE/HyperHLE) (commit `2281c14`), which is
itself an independent fork of [touchHLE](https://github.com/touchHLE/touchHLE).
It carries **Dead Space 1.3.34 compatibility work** on top of that base.

- **Not affiliated with or endorsed by** the touchHLE project, the HyperHLE
  project, or Electronic Arts.
- **"Dead Space" is a trademark of Electronic Arts** and is used here only
  descriptively, to identify the application this fork targets.
- Both upstreams are **MPL-2.0**; see `LICENSE` and `NOTICE`.
- A complete list of changes is in `CHANGES.md`.

**No game data is included.** You need your own legally obtained copy of the
application; this repository contains only emulator source code, patches and
documentation.

### Building

See `BUILDING.md`. In short: initialise the git submodules, then build the
vendored `vendor/rust-sdl2` as a `[patch]` dependency (see `Cargo.toml`).

### Running Dead Space

The option `--force-composition` is enabled by default for
`com.ea.deadspace.bv` (see `touchHLE_default_options.txt`), matching upstream
touchHLE v0.3.0's own entry for this app.
