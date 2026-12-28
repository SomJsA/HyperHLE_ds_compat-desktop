//! The launcher UI and the game's native/HD text have independent preferences.
//! Persist "auto", never the locale observed on a particular launch.
use serde_json::Value;
use std::{env, process::Command};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Language {
    pub code: &'static str,
    pub label: &'static str,
    bank: &'static str,
    overlay: &'static str,
    preferred: &'static str,
}

const fn language(
    code: &'static str,
    label: &'static str,
    bank: &'static str,
    overlay: &'static str,
    preferred: &'static str,
) -> Language {
    Language { code, label, bank, overlay, preferred }
}

const ENGLISH: Language = language("en", "English", "ENG_US", "en-original", "en-US,en");
pub(super) const GAMES: [Language; 8] = [
    ENGLISH,
    language("zh", "简体中文", "CHS_CN", "zh-tieba", "zh-Hans,zh"),
    language("fr", "Français", "FRE_FR", "fr-original", "fr-FR,fr"),
    language("de", "Deutsch", "GER_DE", "de-original", "de-DE,de"),
    language("it", "Italiano", "ITA_IT", "it-original", "it-IT,it"),
    // The guest's Japanese UI bank is incomplete. Keep its coherent English menu
    // while rendering the translated instructions and titles in Japanese.
    language("ja", "日本語 (English menus)", "ENG_US", "ja-original", "en-US,en"),
    language("ko", "한국어", "KOR_KR", "ko-original", "ko-KR,ko"),
    language("es", "Español", "SPA_ES", "es-original", "es-ES,es"),
];

fn parse(tag: &str) -> Option<Language> {
    let tag = tag.trim();
    let code = tag.split(['-', '_', '.', '@']).next()?;
    if ["C", "POSIX"].iter().any(|key| code.eq_ignore_ascii_case(key)) {
        return Some(ENGLISH);
    }
    GAMES.into_iter().find(|language| {
        code.eq_ignore_ascii_case(language.code) || tag.eq_ignore_ascii_case(language.bank)
    })
}

fn unix_language(get: &impl Fn(&str) -> Option<String>) -> Language {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(get)
        .find(|value| !value.trim().is_empty())
        .unwrap_or_default();
    if matches!(locale.trim(), "C" | "POSIX") {
        return ENGLISH;
    }
    get("LANGUAGE")
        .and_then(|value| value.split(':').find_map(parse))
        .or_else(|| parse(&locale))
        .unwrap_or(ENGLISH)
}

#[cfg(any(target_os = "macos", test))]
fn apple_language(read: impl Fn(&str) -> Option<String>) -> Option<Language> {
    // Finder commonly supplies no POSIX locale. The per-app AppleLanguages
    // preference takes precedence over the user's global ordered list.
    ["io.github.somjsa.DeadSpaceMobile", "-g"]
        .into_iter()
        .filter_map(read)
        .find_map(|list| {
            list.split([',', '\n'])
                .map(|value| value.trim_matches(|c: char| {
                    c.is_whitespace() || matches!(c, '(' | ')' | '"')
                }))
                .find_map(parse)
        })
}

fn system_language() -> Language {
    #[cfg(target_os = "macos")]
    if let Some(language) = apple_language(|domain| {
        let output = Command::new("/usr/bin/defaults")
            .args(["read", domain, "AppleLanguages"])
            .output()
            .ok()?;
        output.status.success().then(|| String::from_utf8(output.stdout).ok())?
    }) {
        return language;
    }
    unix_language(&|key| env::var(key).ok())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Selection {
    pub ui: &'static str,
    pub game: Language,
    pub hd: bool,
}

const OVERLAYS: [&str; 5] = [
    "TOUCHHLE_DS_CHAPTER_OVERLAY",
    "TOUCHHLE_DS_SUBTITLE_OVERLAY",
    "TOUCHHLE_DS_OBJECTIVE_OVERLAY",
    "TOUCHHLE_DS_TUTORIAL_OVERLAY",
    "TOUCHHLE_DS_QTE_OVERLAY",
];

impl Selection {
    pub fn current(settings: &Value) -> Self {
        Self::resolve(settings, system_language(), |key| env::var(key).ok())
    }

    fn resolve(settings: &Value, system: Language, get: impl Fn(&str) -> Option<String>) -> Self {
        let selected = |keys: [&str; 2], field: &str| {
            keys.into_iter()
                .filter_map(&get)
                .find_map(|value| parse(&value))
                .or_else(|| settings[field].as_str().and_then(parse))
                .unwrap_or(system)
        };
        let ui = selected(["TOUCHHLE_DS_UI_LANGUAGE", "TOUCHHLE_UI_LANGUAGE"], "ui_language");
        let game = selected(["TOUCHHLE_DS_PLAY_LANGUAGE", "TOUCHHLE_DS_TEXT_LANGUAGE"], "language");
        let hd = match get("TOUCHHLE_DS_HD_TEXT").as_deref() {
            Some("1" | "on") => true,
            Some("0" | "off") => false,
            _ => settings["hd_text"].as_bool().unwrap_or(true),
        };
        Self { ui: if ui.code == "zh" { "zh" } else { "en" }, game, hd }
    }

    pub fn apply(self, child: &mut Command) {
        // The runtime reads the bank from the installed IPA in memory. Never
        // inherit a stale exported bank or let the previous save pick the locale.
        child
            .arg(format!("--preferred-languages={}", self.game.preferred))
            .env("TOUCHHLE_DS_PLAY_LANGUAGE", self.game.bank)
            .env("TOUCHHLE_DS_TEXT_LANGUAGE", self.game.overlay)
            .env("TOUCHHLE_DS_UI_LANGUAGE", self.ui)
            .env_remove("TOUCHHLE_DS_TEXT_BANK")
            .env_remove("TOUCHHLE_DS_TEXT_FALLBACK_BANK")
            .env_remove("TOUCHHLE_DS_NATIVE_TEXT_FALLBACK")
            .env("TOUCHHLE_DS_NATIVE_TEXT_PATCH", if self.hd && self.game.code == "zh" { "1" } else { "0" });
        for key in OVERLAYS {
            if self.hd {
                child.env(key, "1");
            } else {
                // These switches check var_os().is_some(), so "0" would enable them.
                child.env_remove(key);
            }
        }
    }
}


pub(super) fn set_preference(settings: &mut Value, flag: &str, value: &str) -> super::Result<()> {
    match (flag, value) {
        ("--language", choice) if choice == "auto" || GAMES.iter().any(|l| l.code == choice) => {
            settings["language"] = choice.into();
        }
        ("--ui-language", "auto" | "en" | "zh") => settings["ui_language"] = value.into(),
        ("--hd-text", "on" | "off") => settings["hd_text"] = (value == "on").into(),
        _ => return Err("Invalid language or HD text option. See --help.".into()),
    }
    Ok(())
}

impl Selection {
    pub fn tr(self, text: &str) -> &str {
        if self.ui != "zh" {
            return text;
        }
        match text {
            "Launch game" => "启动游戏",
            "Debug: input report" => "调试 · 输入报告",
            "Launch and record input for this game" => "启动游戏并记录本次输入",
            "Open input reports" => "打开输入报告文件夹",
            "Reproduce the issue, then quit the game. Review the input report before sharing it." => "复现问题后退出游戏。分享前可先查看输入报告。",
            "Import IPA or marker" => "导入 IPA 或 marker",
            "Graphics guide" => "查看画质说明",
            "Continue" => "继续",
            "R8.5 adds supersampling and more graphics options. Try 1.25× or keep the 1× default. Advanced Lighting is strongly recommended.\n\nR8.5 新增超采样等画质选项。默认 1×，推荐先试 1.25×。强烈推荐开启高级光影。" => "R8.5 新增超采样等画质选项。默认 1×，推荐先试 1.25×。强烈推荐开启高级光影。\n\nR8.5 adds supersampling and more graphics options. Try 1.25× or keep the 1× default. Advanced Lighting is strongly recommended.",
            "Could not open the local graphics guide" => "未能打开本地画质说明",
            "Display settings" => "显示设置",
            "Launcher language" => "启动器语言",
            "Game language" => "游戏与字幕语言",
            "HD text" => "高清文字与字幕",
            "Input, subtitles, video and audio" => "输入、字幕、画面与音频",
            "HD subtitle style" => "高清字幕样式",
            "Classic uses the game's own subtitle rows, timing and visibility. Requires HD text." => "仿原版沿用游戏的断行、时间和字幕开关。需先开启高清文字与字幕。",
            "Current HD" => "当前高清",
            "Classic HD" => "仿原版",
            "Button prompts" => "按键提示",
            "Changes labels only. Your controls stay the same." => "只改变按键提示，保留实际键位。",
            "Follow input" => "自动跟随输入",
            "Keyboard and mouse" => "键鼠",
            "Gyro aiming" => "陀螺仪瞄准",
            "Fine aiming with a compatible controller. Only active while aiming." => "仅在瞄准时通过支持陀螺仪的手柄微调方向。",
            "Render resolution" => "渲染分辨率",
            "Fixed short edge in pixels. This overrides supersampling and keeps the aspect ratio." => "按短边像素固定渲染分辨率，保持宽高比。选定后不再叠加超采样。",
            "Use supersampling" => "沿用超采样设置",
            "Audio buffer" => "音频缓冲",
            "A shorter queue can reduce delay but may cause crackling or gaps." => "较短缓冲可减少延迟，但可能产生杂音或断音。",
            "Standard (6 blocks)" => "标准（6 块）",
            "Short (4 blocks)" => "较短（4 块）",
            "Shortest (3 blocks)" => "最短（3 块）",
            "Back" => "返回",
            "Controller vibration" => "手柄振动",
            "Short pulses when firing or taking damage. Requires a compatible controller." =>
                "开火或受伤时短暂振动。仅对支持振动的手柄生效。",
            "Follow system" => "跟随系统",
            "On" => "开启",
            "Off" => "关闭",
            "Open save and data folder" => "打开存档和数据目录",
            "Quit" => "退出",
            "Game resources installed" => "已安装游戏资源",
            "Import the original 1.3.34 IPA or matching vandal.marker" => "请导入原版 1.3.34 IPA 或对应的 vandal.marker",
            "Select the original 1.3.34 IPA or vandal.marker" => "选择原版 1.3.34 IPA 或 vandal.marker",
            "--file-filter=Game resources | *.ipa *.marker" => "--file-filter=游戏资源 | *.ipa *.marker",
            "Texture tier (2, 4 or 6 times the original)" => "选择纹理倍率（原版、2 倍、4 倍或 6 倍）",
            "original" => "原版",
            "Resolution mode" => "分辨率模式",
            "Debug: frame dump" => "调试 · 帧转储",
            "F10: single image" => "F10 保存单帧",
            "F10: consecutive images with timing" => "F10 连续保存图像和时间戳",
            "F10: timing only" => "F10 只记录帧时间",
            "Saves to FrameDumps in the data folder. Image capture slows the game." => "保存在数据目录的 FrameDumps 下。抓取图像会降低帧率。",
            "Smart (default)" => "智能（默认）",
            "Original 3:2" => "原味 3:2",
            "Custom" => "自定义",
            "Custom output size (WIDTHxHEIGHT)" => "自定义输出尺寸（宽x高）",
            "Internal render scale" => "内部渲染倍率",
            "Window mode" => "窗口模式",
            "Windowed" => "窗口",
            "Fullscreen" => "全屏",
            "Frame limit" => "帧率上限",
            "Supersampling" => "超采样",
            "1× (default)" => "1×（默认）",
            "1.25× (recommended)" => "1.25×（推荐）",
            "Multisample anti-aliasing" => "多重采样抗锯齿",
            "Unlimited" => "无上限",
            "Unlimited (VSync off)" => "无上限（关闭垂直同步）",
            "Action" => "操作",
            "Invalid WIDTHxHEIGHT" => "无效的输出尺寸，请输入宽x高",
            "Set a valid custom output in Display settings" => "请在显示设置中选择有效的自定义尺寸",
            "Set a custom scale of 1 through 4 in Display settings" => "请在显示设置中选择 1 到 4 倍渲染倍率",
            "Another launcher or game is using this R0.9 data directory" => "另一个启动器或游戏正在使用此数据目录",
            "The installed texture tier is incomplete" => "当前安装的纹理档位不完整",
            "The game runtime exited with an error" => "游戏异常退出",
            "Import game resources first" => "请先导入游戏资源",
            "Invalid launcher settings" => "启动器设置无效",
            "Invalid installed resource record" => "已安装资源记录无效",
            "Installed IPA is missing. Import the source again" => "找不到已安装的 IPA，请重新导入",
            "Select the original Dead Space 1.3.34 IPA" => "请选择原版 Dead Space 1.3.34 IPA",
            "Select a 1.3.34 IPA or vandal.marker" => "请选择 1.3.34 IPA 或 vandal.marker",
            "Invalid direct IPA import" => "直接导入 IPA 时请选择原版纹理，并检查文件大小",
            "Duplicate IPA entries" => "IPA 内存在重复条目",
            "The IPA must contain exactly one game application" => "IPA 内应只有一个游戏应用",
            "The IPA is missing the original game resources" => "IPA 缺少原始游戏资源",
            "Source IPA changed during import" => "导入过程中源 IPA 发生变化",
            "Unsupported vandal.marker format" => "不支持此 vandal.marker 格式",
            "Texture tier is missing PACK.json or PNG files" => "纹理档位缺少 PACK.json 或 PNG 文件",
            "The existing marker installation is incomplete" => "已安装的 marker 资源不完整",
            _ => text,
        }
    }
}

#[cfg(test)]
#[path = "language_tests.rs"]
mod tests;
