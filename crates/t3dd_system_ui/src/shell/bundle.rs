//! The bundle of the application, which the notifications of the system ask for.

use objc2_foundation::NSBundle;

/// The identifier of the bundle the program runs from; none for a program run bare, as in
/// development.
pub(crate) fn identifier() -> Option<String> {
    NSBundle::mainBundle()
        .bundleIdentifier()
        .map(|identifier| identifier.to_string())
}
