//! COM (and so WinRT) on the threads that call into it: each thread joins
//! the multithreaded apartment once. Threads that host windows join a
//! single-threaded one themselves instead.

use std::cell::Cell;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

thread_local! {
    static JOINED: Cell<bool> = const { Cell::new(false) };
}

/// Join the multithreaded apartment, once per thread. A thread already in a
/// single-threaded one stays there (the call just reports that).
pub fn mta() {
    JOINED.with(|j| {
        if !j.get() {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            j.set(true);
        }
    });
}

/// Something Windows hands out that's safe to move to another thread here
/// (free-threaded COM objects, used from one thread at a time).
pub struct Moved<T>(pub T);

unsafe impl<T> Send for Moved<T> {}
