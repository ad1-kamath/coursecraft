//! Running entry-point work on a thread with a full-sized stack.

/// Stack for a command. Windows gives a program's main thread 1 MB, which an
/// unoptimised build can overflow while parsing arguments or opening a
/// course; macOS and Linux give 8 MB, so every platform gets that much here.
pub const COMMAND_STACK_BYTES: usize = 8 * 1024 * 1024;

/// Why [`run_on_command_stack`] did not return the work's value.
#[derive(Debug)]
pub enum StackRunError {
    /// The worker thread could not be started.
    Spawn(std::io::Error),
    /// The worker thread panicked; its panic message is already on stderr.
    Panic(Box<dyn std::any::Any + Send>),
}

impl std::fmt::Display for StackRunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StackRunError::Spawn(e) => write!(f, "{e}"),
            StackRunError::Panic(_) => write!(f, "the command thread panicked"),
        }
    }
}

impl std::error::Error for StackRunError {}

/// Run `work` on a thread with [`COMMAND_STACK_BYTES`] of stack and return
/// its value. stdin and stdout are shared with the calling thread, so a
/// stdio server keeps its usual behaviour.
pub fn run_on_command_stack<T, F>(work: F) -> Result<T, StackRunError>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let worker = std::thread::Builder::new()
        .name("command".to_owned())
        .stack_size(COMMAND_STACK_BYTES)
        .spawn(work)
        .map_err(StackRunError::Spawn)?;
    worker.join().map_err(StackRunError::Panic)
}

#[cfg(test)]
mod tests {
    use super::{StackRunError, run_on_command_stack};

    #[test]
    fn m108_s2_command_stack_helper_returns_the_work_result() {
        let value = run_on_command_stack(|| 42).expect("helper runs the work");
        assert_eq!(value, 42);
    }

    #[test]
    fn m108_s2_command_stack_helper_runs_from_a_windows_sized_stack() {
        let value = std::thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn(|| run_on_command_stack(|| 7))
            .expect("spawn caller")
            .join()
            .expect("caller does not panic")
            .expect("helper runs the work");
        assert_eq!(value, 7);
    }

    #[test]
    fn m108_s2_command_stack_helper_reports_a_panic_without_unwinding() {
        let err = run_on_command_stack(|| panic!("boom")).expect_err("panic is reported");
        assert!(
            matches!(err, StackRunError::Panic(_)),
            "expected Panic, got {err:?}"
        );
    }
}
