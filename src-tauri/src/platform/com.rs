use std::marker::PhantomData;

use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT};

/// COM on the current thread, closed again on drop. Not `Send`: it belongs to its thread.
pub struct Com {
    opened: bool,
    _thread: PhantomData<*const ()>,
}

impl Com {
    pub fn enter(kind: COINIT) -> Self {
        // Fails when the thread already uses the other kind. COM works then too, but is not ours to close.
        let opened = unsafe { CoInitializeEx(None, kind) }.is_ok();
        Self { opened, _thread: PhantomData }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.opened {
            unsafe { CoUninitialize() };
        }
    }
}
