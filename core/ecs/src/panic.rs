use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Runs foreign code and turns a panic into its message.
///
/// The world stays usable afterwards: borrows are released while unwinding.
/// Component values may be half updated, which is why the caller must stop
/// running the code that failed.
pub fn catch_panic<R>(run: impl FnOnce() -> R) -> Result<R, String> {
    catch_unwind(AssertUnwindSafe(run)).map_err(message)
}

/// Drops foreign values, whose destructor may panic. The panic was already
/// reported by the panic hook, and nothing else can be done about it.
pub fn drop_safely<T>(value: T) {
    let _ = catch_panic(|| drop(value));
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
