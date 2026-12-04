//! Launcher for the Linux and Apple Silicon R0.9 install packages.
#[path = "resources.rs"]
mod resources;

use resources::Result;
use serde_json::Value;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs::{self, File},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const NAME: &str = "Dead Space Mobile R0.9";

pub fn main() {
    let arguments = env::args_os().skip(1).collect::<Vec<_>>();
    if let Err(error) = run(&arguments) {
        eprintln!("{NAME}: {error}");
        if arguments.is_empty() {
            let _ = message(&error.to_string());
        }
        std::process::exit(1);
    }
}

fn run(arguments: &[OsString]) -> Result<()> {
    if arguments == [OsStr::new("--help")] {
        println!("Usage: r09-launcher [--import PATH [original|2|4|6] | --launch]");
        return Ok(());
    }
    let root = data_root()?;
    fs::create_dir_all(&root)?;
    let _lock = lock(&root)?;
    let mut settings = resources::read_settings(&root)?;
    match arguments {
        [] => gui(&root, &mut settings),
        [flag] if flag == "--launch" => launch(&root, &settings),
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

fn launch(root: &Path, settings: &Value) -> Result<()> {
    let location = resources::installed(root, settings)?;
    let runtime = env::current_exe()?.with_file_name("touchHLE");
    let mut child = Command::new(&runtime);
    child
        .current_dir(runtime.parent().ok_or("Invalid runtime directory")?)
        .arg(location.join("DeadSpace.ipa"))
        .env("TOUCHHLE_USER_DATA_DIR", root)
        .env_remove("TOUCHHLE_DS_TEX_OVERRIDE")
        .env_remove("TOUCHHLE_DS_TEX_MIP")
        .env_remove("TOUCHHLE_DS_TEXHASH_LOG")
        .env_remove("TOUCHHLE_DS_GPU_TEXTURE_AUDIT");
    let textures = location.join("textures");
    if textures.exists() {
        if !resources::has_textures(&textures) {
            return Err("The installed texture tier is incomplete".into());
        }
        child
            .env("TOUCHHLE_DS_TEX_OVERRIDE", textures)
            .env("TOUCHHLE_DS_TEX_MIP", "1");
    }
    if settings["fullscreen"].as_bool().unwrap_or(false) {
        child.arg("--fullscreen");
    }
    match settings["fps"].as_str() {
        Some("30") => {
            child.arg("--fps-limit=30");
        }
        Some("off") => {
            child.arg("--fps-limit=off");
        }
        _ => {}
    }
    if !child.status()?.success() {
        return Err("The game runtime exited with an error".into());
    }
    Ok(())
}

fn gui(root: &Path, settings: &mut Value) -> Result<()> {
    loop {
        let actions = [
            "Launch game",
            "Import IPA or marker",
            "Display settings",
            "Open save and data folder",
            "Quit",
        ];
        let status = if resources::installed(root, settings).is_ok() {
            "Game resources installed"
        } else {
            "Import the original 1.3.34 IPA or matching vandal.marker"
        };
        let Some(action) = choose(status, &actions)? else {
            break;
        };
        let result = match action.as_str() {
            "Launch game" => launch(root, settings),
            "Import IPA or marker" => import_dialog(root, settings),
            "Display settings" => settings_dialog(root, settings),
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
            message(&error.to_string())?;
        }
    }
    Ok(())
}

fn import_dialog(root: &Path, settings: &mut Value) -> Result<()> {
    let Some(selected) = file_dialog()? else {
        return Ok(());
    };
    let path = Path::new(&selected);
    let tier = if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("marker"))
    {
        let mut tiers = resources::marker_tiers(path)?;
        tiers.insert(0, "original");
        let Some(tier) = choose("Texture tier (2, 4 or 6 times the original)", &tiers)? else {
            return Ok(());
        };
        tier
    } else {
        "original".to_string()
    };
    import(root, settings, path, &tier)
}

fn settings_dialog(root: &Path, settings: &mut Value) -> Result<()> {
    let Some(mode) = choose("Window mode", &["Windowed", "Fullscreen"])? else {
        return Ok(());
    };
    let Some(fps) = choose("Frame limit", &["60 FPS", "30 FPS", "Unlimited"])? else {
        return Ok(());
    };
    settings["fullscreen"] = (mode == "Fullscreen").into();
    settings["fps"] = match fps.as_str() {
        "30 FPS" => "30",
        "Unlimited" => "off",
        _ => "60",
    }
    .into();
    resources::write_settings(root, settings)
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

fn choose(prompt: &str, choices: &[&str]) -> Result<Option<String>> {
    if cfg!(target_os = "macos") {
        return dialog(Command::new("/usr/bin/osascript").args([
            "-e", "on run argv",
            "-e", "set answer to choose from list (items 2 thru -1 of argv) with title \"Dead Space Mobile R0.9\" with prompt (item 1 of argv)",
            "-e", "if answer is false then error number -128",
            "-e", "return item 1 of answer",
            "-e", "end run", prompt,
        ]).args(choices));
    }
    dialog(
        Command::new("zenity")
            .args([
                "--list",
                "--hide-header",
                "--height=300",
                "--width=460",
                "--title",
                NAME,
                "--text",
                prompt,
                "--column",
                "Action",
            ])
            .args(choices),
    )
}

fn file_dialog() -> Result<Option<String>> {
    if cfg!(target_os = "macos") {
        return dialog(Command::new("/usr/bin/osascript").args([
            "-e", "POSIX path of (choose file with prompt \"Select the original 1.3.34 IPA or vandal.marker\")",
        ]));
    }
    dialog(Command::new("zenity").args([
        "--file-selection",
        "--title",
        "Select a 1.3.34 IPA or vandal.marker",
        "--file-filter=Game resources | *.ipa *.marker",
    ]))
}

fn message(text: &str) -> Result<()> {
    if cfg!(target_os = "macos") {
        dialog(Command::new("/usr/bin/osascript").args([
            "-e",
            "on run argv",
            "-e",
            "display alert \"Dead Space Mobile R0.9\" message (item 1 of argv)",
            "-e",
            "end run",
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
