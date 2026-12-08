//! The class of service of the calling thread, as the system reports it: read on macOS by
//! `objc2-foundation` (`NSThread::qualityOfService`), the system of the measuring machine; not
//! read elsewhere. The one reading of every bench that poses a class and reads it back.

/// What a reading says outside macOS.
pub const CLASS_NOT_READ: &str = "not read on this system";

/// Fixed (format): every name a reading can say, in a fixed order: the five classes, from the most to the least
/// urgent, `other`, then [`CLASS_NOT_READ`]. A bench that counts the readings counts by it.
pub const CLASS_NAMES: [&str; 7] = [
    "interactive",
    "user-initiated",
    "default",
    "utility",
    "background",
    "other",
    CLASS_NOT_READ,
];

/// The name of the class of the calling thread: `interactive`, `user-initiated`, `default`,
/// `utility`, `background` or `other`; [`CLASS_NOT_READ`] outside macOS.
#[cfg(target_os = "macos")]
pub fn thread_class() -> &'static str {
    class_name(thread_class_raw())
}

/// The raw class of the calling thread, as the system numbers it: the cheapest read, for a
/// bench that times it and names it after ([`class_name`]).
#[cfg(target_os = "macos")]
pub fn thread_class_raw() -> isize {
    objc2::rc::autoreleasepool(|_| {
        objc2_foundation::NSThread::currentThread()
            .qualityOfService()
            .0
    })
}

/// The name of the raw class `raw`, as [`thread_class`] gives it.
#[cfg(target_os = "macos")]
pub fn class_name(raw: isize) -> &'static str {
    use objc2_foundation::NSQualityOfService;
    match NSQualityOfService(raw) {
        NSQualityOfService::UserInteractive => CLASS_NAMES[0],
        NSQualityOfService::UserInitiated => CLASS_NAMES[1],
        NSQualityOfService::Default => CLASS_NAMES[2],
        NSQualityOfService::Utility => CLASS_NAMES[3],
        NSQualityOfService::Background => CLASS_NAMES[4],
        _ => CLASS_NAMES[5],
    }
}

/// The class is not read outside macOS.
#[cfg(not(target_os = "macos"))]
pub fn thread_class() -> &'static str {
    CLASS_NOT_READ
}
