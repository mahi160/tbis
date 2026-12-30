pub use super::noop::window;

pub mod cursor;
mod log;
pub mod now_playing;
pub mod power;
pub mod update;
pub mod video;

/// Process-wide setup: log file, leftovers of a previous update (removed in the background), the `--self-test` flag (runs and exits), WinRT.
/// Keep the result alive for the whole run.
pub fn init() -> Runtime {
    log::init();
    if let Some(bundle) = update::bundle_path() {
        // right after an update the old process may still hold its files, so retry
        std::thread::spawn(move || {
            for _ in 0..10 {
                if crate::update::bundle::clean_up(&bundle) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            crate::log::write("update cleanup: leftover files could not be removed");
        });
    }
    if std::env::args_os().any(|argument| argument == "--self-test") {
        if let Err(error) = crate::mpv::self_test() {
            exit_self_test(Err(error));
        }
        check_video_target();
    }
    Runtime::new().unwrap_or_else(|error| {
        crate::log::write(&format!("Windows runtime initialization failed: {error}"));
        std::process::exit(1);
    })
}

/// Self-test: opens a gpui window and asks for the video's composition target beside
/// gpui's own. Exits with the result.
fn check_video_target() -> ! {
    use gpui_kit::{Empty, WindowOptions};

    gpui_kit::application().run(|cx| {
        let opened = cx.open_window::<Empty>(WindowOptions::default(), |window, _| {
            let checked = video::check_target(window);
            if checked.is_ok() {
                crate::log::write("self-test: the video's composition target is free");
            }
            exit_self_test(checked)
        });
        cx.spawn(async move |_| {
            if let Err(error) = opened.await {
                exit_self_test(Err(format!("self-test: no window: {error}")));
            }
        })
        .detach();
    });
    exit_self_test(Err("self-test: the app ended early".into()))
}

fn exit_self_test(result: Result<(), String>) -> ! {
    let code = match result {
        Ok(()) => 0,
        Err(error) => {
            crate::log::write(&error);
            1
        }
    };
    std::process::exit(code)
}

pub struct Runtime;

impl Runtime {
    fn new() -> Result<Self, String> {
        unsafe {
            windows::Win32::System::WinRT::RoInitialize(
                windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED,
            )
        }
        .map_err(|error| error.to_string())?;
        Ok(Self)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::WinRT::RoUninitialize() };
    }
}

pub(super) fn hwnd(
    window: &impl raw_window_handle::HasWindowHandle,
) -> Result<windows::Win32::Foundation::HWND, String> {
    match window
        .window_handle()
        .map_err(|error| error.to_string())?
        .as_raw()
    {
        raw_window_handle::RawWindowHandle::Win32(handle) => {
            Ok(windows::Win32::Foundation::HWND(handle.hwnd.get() as *mut _))
        }
        _ => Err("expected a Win32 window".into()),
    }
}
