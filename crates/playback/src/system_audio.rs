//! Keeps the operating system's sound service loaded on Windows.
//!
//! cpal makes one device list for the whole program, on the first thread that
//! asks for sound, and never frees it. Windows unloads the service behind that
//! list when the last thread using it ends, so a sound opened from a short
//! worker thread could leave the next one with a dead list and crash. One
//! quiet thread that never ends makes the list and keeps the service loaded.

/// Call before opening any sound device. Does nothing off Windows.
pub(crate) fn hold() {
    #[cfg(windows)]
    {
        use cpal::traits::HostTrait as _;
        static HELD: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        HELD.get_or_init(|| {
            let (ready, wait) = std::sync::mpsc::channel();
            let started = std::thread::Builder::new()
                .name("system audio".to_owned())
                .spawn(move || {
                    let _ = cpal::default_host().default_output_device();
                    let _ = ready.send(());
                    loop {
                        std::thread::park();
                    }
                });
            match started {
                Ok(_) => {
                    let _ = wait.recv();
                }
                Err(e) => log::warn!("the system audio thread could not start: {e}"),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use cpal::traits::HostTrait as _;

    /// Crashed on Windows: each thread ends before the next one starts.
    #[test]
    fn rel0190_sound_devices_open_from_threads_that_come_and_go() {
        for _ in 0..6 {
            std::thread::spawn(|| {
                super::hold();
                let _ = cpal::default_host().default_output_device();
            })
            .join()
            .unwrap();
        }
    }
}
