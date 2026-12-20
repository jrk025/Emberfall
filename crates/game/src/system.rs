//! Reports errors to the player, with or without a terminal, even on a
//! crash; plus other calls into Windows.
//!
//! A release build has no console, so when started by double click, errors
//! are shown in a message box; from a terminal they are printed. They are
//! always written to the log too ([`crate::journal`]).

use std::any::Any;
use std::backtrace::Backtrace;
use std::panic;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::files::SaveFolder;
use crate::journal;

/// Where the last panic happened, for example "crates/game/src/app.rs:12".
static PANIC_PLACE: Mutex<String> = Mutex::new(String::new());

/// Runs `game`, then tells the player of the error it ended with, if any,
/// even if it panicked. Returns true if all went well.
pub fn run(game: impl FnOnce() -> Result<(), String> + panic::UnwindSafe) -> bool {
    let can_print = connect_terminal();
    journal::start();
    hard::watch(!can_print);
    panic::set_hook(Box::new(note_panic));
    // By the time this returns the game's window is closed, so that a
    // message box can't end up behind it.
    let result = panic::catch_unwind(game);
    let crashed = result.is_err();
    let message = match result {
        Ok(Ok(())) => {
            log::info!("The end");
            return true;
        }
        Ok(Err(message)) => message,
        Err(panic) => {
            let place = PANIC_PLACE.lock().map_or(String::new(), |p| p.clone());
            describe_panic(panic.as_ref(), &place)
        }
    };
    journal::keep_in(SaveFolder::usual().as_ref().map(SaveFolder::folder));
    log::error!("{message}");
    let log = match crashed {
        true => journal::keep_crash(),
        false => journal::path(),
    };
    if !can_print {
        show_message(&with_log(message, log));
    }
    false
}

/// `message`, and where there is more to read about it.
fn with_log(message: String, log: Option<PathBuf>) -> String {
    match log {
        Some(log) => format!("{message}\n\nMore about it is in:\n{}", log.display()),
        None => message,
    }
}

/// Writes a panic into the log, whichever part of the game it stops.
fn note_panic(info: &panic::PanicHookInfo) {
    let place = info
        .location()
        .map(|place| format!("{}:{}", place.file(), place.line()))
        .unwrap_or_default();
    let thread = std::thread::current();
    log::error!(
        "panic in {} at {place}: {}\n{}",
        thread.name().unwrap_or("a thread without a name"),
        reason(info.payload()),
        Backtrace::force_capture()
    );
    if let Ok(mut last) = PANIC_PLACE.lock() {
        *last = place;
    }
}

/// What a panic says.
fn reason(panic: &(dyn Any + Send)) -> &str {
    let owned = panic.downcast_ref::<String>().map(String::as_str);
    let reason = owned.or(panic.downcast_ref::<&str>().copied());
    reason.unwrap_or("unknown")
}

/// What the player is told after a crash.
const SORRY: &str = "The game has stopped because of a mistake in the program, sorry! \
                     Your last saved game is still there.";

/// The message for a panic at `place` in our source code.
fn describe_panic(panic: &(dyn Any + Send), place: &str) -> String {
    format!("{SORRY}\n\n{}\n({place})", reason(panic))
}

/// Ways to crash on purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crash {
    /// As a mistake in our code does.
    Panic,
    /// As a faulty graphics driver does.
    Hard,
}

/// Crashes, to see what is told then.
pub fn crash(how: Crash) -> Result<(), String> {
    match how {
        Crash::Panic => panic!("this crash was asked for"),
        Crash::Hard => hard::crash(),
    }
    Err("the program can't crash like that here".to_string())
}

/// Handles crashes that Windows catches, for example a bad memory access in a
/// driver or library. Such a crash is not a panic and ends the program.
#[cfg(windows)]
#[allow(unsafe_code)]
mod hard {
    use std::backtrace::Backtrace;
    use std::sync::atomic::{AtomicBool, Ordering};

    use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, EXCEPTION_STACK_OVERFLOW};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        EXCEPTION_POINTERS, SetUnhandledExceptionFilter,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

    use super::{SORRY, journal, show_message, with_log};

    /// Whether a message box is needed, and whether a crash is being told of.
    static IN_A_BOX: AtomicBool = AtomicBool::new(false);
    static TELLING: AtomicBool = AtomicBool::new(false);

    /// Windows' word for "end the program, I have seen to it".
    const END: i32 = 1;

    /// Tells of hard crashes from now on, also `in_a_box`.
    pub fn watch(in_a_box: bool) {
        IN_A_BOX.store(in_a_box, Ordering::Relaxed);
        // SAFETY: `crashed` has the form Windows calls it in and is always
        // there.
        unsafe { SetUnhandledExceptionFilter(Some(crashed)) };
    }

    /// Windows calls this in the thread that crashed, instead of ending the
    /// program without a word.
    unsafe extern "system" fn crashed(info: *const EXCEPTION_POINTERS) -> i32 {
        if TELLING.swap(true, Ordering::Relaxed) {
            return END; // telling of a crash has crashed
        }
        // SAFETY: Windows gives valid pointers that live until this returns.
        let record = unsafe { *(*info).ExceptionRecord };
        // SAFETY: no name (null) asks for where the program itself is.
        let program = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        let (code, place) = (record.ExceptionCode, record.ExceptionAddress as usize);
        // First the little that surely works.
        journal::last_words(format_args!(
            "CRASH {code:#010x} at {place:#x}; the program is at {program:#x}\n"
        ));
        if code == EXCEPTION_ACCESS_VIOLATION {
            let [how, what] = [0, 1].map(|i| record.ExceptionInformation[i]);
            let how = ["reading", "writing"].get(how).unwrap_or(&"running");
            journal::last_words(format_args!("It was {how} at {what:#x}\n"));
        }
        // After a stack overflow there is no room left to do more here.
        if code != EXCEPTION_STACK_OVERFLOW {
            let way = Backtrace::force_capture();
            journal::last_words(format_args!("{way}\n"));
        }
        // Another thread has a stack of its own.
        let tell = std::thread::Builder::new().spawn(move || {
            let log = journal::keep_crash();
            if IN_A_BOX.load(Ordering::Relaxed) {
                let what = format!("{SORRY}\n\nWindows error {code:#010x}");
                show_message(&with_log(what, log));
            }
        });
        if let Ok(tell) = tell {
            let _ = tell.join();
        }
        END
    }

    /// Writes where no program may.
    pub fn crash() {
        let nowhere = std::hint::black_box(8usize) as *mut u8;
        // SAFETY: it isn't, that is the point: Windows ends the program here.
        unsafe { nowhere.write_volatile(1) };
    }
}

/// Other systems have no such thing to ask for.
#[cfg(not(windows))]
mod hard {
    pub fn watch(_in_a_box: bool) {}

    pub fn crash() {}
}

/// Makes what the program prints reach the terminal it was started from.
/// Returns false if there is none.
#[cfg(windows)]
#[allow(unsafe_code)]
fn connect_terminal() -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};

    // SAFETY: takes no pointers. It only fails, changing nothing, if there
    // is no terminal or the program is already connected to one.
    let connected = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0;
    // Without a terminal the output may still go to a file.
    connected || !std::io::stderr().as_raw_handle().is_null()
}

/// Programs can always print on other systems.
#[cfg(not(windows))]
fn connect_terminal() -> bool {
    true
}

/// Shows `message` in a box and waits until it is closed.
#[cfg(windows)]
#[allow(unsafe_code)]
fn show_message(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW,
    };

    let mut letters = message.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    let message = first.unwrap_or_default() + letters.as_str();
    let (text, title) = (wide(&message), wide("Emberfall"));
    let style = MB_OK | MB_ICONERROR | MB_SETFOREGROUND;
    // SAFETY: both texts end with a zero and live until the call returns;
    // no window (null) as the owner is allowed.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), style) };
}

/// Never needed on other systems (see [`connect_terminal`]).
#[cfg(not(windows))]
fn show_message(_message: &str) {}

/// `text` as Windows wants it: in UTF-16, with a zero at its end.
#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Our icon for the window, which is the program's own.
#[cfg(windows)]
pub fn window_icon() -> Option<winit::window::Icon> {
    use winit::platform::windows::IconExtWindows;

    winit::window::Icon::from_resource(1, None).ok()
}

/// Other systems take it from elsewhere.
#[cfg(not(windows))]
pub fn window_icon() -> Option<winit::window::Icon> {
    None
}

/// The date and time here, for example "2026-12-14 15:04:05".
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn time() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    let mut now = Default::default();
    // SAFETY: `now` can be written to until the call returns.
    unsafe { GetLocalTime(&mut now) };
    format!(
        "{}-{:02}-{:02} {:02}:{:02}:{:02}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    )
}

/// The seconds since 1970: other systems don't say easily what time it is
/// here.
#[cfg(not(windows))]
pub fn time() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |t| t.as_secs()).to_string()
}

/// The system's name and version.
pub fn version() -> String {
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = registry_text(key, "CurrentBuildNumber");
    let build = build.map(|b| format!(" build {b}")).unwrap_or_default();
    format!(
        "{}{build} ({})",
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

/// Where the GOG edition of the original is installed, if it is.
pub fn gog_folder() -> Option<PathBuf> {
    // GOG's number for Diablo.
    let key = r"SOFTWARE\WOW6432Node\GOG.com\Games\1412601690";
    registry_text(key, "path").map(PathBuf::from)
}

/// The text `name` of the `key` in the registry's part for all users.
#[cfg(windows)]
#[allow(unsafe_code)]
fn registry_text(key: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};

    let (key, name) = (wide(key), wide(name));
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the texts end with a zero, `size` is the buffer's size in
    // bytes, and all of them live until the call returns. The kind of value
    // it has isn't asked for (null).
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let text = text.split(|&c| c == 0).next().unwrap_or_default();
    (result == 0 && !text.is_empty()).then(|| String::from_utf16_lossy(text))
}

/// There is no such thing on other systems.
#[cfg(not(windows))]
fn registry_text(_key: &str, _name: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panics_are_explained() {
        let text = describe_panic(&"no such level", "app.rs:12");
        assert!(text.contains("no such level") && text.contains("app.rs:12"));
        let owned: Box<dyn Any + Send> = Box::new(format!("level {}", 17));
        assert!(describe_panic(owned.as_ref(), "").contains("level 17"));
        assert!(describe_panic(&5, "").contains("unknown"));
    }

    #[test]
    fn the_player_is_told_where_the_log_is() {
        let told = with_log("why".to_string(), Some("x.log".into()));
        assert!(told.starts_with("why") && told.ends_with("x.log"));
        assert_eq!(with_log("why".to_string(), None), "why");
        assert!(!time().is_empty());
        assert!(version().contains(std::env::consts::OS));
    }

    /// Crashes when the test below starts it in a program of its own.
    #[test]
    #[ignore = "it crashes"]
    fn crash_hard() {
        let folder = std::env::var_os("EMBERFALL_CRASH_IN").map(PathBuf::from);
        journal::start();
        journal::keep_in(folder.as_deref());
        log::info!("so far so good");
        hard::watch(false);
        hard::crash();
    }

    #[test]
    #[cfg(windows)]
    fn hard_crashes_are_written_down() {
        let folder = std::env::temp_dir().join(format!("d1-test-{}-crash", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "system::tests::crash_hard", "--ignored"])
            .env("EMBERFALL_CRASH_IN", &folder)
            .output()
            .unwrap();
        assert!(!child.status.success());
        let told = std::fs::read_to_string(folder.join("emberfall-crash.log")).unwrap();
        for words in ["so far so good", "CRASH 0xc0000005", "writing at 0x8"] {
            assert!(told.contains(words), "{words}: {told}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
