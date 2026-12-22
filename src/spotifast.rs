//! Spotifast desktop command.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod entrypoint;

fn main() -> eframe::Result<()> {
    // A release build has no console of its own, so a launch that reports
    // on the terminal (--version, --help, a control command, a rejected
    // link) would print into nothing. Attach to the parent console for
    // those launches only; a plain launch stays console-free, as does
    // one started by Explorer, which has no console to attach to.
    #[cfg(windows)]
    if wants_parent_console(std::env::args_os().skip(1)) {
        attach_parent_console();
    }
    entrypoint::run()
}

/// Whether a launch carries arguments a terminal would watch the answer
/// to. The program name alone is a plain window launch.
#[cfg(windows)]
fn wants_parent_console(arguments: impl Iterator<Item = std::ffi::OsString>) -> bool {
    arguments.count() > 0
}

/// Attaches this process to the console that started it, ignoring the
/// failure when there is none. When the standard handles already point
/// somewhere (a pipe, a file, an inherited console), they are where the
/// answer should go, and attaching anyway can block against a parent
/// console that is not a real terminal at all.
#[cfg(windows)]
fn attach_parent_console() {
    unsafe extern "C" {
        fn AttachConsole(process_id: u32) -> i32;
        fn GetStdHandle(standard_handle: u32) -> isize;
    }
    // STD_OUTPUT_HANDLE; INVALID_HANDLE_VALUE and NULL both mean absent.
    const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;
    unsafe {
        let standard_output = GetStdHandle(STD_OUTPUT_HANDLE);
        if standard_output != 0 && standard_output != -1 {
            return;
        }
        // ATTACH_PARENT_PROCESS.
        const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::wants_parent_console;

    fn arguments(args: &[&str]) -> impl Iterator<Item = std::ffi::OsString> {
        args.iter()
            .map(std::ffi::OsString::from)
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn plain_launch_wants_no_console() {
        assert!(!wants_parent_console(arguments(&[])));
    }

    #[test]
    fn reporting_launch_wants_the_console() {
        assert!(wants_parent_console(arguments(&["--version"])));
        assert!(wants_parent_console(arguments(&["next"])));
        assert!(wants_parent_console(arguments(&[
            "spotify:track:4uLU6hMCjMI75M1A2tKUQC"
        ])));
    }
}
