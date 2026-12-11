// Never spawn a black console window when launching Clair on Windows (debug or release).
// Unit tests (`cargo test`) compile a separate test harness binary, so test output is unaffected.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    clair_desktop_lib::run();
}
