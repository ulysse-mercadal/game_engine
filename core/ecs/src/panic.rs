use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Runs foreign code and turns a panic into its message.
///
/// The world stays usable afterwards: borrows are released while unwinding.
/// Component values may be half updated, which is why the caller must stop
/// running the code that failed.
pub(crate) fn catch_panic<R>(run: impl FnOnce() -> R) -> Result<R, String> {
    catch_unwind(AssertUnwindSafe(run)).map_err(message)
}

fn message(payload: Box<dyn Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        return (*message).to_owned();
    }
    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }
    // Dropping a payload of unknown type could panic again.
    std::mem::forget(payload);
    "unknown panic".to_owned()
}
