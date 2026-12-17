mod bridge;
mod client;
mod gpu;
mod icons;
mod launch;
mod links;
mod markdown;
#[cfg(debug_assertions)]
mod mock;
mod proxy;
mod uploads;
mod view;

use std::ffi::{c_char, c_int, CString};

extern "C" {
    fn hub_run_gui(argc: c_int, argv: *mut *mut c_char, icon: *const c_char, font: *const u8, font_len: c_int) -> c_int;
}

fn main() {
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--mock") {
        return mock::run();
    }
    if std::env::args().any(|a| a == "--stop") {
        let ok = std::process::Command::new("podman").args(["stop", &launch::container()]).status().is_ok_and(|s| s.success());
        std::process::exit(!ok as i32);
    }
    if launch::raise_existing() {
        return;
    }
    gpu::choose();
    let args: Vec<CString> = std::env::args().map(|a| CString::new(a).unwrap_or_default()).collect();
    let mut argv: Vec<*mut c_char> = args.iter().map(|a| a.as_ptr() as *mut c_char).collect();
    argv.push(std::ptr::null_mut());
    let home = std::env::var("HOME").unwrap_or_default();
    let icon = CString::new(format!("{home}/.local/share/icons/hicolor/scalable/apps/agent-hub.svg")).unwrap_or_default();
    // SAFETY: argv is null-terminated and outlives the call, which returns when the app quits
    let code = unsafe { hub_run_gui(args.len() as c_int, argv.as_mut_ptr(), icon.as_ptr(), icons::FONT.as_ptr(), icons::FONT.len() as c_int) };
    std::process::exit(code);
}
