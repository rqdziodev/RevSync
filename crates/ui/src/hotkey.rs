use std::{
    ptr::null_mut,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
    thread,
};
use windows_sys::Win32::{
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_F6},
        WindowsAndMessaging::{
            GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT,
        },
    },
};

const ID: i32 = 0x465;
pub struct Hotkey {
    thread_id: u32,
    worker: Option<thread::JoinHandle<()>>,
}
impl Hotkey {
    pub fn register(mode: Arc<AtomicBool>) -> Option<Self> {
        let (ready, rx) = mpsc::sync_channel(1);
        // Thread-scoped hotkeys need a dedicated queue independent of GPUI's
        // render loop (which can pause when the window is hidden).
        let worker = thread::Builder::new()
            .name("RevSync F6".into())
            .spawn(move || unsafe {
                let mut msg = MSG::default();
                PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
                if RegisterHotKey(null_mut(), ID, MOD_NOREPEAT, VK_F6 as u32) == 0 {
                    return;
                }
                if ready.send(GetCurrentThreadId()).is_ok() {
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                        if msg.message == WM_HOTKEY && msg.wParam == ID as usize {
                            mode.fetch_xor(true, Relaxed);
                        }
                    }
                }
                UnregisterHotKey(null_mut(), ID);
            })
            .ok()?;
        let thread_id = rx.recv().ok()?;
        Some(Self {
            thread_id,
            worker: Some(worker),
        })
    }
}
impl Drop for Hotkey {
    fn drop(&mut self) {
        // The queue was initialized before the worker returned its own ID.
        if unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) } != 0
            && let Some(thread) = self.worker.take()
        {
            let _ = thread.join();
        }
    }
}
#[test]
#[ignore = "Requires F6 to be available on the Windows desktop"]
fn global_toggle_and_release() {
    let mode = Arc::new(AtomicBool::new(false));
    let key = Hotkey::register(mode.clone()).expect("F6 busy");
    assert!(Hotkey::register(mode.clone()).is_none());
    for expected in [true, false] {
        assert_ne!(
            unsafe { PostThreadMessageW(key.thread_id, WM_HOTKEY, ID as usize, 0) },
            0
        );
        for _ in 0..100 {
            if mode.load(Relaxed) == expected {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(mode.load(Relaxed), expected);
    }
    drop(key);
    assert!(Hotkey::register(mode).is_some());
}
