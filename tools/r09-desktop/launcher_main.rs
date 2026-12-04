#[cfg(any(target_os = "linux", target_os = "macos"))]
mod launcher;

fn main() {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    launcher::main();
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        eprintln!("Use the launcher supplied in the platform package.");
    }
}
