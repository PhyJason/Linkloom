#![windows_subsystem = "windows"]
mod account;
mod address_book;
mod audio;
mod audio_queue;
mod audio_session;
mod clip_sync;
// Unit tests replace OS clipboard access with an isolated in-memory sink.
#[cfg_attr(test, allow(dead_code))]
mod clipboard;
mod desktop;
mod features;
mod files;
mod firewall;
mod folder;
#[cfg(all(windows, target_env = "msvc"))]
mod h264_session;
mod input;
#[cfg(test)]
mod integration_tests;
mod lan;
#[cfg(test)]
#[path = "../android/native/src/mobile_kvm.rs"]
mod mobile_kvm;
mod model;
mod rtc_session;
mod screen;
mod session;
mod tray;
mod udp_session;
mod update;
mod unattended;
mod video;
#[cfg(all(windows, target_env = "msvc"))]
mod windows_h264;
mod wire;
fn main() {
    if let Err(e) = desktop::run() {
        rfd::MessageDialog::new()
            .set_title("连屿 · 启动失败")
            .set_description(format!("{e:#}"))
            .show();
    }
}
