//! A named mutex, and a hidden window that receives `WM_COPYDATA` from later launches.

use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::mpsc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, TRUE,
        WPARAM,
    },
    System::{
        DataExchange::COPYDATASTRUCT,
        LibraryLoader::GetModuleHandleW,
        Threading::{CreateMutexW, GetCurrentThreadId},
    },
    UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow,
        DispatchMessageW, FindWindowW, GWL_STYLE, GWLP_USERDATA, GetMessageW, GetWindowLongPtrW,
        GetWindowThreadProcessId, MSG, PostThreadMessageW, RegisterClassExW, SMTO_NORMAL,
        SendMessageTimeoutW, SetWindowLongPtrW, UnregisterClassW, WM_COPYDATA, WM_NCCREATE,
        WM_NCDESTROY, WM_QUIT, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TRANSPARENT, WS_OVERLAPPED, WS_POPUP, WS_VISIBLE,
    },
};

use super::Acquired;

/// The `dwData` the plugin marks its messages with.
const COPYDATA_MARK: usize = 1542;
const SEND_TIMEOUT_MS: u32 = 10_000;
const RETRY: Duration = Duration::from_millis(100);
/// How long a second launch looks for the running manager before giving up.
const WAIT: Duration = Duration::from_secs(5);

type Activate = Box<dyn Fn() + Send>;

/// The held mutex and the thread of the listening window.
pub struct Instance {
    mutex: HANDLE,
    listener: u32,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: the id names the listener thread, which is joined before the mutex that
        // announces it is closed.
        unsafe { PostThreadMessageW(self.listener, WM_QUIT, 0, 0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        // SAFETY: the handle was opened by `acquire` and is closed once.
        unsafe { CloseHandle(self.mutex) };
    }
}

#[derive(Clone)]
struct Names {
    mutex: Vec<u16>,
    class: Vec<u16>,
    window: Vec<u16>,
}

impl Names {
    fn new(identifier: &str) -> Self {
        let wide = |suffix: &str| {
            format!("{identifier}-{suffix}")
                .encode_utf16()
                .chain([0])
                .collect()
        };
        Self {
            mutex: wide("sim"),
            class: wide("sic"),
            window: wide("siw"),
        }
    }
}

/// Becomes the single instance, or tells the running one to show itself. `activate` runs on
/// the listener thread for each later launch.
pub fn acquire(activate: impl Fn() + Send + 'static) -> Acquired {
    acquire_named(super::IDENTIFIER, WAIT, Box::new(activate))
}

fn acquire_named(identifier: &str, wait: Duration, activate: Activate) -> Acquired {
    let names = Names::new(identifier);
    let deadline = Instant::now() + wait;
    loop {
        // SAFETY: the name is nul terminated and outlives the call.
        let mutex = unsafe { CreateMutexW(null(), TRUE, names.mutex.as_ptr()) };
        // SAFETY: reads the calling thread's error of the call above.
        let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if !mutex.is_null() && !exists {
            return match listen(names, activate) {
                Some((listener, thread)) => Acquired::Primary(Instance {
                    mutex,
                    listener,
                    thread: Some(thread),
                }),
                None => {
                    // SAFETY: the handle was just opened.
                    unsafe { CloseHandle(mutex) };
                    Acquired::Unresponsive
                }
            };
        }
        if !mutex.is_null() {
            // SAFETY: closes this launch's reference; the owner keeps the mutex.
            unsafe { CloseHandle(mutex) };
        }
        if notify(&names) {
            return Acquired::Secondary;
        }
        // The owner may still be starting, or ending: try both again for a while.
        if Instant::now() >= deadline {
            return Acquired::Unresponsive;
        }
        thread::sleep(RETRY);
    }
}

/// The plugin's message: the working directory and the arguments.
fn payload(cwd: &str, args: &[String]) -> Vec<u8> {
    format!("{cwd}|{}\0", args.join("|")).into_bytes()
}

fn notify(names: &Names) -> bool {
    // SAFETY: both names are nul terminated.
    let window = unsafe { FindWindowW(names.class.as_ptr(), names.window.as_ptr()) };
    if window.is_null() {
        return false;
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    let args: Vec<String> = std::env::args_os()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let bytes = payload(&cwd.to_string_lossy(), &args);
    let data = COPYDATASTRUCT {
        dwData: COPYDATA_MARK,
        cbData: bytes.len() as u32,
        lpData: bytes.as_ptr() as *mut c_void,
    };
    let mut process = 0;
    let mut answer = 0;
    // SAFETY: `data` and the bytes it points to outlive the synchronous send.
    unsafe {
        GetWindowThreadProcessId(window, &mut process);
        AllowSetForegroundWindow(process);
        SendMessageTimeoutW(
            window,
            WM_COPYDATA,
            0,
            &data as *const COPYDATASTRUCT as LPARAM,
            SMTO_NORMAL,
            SEND_TIMEOUT_MS,
            &mut answer,
        ) != 0
    }
}

/// Starts the thread that owns the hidden window. Its own message loop keeps the window
/// procedure from ever running inside the application.
fn listen(names: Names, activate: Activate) -> Option<(u32, JoinHandle<()>)> {
    let (ready, started) = mpsc::channel();
    let thread = thread::Builder::new()
        .name("single-instance".into())
        .spawn(move || {
            // SAFETY: the window is created, pumped and destroyed on this thread.
            unsafe {
                let window = create_window(&names, activate);
                let _ = ready.send((!window.is_null()).then(|| GetCurrentThreadId()));
                if window.is_null() {
                    return;
                }
                let mut message: MSG = std::mem::zeroed();
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&message);
                }
                DestroyWindow(window);
                UnregisterClassW(names.class.as_ptr(), GetModuleHandleW(null()));
            }
        })
        .ok()?;
    let listener = started.recv().ok().flatten()?;
    Some((listener, thread))
}

/// # Safety
/// The calling thread must pump the window's messages and destroy it.
unsafe fn create_window(names: &Names, activate: Activate) -> HWND {
    // SAFETY: every pointer refers to a live value for the duration of its call; the boxed
    // callback is owned by the window and freed in `WM_NCDESTROY`.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_procedure),
            hInstance: instance,
            lpszClassName: names.class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&class);
        let activate = Box::into_raw(Box::new(activate));
        let window = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            names.class.as_ptr(),
            names.window.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            activate as *const c_void,
        );
        if !window.is_null() {
            SetWindowLongPtrW(window, GWL_STYLE, (WS_VISIBLE | WS_POPUP) as isize);
        }
        window
    }
}

unsafe extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the system passes the structures these messages document, and the user data
    // is the callback stored at creation.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
            return DefWindowProcW(window, message, wparam, lparam);
        }
        let activate = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Activate;
        match message {
            WM_COPYDATA => {
                let data = &*(lparam as *const COPYDATASTRUCT);
                if data.dwData == COPYDATA_MARK && !activate.is_null() {
                    (*activate)();
                    return 1;
                }
            }
            WM_NCDESTROY if !activate.is_null() => {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                drop(Box::from_raw(activate));
            }
            _ => {}
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use super::*;

    /// Names of the test's own: the application's must never be touched by a test.
    fn identifier(test: &str) -> String {
        format!("dev.vjump.test-{test}-{}", std::process::id())
    }

    #[test]
    fn the_names_and_message_are_the_plugin_s() {
        let names = Names::new(super::super::IDENTIFIER);
        let text = |wide: &[u16]| String::from_utf16(&wide[..wide.len() - 1]).unwrap();
        assert_eq!(text(&names.mutex), "dev.vjump.comfyui-desktop-sim");
        assert_eq!(text(&names.class), "dev.vjump.comfyui-desktop-sic");
        assert_eq!(text(&names.window), "dev.vjump.comfyui-desktop-siw");
        let args = ["first".to_owned(), "--flag".to_owned()];
        assert_eq!(payload("C:\\work", &args), b"C:\\work|first|--flag\0");
    }

    #[test]
    fn a_second_launch_activates_the_first_until_it_ends() {
        let identifier = identifier("activate");
        let activations = Arc::new(AtomicUsize::new(0));
        let counted = activations.clone();
        let first = acquire_named(
            &identifier,
            Duration::from_secs(1),
            Box::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
            }),
        );
        assert!(matches!(first, Acquired::Primary(_)));

        let second = acquire_named(&identifier, Duration::from_secs(1), Box::new(|| {}));
        assert!(matches!(second, Acquired::Secondary));
        assert_eq!(activations.load(Ordering::SeqCst), 1);

        drop(first);
        let third = acquire_named(&identifier, Duration::from_secs(1), Box::new(|| {}));
        assert!(matches!(third, Acquired::Primary(_)));
    }

    #[test]
    fn a_holder_that_does_not_answer_is_not_started_over() {
        let identifier = identifier("unresponsive");
        let names = Names::new(&identifier);
        // SAFETY: the name is nul terminated.
        let held = unsafe { CreateMutexW(null(), TRUE, names.mutex.as_ptr()) };
        assert!(!held.is_null());
        let result = acquire_named(&identifier, Duration::from_millis(250), Box::new(|| {}));
        assert!(matches!(result, Acquired::Unresponsive));
        // SAFETY: opened above.
        unsafe { CloseHandle(held) };
    }
}
