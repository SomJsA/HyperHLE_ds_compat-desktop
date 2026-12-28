//! Launcher for the Linux and Apple Silicon desktop packages.
#[path = "resources.rs"]
mod resources;
#[path = "language.rs"]
mod language;
#[path = "input_report.rs"]
mod input_report;
use language::Selection;
#[path = "../../src/ds_desktop_display.rs"]
mod display;

use resources::Result;
use serde_json::Value;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::{BufReader, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const NAME: &str = "DeadSpaceMobile-Restored R8.9.0Q";

pub fn main() {
    let arguments = env::args_os().skip(1).collect::<Vec<_>>();
    if let Err(error) = run(&arguments) {
        eprintln!("{NAME}: {error}");
        if arguments.is_empty() {
            let selection = Selection::current(&Value::Null);
            let _ = message(selection.tr(&error.to_string()));
        }
        std::process::exit(1);
    }
}

fn run(arguments: &[OsString]) -> Result<()> {
    if arguments == [OsStr::new("--help")] {
        println!("Usage: r09-launcher [--import PATH [original|2|4|6] | --display smart|original|custom [WIDTHxHEIGHT SCALE] | --msaa off|2|4 | --supersample 1|1.25|1.5|1.75|2 | --fps-limit 30|60|70|90|120|144|165|240|360|480|540|off|immediate | --frame-dump off|single|pixels|timing | --ui-language auto|en|zh | --language auto|en|zh|fr|de|it|ja|ko|es | --hd-text on|off | --pad-rumble on|off | --pad-gyro on|off | --subtitle-style modern|classic | --prompt-style auto|keyboard|xbox|playstation | --render-short-edge auto|480|540|720|900|1080|1440 | --audio-buffer 6|4|3 | --launch | --record-input]");
        println!("{NAME} {}", touchHLE_version::VERSION);
        return Ok(());
    }
    let root = data_root()?;
    fs::create_dir_all(&root)?;
    let _lock = lock(&root)?;
    let mut settings = resources::read_settings(&root)?;
    if settings["msaa_samples"].as_u64() == Some(8) {
        settings["msaa_samples"] = 4.into();
        resources::write_settings(&root, &settings)?;
    }
    match arguments {
        [] => gui(&root, &mut settings),
        [flag] if flag == "--launch" => launch(&root, &settings, false).map(|_| ()),
        [flag] if flag == "--record-input" => {
            let report = launch(&root, &settings, true)?.expect("report requested");
            println!("{}", report.display());
            Ok(())
        }
        [flag, mode] if flag == "--frame-dump" => {
            set_frame_dump(&mut settings, mode.to_str().ok_or("Unknown frame dump mode")?)?;
            resources::write_settings(&root, &settings)
        }
        [flag, value] if flag == "--supersample" => {
            set_sampling(&mut settings, value.to_str().ok_or("Invalid render multiplier")?)?;
            resources::write_settings(&root, &settings)
        }
        [flag, value] if flag == "--msaa" => {
            set_msaa(&mut settings, value.to_str().ok_or("Invalid MSAA level")?)?;
            resources::write_settings(&root, &settings)
        }
        [flag, value] if OPTIONS.iter().any(|p| flag == OsStr::new(p.flag)) => {
            let opt = OPTIONS.iter().find(|p| flag == OsStr::new(p.flag)).ok_or("Unknown option")?;
            opt.set(&mut settings, value.to_str().ok_or("Invalid setting")?)?;
            resources::write_settings(&root, &settings)
        }
        [flag, value] if flag == "--pad-rumble" => {
            set_pad_rumble(&mut settings, value.to_str().ok_or("Expected on or off")?)?;
            resources::write_settings(&root, &settings)
        }
        [flag, fps] if flag == "--fps-limit" => {
            set_frame_limit(&mut settings, fps.to_str().ok_or("Invalid frame limit")?)?;
            resources::write_settings(&root, &settings)
        }
        [flag, value] if flag == "--language" || flag == "--ui-language" || flag == "--hd-text" => {
            language::set_preference(
                &mut settings,
                flag.to_str().unwrap(),
                value.to_str().ok_or("Invalid language or HD text option")?,
            )?;
            resources::write_settings(&root, &settings)
        }
        [flag, mode, fields @ ..] if flag == "--display" => {
            let mode = mode.to_str().ok_or("Invalid display mode")?;
            let custom = match fields {
                [] if matches!(mode, "smart" | "original") => None,
                [size, scale] if mode == "custom" => {
                    let size = size.to_str().and_then(display::parse_output).ok_or("Invalid WIDTHxHEIGHT")?;
                    let scale = scale.to_str().and_then(|value| value.parse().ok())
                        .filter(|value| (1..=4).contains(value)).ok_or("Scale must be 1 through 4")?;
                    Some((size, scale))
                }
                _ => return Err("Use --display smart, original, or custom WIDTHxHEIGHT SCALE".into()),
            };
            write_display_settings(&mut settings, mode, custom);
            resources::write_settings(&root, &settings)
        }
        [flag, path, tail @ ..] if flag == "--import" && tail.len() <= 1 => {
            let tier = tail
                .first()
                .and_then(|value| value.to_str())
                .unwrap_or("original");
            import(&root, &mut settings, Path::new(path), tier)
        }
        _ => Err("Use --help for the launcher arguments".into()),
    }
}

fn data_root() -> Result<PathBuf> {
    if let Some(path) = env::var_os("TOUCHHLE_USER_DATA_DIR") {
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return Err("TOUCHHLE_USER_DATA_DIR must be an absolute path".into());
        }
        return Ok(path);
    }
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or("HOME is not set")?;
    if cfg!(target_os = "macos") {
        return Ok(home.join("Library/Application Support/SomJsA/DeadSpaceMobile-R0.9"));
    }
    Ok(env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"))
        .join("DeadSpaceMobile/R0.9"))
}

fn lock(root: &Path) -> Result<File> {
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(".launcher-lock"))?;
    // The file is retained, but the kernel releases the lock on normal exit or a crash.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err("Another launcher or game is using this R0.9 data directory".into());
    }
    Ok(file)
}

fn import(root: &Path, settings: &mut Value, source: &Path, tier: &str) -> Result<()> {
    let resource = resources::import(source, root, tier)?;
    settings["resource"] = resource.into();
    resources::write_settings(root, settings)
}

// Display labels, saved values and actual runtime options share a single list.
const FRAME_LIMITS: &[(&str, &str, &str)] = &[
    ("60 FPS", "60", "--fps-limit=60"),
    ("30 FPS", "30", "--fps-limit=30"),
    ("70 FPS", "70", "--fps-limit=70"),
    ("90 FPS", "90", "--fps-limit=90"),
    ("120 FPS", "120", "--fps-limit=120"),
    ("144 FPS", "144", "--fps-limit=144"),
    ("165 FPS", "165", "--fps-limit=165"),
    ("240 FPS", "240", "--fps-limit=240"),
    ("360 FPS", "360", "--fps-limit=360"),
    ("480 FPS", "480", "--fps-limit=480"),
    ("540 FPS", "540", "--fps-limit=540"),
    ("Unlimited", "off", "--fps-limit=off"),
    ("Unlimited (VSync off)", "immediate", "--fps-limit=off"),
];

fn frame_limit_arg(value: &str) -> Option<&'static str> {
    FRAME_LIMITS.iter().find(|entry| entry.1 == value).map(|entry| entry.2)
}

const FRAME_DUMPS: &[(&str, &str)] = &[
    ("Off", "off"),
    ("F10: single image", "single"),
    ("F10: consecutive images with timing", "pixels"),
    ("F10: timing only", "timing"),
];

fn set_frame_dump(settings: &mut Value, value: &str) -> Result<()> {
    if !FRAME_DUMPS.iter().any(|entry| entry.1 == value) {
        return Err("Unknown frame dump mode".into());
    }
    settings["frame_dump"] = value.into();
    Ok(())
}

fn apply_frame_dump(child: &mut Command, root: &Path, settings: &Value) -> Result<()> {
    child.env_remove("TOUCHHLE_DS_FRAME_DUMP_MODE").env_remove("TOUCHHLE_DS_FRAME_DUMP_DIR");
    let Some(mode) = settings["frame_dump"].as_str() else { return Ok(()) };
    if mode == "off" || !FRAME_DUMPS.iter().any(|entry| entry.1 == mode) {
        return Ok(());
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let dir = root.join("FrameDumps").join(format!("{stamp}-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    child.env("TOUCHHLE_DS_FRAME_DUMP_MODE", mode).env("TOUCHHLE_DS_FRAME_DUMP_DIR", dir);
    Ok(())
}

fn set_frame_limit(settings: &mut Value, value: &str) -> Result<()> {
    if frame_limit_arg(value).is_none() {
        return Err("Use --help to see supported frame limits".into());
    }
    settings["fps"] = value.into();
    Ok(())
}

const SAMPLING: &[(&str, &str, u64)] = &[
    ("1× (default)", "1", 100), ("1.25× (recommended)", "1.25", 125),
    ("1.5×", "1.5", 150), ("1.75×", "1.75", 175), ("2×", "2", 200),
];

fn set_sampling(settings: &mut Value, value: &str) -> Result<()> {
    let level = SAMPLING.iter().find(|entry| entry.1 == value).ok_or("Invalid render multiplier")?;
    settings["supersample"] = level.2.into();
    Ok(())
}

fn sampling(settings: &Value) -> u64 {
    settings["supersample"].as_u64().filter(|n| SAMPLING.iter().any(|e| e.2 == *n)).unwrap_or(100)
}

const MSAA_LEVELS: &[(&str, &str, u64)] = &[
    ("Off", "off", 1), ("2× MSAA", "2", 2), ("4× MSAA", "4", 4),
];

// CLI, dialogs and child environment share this table. Old settings keep
// the original queues, supersampling and input-following defaults.
struct Preference {
    flag: &'static str,
    key: &'static str,
    label: &'static str,
    description: &'static str,
    env: &'static str,
    choices: &'static [(&'static str, &'static str, &'static str)],
}

const OPTIONS: &[Preference] = &[
    Preference {
        flag: "--subtitle-style", key: "subtitle_style", label: "HD subtitle style",
        description: "Classic uses the game's own subtitle rows, timing and visibility. Requires HD text.",
        env: "TOUCHHLE_DS_NATIVE_SUBTITLE_LAYOUT",
        choices: &[("modern", "Current HD", "0"), ("classic", "Classic HD", "1")],
    },
    Preference {
        flag: "--prompt-style", key: "prompt_style", label: "Button prompts",
        description: "Changes labels only. Your controls stay the same.",
        env: "TOUCHHLE_DS_PROMPT_STYLE",
        choices: &[("auto","Follow input","auto"),("keyboard","Keyboard and mouse","keyboard"),
                    ("xbox","Xbox","xbox"),("playstation","PlayStation","playstation")],
    },
    Preference {
        flag: "--pad-gyro", key: "pad_gyro", label: "Gyro aiming",
        description: "Fine aiming with a compatible controller. Only active while aiming.",
        env: "TOUCHHLE_DS_PAD_GYRO",
        choices: &[("off","Off","0"),("on","On","1")],
    },
    Preference {
        flag: "--render-short-edge", key: "render_short_edge", label: "Render resolution",
        description: "Fixed short edge in pixels. This overrides supersampling and keeps the aspect ratio.",
        env: "TOUCHHLE_DS_RENDER_SHORT_EDGE",
        choices: &[("auto","Use supersampling","0"),("480","480 px","480"),("540","540 px","540"),
                    ("720","720 px","720"),("900","900 px","900"),("1080","1080 px","1080"),("1440","1440 px","1440")],
    },
    Preference {
        flag: "--audio-buffer", key: "audio_buffer", label: "Audio buffer",
        description: "A shorter queue can reduce delay but may cause crackling or gaps.",
        env: "TOUCHHLE_DS_AUDIO_BUFFER_BLOCKS",
        choices: &[("6","Standard (6 blocks)","6"),("4","Short (4 blocks)","4"),("3","Shortest (3 blocks)","3")],
    },
];

impl Preference {
    fn index(&self, settings: &Value) -> usize {
        self.choices.iter().position(|v| Some(v.0) == settings.get(self.key).and_then(Value::as_str)).unwrap_or(0)
    }
    fn set(&self, settings: &mut Value, value: &str) -> Result<()> {
        if !self.choices.iter().any(|v| v.0 == value) {
            return Err(format!("Invalid value for {}", self.flag).into());
        }
        settings[self.key] = value.into();
        Ok(())
    }
}

fn apply_options(child: &mut Command, settings: &Value) {
    for opt in OPTIONS {
        child.env(opt.env, opt.choices[opt.index(settings)].2);
    }
}

fn extra_settings(root: &Path, settings: &mut Value, ui: Selection) -> Result<()> {
    loop {
        let mut menu = OPTIONS.iter().map(|p| format!("{} · {}", ui.tr(p.label), ui.tr(p.choices[p.index(settings)].1))).collect::<Vec<_>>();
        menu.push(ui.tr("Back").to_owned());
        let labels = menu.iter().map(String::as_str).collect::<Vec<_>>();
        let Some(name) = choose(ui, "Input, subtitles, video and audio", &labels)? else { return Ok(()) };
        let Some(opt) = menu.iter().position(|s| *s == name).and_then(|i| OPTIONS.get(i)) else { return Ok(()) };
        let mut values = opt.choices.iter().map(|x| x.1).collect::<Vec<_>>();
        values[..=opt.index(settings)].rotate_right(1);
        if let Some(selected) = choose(ui, opt.description, &values)? {
            let value = opt.choices.iter().find(|v| v.1 == selected).ok_or("Invalid choice")?.0;
            let mut updated = settings.clone();
            opt.set(&mut updated, value)?;
            resources::write_settings(root, &updated)?;
            *settings = updated;
        }
    }
}

#[test]
fn q_options_validate_all_values_keep_other_keys_and_set_env() {
    let mut s = serde_json::json!({"custom":99, "audio_buffer":false});
    for opt in OPTIONS {
        assert_eq!(opt.index(&s), 0);
        assert!(opt.set(&mut s, "99-invalid").is_err());
        for (i, &(id, _, val)) in opt.choices.iter().enumerate() {
            opt.set(&mut s, id).unwrap();
            assert_eq!(opt.index(&s), i);
            let mut cmd = Command::new("touchHLE");
            apply_options(&mut cmd, &s);
            assert!(cmd.get_envs().any(|(k, v)| k == OsStr::new(opt.env) && v == Some(OsStr::new(val))));
            assert_eq!(s["custom"], 99);
        }
    }
}

fn pad_rumble(settings: &Value) -> bool {
    settings.get("pad_rumble").and_then(Value::as_bool).unwrap_or(false)
}

fn set_pad_rumble(settings: &mut Value, value: &str) -> Result<()> {
    let enabled = match value {
        "on" => true,
        "off" => false,
        _ => return Err("Expected on or off".into()),
    };
    settings["pad_rumble"] = enabled.into();
    Ok(())
}

fn apply_pad_rumble(child: &mut Command, settings: &Value) {
    child.env("TOUCHHLE_DS_PAD_RUMBLE", if pad_rumble(settings) { "1" } else { "0" });
}

fn set_msaa(settings: &mut Value, value: &str) -> Result<()> {
    let level = MSAA_LEVELS.iter().find(|entry| entry.1 == value).ok_or("Invalid MSAA level")?;
    settings["msaa_samples"] = level.2.into();
    Ok(())
}

fn apply_msaa(child: &mut Command, settings: &Value) {
    // Old profiles with no selection retain the existing driver overrides.
    if let Some(level) = settings.get("msaa_samples") {
        let samples = level.as_u64().map(|s| if s == 8 { 4 } else { s }).filter(|&s| MSAA_LEVELS.iter().any(|x| x.2 == s)).unwrap_or(1);
        child.env("TOUCHHLE_DS_MSAA", samples.to_string());
    }
}

fn apply_frame_limit(child: &mut Command, settings: &Value) {
    // Explicit caps must override touchHLE_options.txt. Leave an unconfigured
    // profile under the runtime's normal option rules.
    let limit = settings["fps"].as_str();
    if let Some(arg) = limit.and_then(frame_limit_arg) {
        child.arg(arg);
    }
    if limit == Some("immediate") {
        child.env("TOUCHHLE_DS_VSYNC", "0").env_remove("TOUCHHLE_DS_FPS_CAP");
    }
}

fn launch(root: &Path, settings: &Value, record_input: bool) -> Result<Option<PathBuf>> {
    let location = resources::installed(root, settings)?;
    let runtime = env::current_exe()?.with_file_name("touchHLE");
    let mut child = Command::new(&runtime);
    if env::var_os("TOUCHHLE_DS_OFFLINE_STORE").is_none() {
        child.env("TOUCHHLE_DS_OFFLINE_STORE", "1");
    }
    // A user-supplied comparison or off setting always takes precedence.
    if std::env::var_os("TOUCHHLE_DS_SKIN_MATH").is_none() {
        child.env("TOUCHHLE_DS_SKIN_MATH", "host");
    }
    child
        .current_dir(runtime.parent().ok_or("Invalid runtime directory")?)
        .arg(location.join("DeadSpace.ipa"))
        .env("TOUCHHLE_USER_DATA_DIR", root)
        .env_remove("TOUCHHLE_DS_TEX_OVERRIDE")
        .env_remove("TOUCHHLE_DS_TEX_MIP")
        .env_remove("TOUCHHLE_DS_TEXHASH_LOG")
        .env_remove("TOUCHHLE_DS_GPU_TEXTURE_AUDIT");
    Selection::current(settings).apply(&mut child);
    apply_pad_rumble(&mut child, settings);
    apply_options(&mut child, settings);
    let textures = location.join("textures");
    if textures.exists() {
        if !resources::has_textures(&textures) {
            return Err("The installed texture tier is incomplete".into());
        }
        child
            .env("TOUCHHLE_DS_TEX_OVERRIDE", textures)
            .env("TOUCHHLE_DS_TEX_MIP", "1");
    }
    apply_msaa(&mut child, settings);
    child.env("TOUCHHLE_DS_SUPERSAMPLE", sampling(settings).to_string());
    let mode = settings["display_mode"].as_str().unwrap_or("smart");
    child.env("TOUCHHLE_DS_DESKTOP_DISPLAY", mode)
        .env_remove("TOUCHHLE_DS_DESKTOP_SCALE")
        .env_remove("TOUCHHLE_DS_OUTPUT_WIDTH")
        .env_remove("TOUCHHLE_DS_OUTPUT_HEIGHT")
        .env_remove("TOUCHHLE_DS_WINDOW_MODE");
    let fullscreen = settings["fullscreen"].as_bool().unwrap_or(false);
    if fullscreen {
        child.arg("--fullscreen");
    }
    match display::mode(mode) {
        display::Mode::Original => {
            // The supported original IPA draws its menus in landscape even
            // before the guest asks SDL to rotate the window.
            child.arg("--landscape-right");
        }
        display::Mode::Custom => {
            let (width, height) = settings["display_output"].as_str().and_then(display::parse_output)
                .ok_or("Set a valid custom output in Display settings")?;
            let scale = settings["display_scale"].as_u64().filter(|value| (1..=4).contains(value))
                .ok_or("Set a custom scale of 1 through 4 in Display settings")?;
            child.env("TOUCHHLE_DS_OUTPUT_WIDTH", width.to_string())
                .env("TOUCHHLE_DS_OUTPUT_HEIGHT", height.to_string())
                .env("TOUCHHLE_DS_DESKTOP_SCALE", scale.to_string());
            if fullscreen {
                child.env("TOUCHHLE_DS_WINDOW_MODE", "exclusive");
            }
        }
        display::Mode::Smart => {}
    }
    apply_frame_limit(&mut child, settings);
    apply_frame_dump(&mut child, root, settings)?;
    if record_input {
        use std::time::{SystemTime, UNIX_EPOCH};
        let dir = root.join("InputReports");
        fs::create_dir_all(&dir)?;
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
        let path = dir.join(format!("input-{timestamp}-{}.txt", std::process::id()));
        let mut file = File::options().create_new(true).write(true).open(&path)?;
        writeln!(file, "{NAME} {} · {} {}",
            touchHLE_version::VERSION, env::consts::OS, env::consts::ARCH)?;
        if cfg!(target_os = "macos") {
            if let Ok(version) = Command::new("/usr/bin/sw_vers").arg("-productVersion").output() {
                if version.status.success() {
                    writeln!(file, "macOS {}", String::from_utf8_lossy(&version.stdout).trim())?;
                }
            }
        }
        writeln!(file, "Only game input, focus, display size and chapter markers are included.")?;
        let mut game = child.env("TOUCHHLE_DS_INPUT_TRACE", "1")
            .env("TOUCHHLE_DS_LOG_LEVEL", "normal")
            .stderr(Stdio::piped())
            .spawn()?;
        let report = input_report::collect(BufReader::new(game.stderr.take().unwrap()), &mut file);
        let status = game.wait()?;
        report?;
        writeln!(file, "Runtime exit status: {status}")?;
        return Ok(Some(path));
    }
    if !child.status()?.success() {
        return Err("The game runtime exited with an error".into());
    }
    Ok(None)
}


const GUIDE_RELEASE: &str = "R8.5";
const GUIDE_HTML: &str = include_str!("graphics-guide.html");

fn guide_html(selection: Selection) -> String {
    if selection.ui == "zh" { GUIDE_HTML.replace("lang=\"en\"", "lang=\"zh\"") }
    else { GUIDE_HTML.to_owned() }
}

fn open_graphics_guide(root: &Path, selection: Selection) -> Result<()> {
    let path = root.join(format!("graphics-{GUIDE_RELEASE}-{}.html", selection.ui));
    let tmp = root.join(format!(".guide-{}.tmp", std::process::id()));
    let mut file = File::options().create_new(true).write(true).open(&tmp)?;
    std::io::Write::write_all(&mut file, guide_html(selection).as_bytes())?;
    drop(file);
    fs::rename(tmp, &path)?;
    let program = if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" };
    let status = Command::new(program).arg(path).stdin(Stdio::null()).status()?;
    if !status.success() { return Err(selection.tr("Could not open the local graphics guide").to_string().into()); }
    Ok(())
}

fn first_graphics_guide(root: &Path, settings: &mut Value) -> Result<()> {
    if settings["graphics_guide_seen"].as_str() == Some(GUIDE_RELEASE) { return Ok(()); }
    let ui = Selection::current(settings);
    let summary = ui.tr("R8.5 adds supersampling and more graphics options. Try 1.25× or keep the 1× default. Advanced Lighting is strongly recommended.\n\nR8.5 新增超采样等画质选项。默认 1×，推荐先试 1.25×。强烈推荐开启高级光影。");
    if let Err(error) = open_graphics_guide(root, ui) {
        eprintln!("{}: {error}", ui.tr("Could not open the local graphics guide"));
        let _ = choose(ui, summary, &["Continue"])?;
    }
    settings["graphics_guide_seen"] = GUIDE_RELEASE.into();
    resources::write_settings(root, settings)
}

fn gui(root: &Path, settings: &mut Value) -> Result<()> {
    first_graphics_guide(root, settings)?;
    loop {
        let selection = Selection::current(settings);
        let actions = [
            "Launch game",
            "Import IPA or marker",
            "Display settings",
            "Launcher language",
            "Game language",
            "HD text",
            "Input, subtitles, video and audio",
            "Controller vibration",
            "Debug: frame dump",
            "Debug: input report",
            "Open save and data folder",
            "Quit",
        ];
        let status = if resources::installed(root, settings).is_ok() {
            "Game resources installed"
        } else {
            "Import the original 1.3.34 IPA or matching vandal.marker"
        };
        let status = format!(
            "{}\n{} · {} {}",
            selection.tr(status),
            selection.game.label,
            selection.tr("HD text"),
            selection.tr(if selection.hd { "On" } else { "Off" })
        );
        let Some(action) = choose(selection, &status, &actions)? else {
            break;
        };
        let result = match action.as_str() {
            "Launch game" => launch(root, settings, false).map(|_| ()),
            "Import IPA or marker" => import_dialog(root, settings, selection),
            "Display settings" => settings_dialog(root, settings, selection),
            "Input, subtitles, video and audio" => extra_settings(root, settings, selection),
            "Controller vibration" => pad_dialog(root, settings, selection),
            "Debug: frame dump" => dump_dialog(root, settings, selection),
            "Debug: input report" => input_report_dialog(root, settings, selection),
            "Launcher language" | "Game language" | "HD text" => {
                language_dialog(root, settings, selection, &action)
            }
            "Open save and data folder" => {
                Command::new(if cfg!(target_os = "macos") {
                    "open"
                } else {
                    "xdg-open"
                })
                .arg(root)
                .stdin(Stdio::null())
                .spawn()?;
                Ok(())
            }
            _ => break,
        };
        if let Err(error) = result {
            message(selection.tr(&error.to_string()))?;
        }
    }
    Ok(())
}

fn pad_dialog(root: &Path, settings: &mut Value, selection: Selection) -> Result<()> {
    let prompt = format!("{} · {}\n{}", selection.tr("Controller vibration"),
        selection.tr(if pad_rumble(settings) { "On" } else { "Off" }),
        selection.tr("Short pulses when firing or taking damage. Requires a compatible controller."));
    if let Some(choice) = choose(selection, &prompt, &["Off", "On"])? {
        let mut updated = settings.clone();
        set_pad_rumble(&mut updated, if choice == "On" { "on" } else { "off" })?;
        resources::write_settings(root, &updated)?;
        *settings = updated;
    }
    Ok(())
}

fn input_report_dialog(root: &Path, settings: &Value, selection: Selection) -> Result<()> {
    let dir = root.join("InputReports");
    let record = "Launch and record input for this game";
    let open = "Open input reports";
    let prompt = "Reproduce the issue, then quit the game. Review the input report before sharing it.";
    let Some(choice) = choose(selection, prompt, &[record, open])? else { return Ok(()) };
    if choice == record {
        launch(root, settings, true)?;
    }
    fs::create_dir_all(&dir)?;
    Command::new(if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" })
        .arg(dir)
        .stdin(Stdio::null())
        .spawn()?;
    Ok(())
}

fn language_dialog(root: &Path, settings: &mut Value, selection: Selection, action: &str) -> Result<()> {
    let mut choices = vec![("Follow system", "auto")];
    let flag = match action {
        "HD text" => {
            choices = vec![("On", "on"), ("Off", "off")];
            "--hd-text"
        }
        "Launcher language" => {
            choices.extend([("English", "en"), ("简体中文", "zh")]);
            "--ui-language"
        }
        _ => {
            choices.extend(language::GAMES.iter().map(|lang| (lang.label, lang.code)));
            "--language"
        }
    };
    let labels = choices.iter().map(|entry| entry.0).collect::<Vec<_>>();
    if let Some(chosen) = choose(selection, action, &labels)? {
        let value = choices.iter().find(|entry| entry.0 == chosen).ok_or("Invalid choice")?.1;
        let mut updated = settings.clone();
        language::set_preference(&mut updated, flag, value)?;
        resources::write_settings(root, &updated)?;
        *settings = updated;
    }
    Ok(())
}

fn import_dialog(root: &Path, settings: &mut Value, selection: Selection) -> Result<()> {
    let Some(selected) = file_dialog(selection)? else {
        return Ok(());
    };
    let path = Path::new(&selected);
    let tier = if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("marker"))
    {
        let mut tiers = resources::marker_tiers(path)?;
        tiers.insert(0, "original");
        let Some(tier) = choose(selection, "Texture tier (2, 4 or 6 times the original)", &tiers)? else {
            return Ok(());
        };
        tier
    } else {
        "original".to_string()
    };
    import(root, settings, path, &tier)
}

fn write_display_settings(settings: &mut Value, mode: &str, custom: Option<((u32, u32), u32)>) {
    settings["display_mode"] = mode.into();
    if let Some(((width, height), scale)) = custom {
        settings["display_output"] = format!("{width}x{height}").into();
        settings["display_scale"] = scale.into();
    }
}

fn dump_dialog(root: &Path, settings: &mut Value, selection: Selection) -> Result<()> {
    let labels = FRAME_DUMPS.iter().map(|entry| entry.0).collect::<Vec<_>>();
    let Some(label) = choose(selection, "Saves to FrameDumps in the data folder. Image capture slows the game.", &labels)? else {
        return Ok(());
    };
    let mode = FRAME_DUMPS.iter().find(|entry| entry.0 == label).ok_or("Unknown frame dump mode")?.1;
    let mut updated = settings.clone();
    set_frame_dump(&mut updated, mode)?;
    resources::write_settings(root, &updated)?;
    *settings = updated;
    Ok(())
}

fn settings_dialog(root: &Path, settings: &mut Value, selection: Selection) -> Result<()> {
    let Some(resolution) = choose(selection, "Resolution mode", &["Smart (default)", "Original 3:2", "Custom", "Graphics guide"])? else {
        return Ok(());
    };
    if resolution == "Graphics guide" { return open_graphics_guide(root, selection); }
    let custom = if resolution == "Custom" {
        let current = settings["display_output"].as_str().unwrap_or("1280x720");
        let Some(size) = text_input(selection.tr("Custom output size (WIDTHxHEIGHT)"), current)? else { return Ok(()); };
        let size = display::parse_output(&size).ok_or("Invalid WIDTHxHEIGHT")?;
        let Some(scale) = choose(selection, "Internal render scale", &["1", "2", "3", "4"])? else { return Ok(()); };
        Some((size, scale.parse()?))
    } else {
        None
    };
    let Some(mode) = choose(selection, "Window mode", &["Windowed", "Fullscreen"])? else {
        return Ok(());
    };
    let mut rates = FRAME_LIMITS.iter().map(|entry| entry.0).collect::<Vec<_>>();
    if let Some(index) = FRAME_LIMITS.iter().position(|entry| Some(entry.1) == settings["fps"].as_str()) {
        rates[..=index].rotate_right(1);
    }
    let Some(fps) = choose(selection, "Frame limit", &rates)? else {
        return Ok(());
    };
    let mut sampling_labels = SAMPLING.iter().map(|e| e.0).collect::<Vec<_>>();
    if let Some(index) = SAMPLING.iter().position(|e| e.2 == sampling(settings)) {
        sampling_labels[..=index].rotate_right(1);
    }
    let Some(multiplier) = choose(selection, "Supersampling", &sampling_labels)? else { return Ok(()); };
    let mut levels = MSAA_LEVELS.iter().map(|entry| entry.0).collect::<Vec<_>>();
    if let Some(index) = MSAA_LEVELS.iter().position(|entry| Some(entry.2) == settings["msaa_samples"].as_u64()) {
        levels[..=index].rotate_right(1);
    }
    let Some(aa) = choose(selection, "Multisample anti-aliasing", &levels)? else {
        return Ok(());
    };
    let resolution = match resolution.as_str() {
        "Original 3:2" => "original",
        "Custom" => "custom",
        _ => "smart",
    };
    let mut updated = settings.clone();
    write_display_settings(&mut updated, resolution, custom);
    updated["fullscreen"] = (mode == "Fullscreen").into();
    let limit = FRAME_LIMITS.iter().find(|entry| entry.0 == fps).ok_or("Invalid frame limit")?.1;
    set_frame_limit(&mut updated, limit)?;
    let samples = MSAA_LEVELS.iter().find(|entry| entry.0 == aa).ok_or("Invalid MSAA level")?.1;
    set_msaa(&mut updated, samples)?;
    let scale = SAMPLING.iter().find(|e| e.0 == multiplier).ok_or("Invalid render multiplier")?;
    set_sampling(&mut updated, scale.1)?;
    resources::write_settings(root, &updated)?;
    *settings = updated;
    Ok(())
}

fn text_input(prompt: &str, current: &str) -> Result<Option<String>> {
    if cfg!(target_os = "macos") {
        return dialog(Command::new("/usr/bin/osascript").args([
            "-e", "on run argv",
            "-e", "text returned of (display dialog (item 1 of argv) default answer (item 2 of argv))",
            "-e", "end run", "--", prompt, current,
        ]));
    }
    dialog(Command::new("zenity").args(["--entry", "--text", prompt, "--entry-text", current]))
}

fn dialog(command: &mut Command) -> Result<Option<String>> {
    let output = command.output()?;
    if output.status.success() {
        return Ok(Some(
            String::from_utf8(output.stdout)?
                .trim_end_matches(['\n', '\r'])
                .to_string(),
        ));
    }
    let error = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(1) && (error.trim().is_empty() || error.contains("(-128)")) {
        return Ok(None);
    }
    Err(format!("Could not open the launcher dialog: {}", error.trim()).into())
}

fn choose(selection: Selection, prompt: &str, choices: &[&str]) -> Result<Option<String>> {
    let labels: Vec<_> = choices.iter().map(|label| selection.tr(label)).collect();
    let prompt = selection.tr(prompt);
    let answer = if cfg!(target_os = "macos") {
        dialog(Command::new("/usr/bin/osascript").args([
            "-e", "on run argv",
            "-e", "set answer to choose from list (items 2 thru -1 of argv) with title \"DeadSpaceMobile-Restored R8\" with prompt (item 1 of argv)",
            "-e", "if answer is false then error number -128",
            "-e", "return item 1 of answer",
            "-e", "end run", "--", prompt,
        ]).args(&labels))?
    } else {
        dialog(
            Command::new("zenity")
                .args([
                    "--list",
                    "--hide-header",
                    "--height=400",
                    "--width=460",
                    "--title",
                    NAME,
                    "--text",
                    prompt,
                    "--column",
                    selection.tr("Action"),
                ])
                .args(&labels),
        )?
    };
    let Some(answer) = answer else { return Ok(None); };
    // Match the visible label, but dispatch by the original key in every locale.
    let index = labels.iter().position(|label| *label == answer).ok_or("Invalid choice")?;
    Ok(Some(choices[index].to_owned()))
}

fn file_dialog(selection: Selection) -> Result<Option<String>> {
    let prompt = selection.tr("Select the original 1.3.34 IPA or vandal.marker");
    if cfg!(target_os = "macos") {
        return dialog(Command::new("/usr/bin/osascript").args([
            "-e", "on run argv",
            "-e", "POSIX path of (choose file with prompt (item 1 of argv))",
            "-e", "end run", "--", prompt,
        ]));
    }
    dialog(Command::new("zenity").args([
        "--file-selection",
        "--title",
        prompt,
        selection.tr("--file-filter=Game resources | *.ipa *.marker"),
    ]))
}

fn message(text: &str) -> Result<()> {
    if cfg!(target_os = "macos") {
        dialog(Command::new("/usr/bin/osascript").args([
            "-e",
            "on run argv",
            "-e",
            "display alert \"DeadSpaceMobile-Restored R8\" message (item 1 of argv)",
            "-e",
            "end run",
            "--",
            text,
        ]))?;
    } else {
        dialog(Command::new("zenity").args([
            "--error",
            "--title",
            NAME,
            "--text",
            text,
            "--no-markup",
        ]))?;
    }
    Ok(())
}

#[cfg(test)]
mod frame_limit_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn controller_vibration_is_explicit_and_does_not_mutate_sibling_keys() {
        for mut settings in [json!({"fps":"120"}),json!({"fps":"120","pad_rumble":"1"})] {
            for (flag,expected) in [(None,"0"),(Some("on"),"1"),(Some("off"),"0")] {
                if let Some(flag)=flag { set_pad_rumble(&mut settings,flag).unwrap(); }
                let mut child=Command::new("test-only");
                child.env("TOUCHHLE_DS_PAD_RUMBLE", "stale");
                apply_pad_rumble(&mut child,&settings);
                assert!(child.get_envs().any(|(key,value)| key=="TOUCHHLE_DS_PAD_RUMBLE" && value==Some(std::ffi::OsStr::new(expected))));
                assert_eq!(settings["fps"],"120");
                let old=settings.clone();
                assert!(set_pad_rumble(&mut settings,"invalid").is_err());
                assert_eq!(settings,old);
            }
        }
    }

    #[test]
    fn desktop_msaa_keeps_old_profiles_and_sets_only_valid_sample_counts() {
        let mut s = json!({"display_mode":"custom", "fps":"120"});
        let read = |v: &Value| {
            let mut c = Command::new("unused");
            apply_msaa(&mut c, v);
            let sample = c.get_envs().find(|(k, _)| *k == OsStr::new("TOUCHHLE_DS_MSAA"))
                .and_then(|(_, v)| v).map(|v| v.to_os_string());
            sample
        };
        assert_eq!(read(&s), None);
        for (_, arg, samples) in MSAA_LEVELS {
            set_msaa(&mut s, arg).unwrap();
            assert_eq!(read(&s), Some(OsString::from(samples.to_string())));
        }
        let old = s.clone();
        assert!(set_msaa(&mut s, "8").is_err());
        assert!(set_msaa(&mut s, "16").is_err());
        assert_eq!(s, old);
        s["msaa_samples"] = 8.into();
        assert_eq!(read(&s), Some(OsString::from("4")));
        assert_eq!(sampling(&s),100);
        for (_, arg, percent) in SAMPLING {
            set_sampling(&mut s,arg).unwrap();
            assert_eq!(sampling(&s),*percent);
        }
        assert!(set_sampling(&mut s,"2.5").is_err());
        s["msaa_samples"] = 3.into();
        assert_eq!(read(&s), Some(OsString::from("1")));
        assert_eq!(s["display_mode"], "custom");
        assert_eq!(s["fps"], "120");
    }

    #[test]
    fn saved_limits_override_the_runtime_even_for_sixty() {
        let mut settings = json!({"display_mode": "smart", "resource": "keep"});
        assert_eq!(settings["fps"].as_str().and_then(frame_limit_arg), None);
        for (limit, arg) in [
            ("30", "--fps-limit=30"),
            ("off", "--fps-limit=off"),
            ("immediate", "--fps-limit=off"),
            ("60", "--fps-limit=60"),
        ] {
            set_frame_limit(&mut settings, limit).unwrap();
            let mut child = Command::new("touchHLE");
            child.env("TOUCHHLE_DS_VSYNC", "1").env("TOUCHHLE_DS_FPS_CAP", "60");
            apply_frame_limit(&mut child, &settings);
            assert!(child.get_args().eq([OsStr::new(arg)]));
            let env: std::collections::HashMap<_, _> = child.get_envs().collect();
            let immediate = limit == "immediate";
            assert_eq!(env[OsStr::new("TOUCHHLE_DS_VSYNC")], Some(OsStr::new(if immediate { "0" } else { "1" })));
            assert_eq!(env[OsStr::new("TOUCHHLE_DS_FPS_CAP")], (!immediate).then_some(OsStr::new("60")));
            assert_eq!(settings["display_mode"], "smart");
            assert_eq!(settings["resource"], "keep");
        }
    }

    #[test]
    fn all_fixed_rates_round_trip_without_narrowing() {
        let mut settings = json!({});
        for value in ["30", "60", "70", "90", "120", "144", "165", "240", "360", "480", "540"] {
            set_frame_limit(&mut settings, value).unwrap();
            let arg = frame_limit_arg(settings["fps"].as_str().unwrap()).unwrap();
            assert_eq!(arg, format!("--fps-limit={value}"));
        }
    }

    #[test]
    fn dumping_is_opt_in_and_does_not_inherit_injected_output_paths() {
        let mut settings = json!({});
        let mut child = Command::new("touchHLE");
        child.env("TOUCHHLE_DS_FRAME_DUMP_DIR", "old");
        apply_frame_dump(&mut child, Path::new("/unused"), &settings).unwrap();
        assert!(child.get_envs().all(|(_, value)| value.is_none()));
        set_frame_dump(&mut settings, "pixels").unwrap();
        assert!(set_frame_dump(&mut settings, "bad").is_err());
        assert_eq!(settings["frame_dump"], "pixels");
        set_frame_dump(&mut settings, "off").unwrap();
        assert_eq!(settings["frame_dump"], "off");
    }

    #[test]
    fn bad_limits_do_not_replace_an_existing_choice_or_create_runtime_flags() {
        let mut settings = json!({"fps": "off"});
        for invalid in ["", "0", "-1", "NaN", "60.0", "--fullscreen"] {
            assert!(set_frame_limit(&mut settings, invalid).is_err());
            assert_eq!(frame_limit_arg(invalid), None);
            assert_eq!(settings["fps"], "off");
        }
    }
}
