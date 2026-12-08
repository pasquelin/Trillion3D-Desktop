//! What the test programs of lot L5 that call the commands `task.*` share: the result of a call
//! of a person on the machine, answered at once.

use t3dd_command::Registry;

use t3dd_command::test_support::result_now;

/// The result of `name` called with `args`, read as `T`.
pub fn result<T: t3dd_reflect::Reflect + Clone>(registry: &Registry, name: &str, args: &str) -> T {
    result_now(registry, name, args).unwrap_or_else(|said| panic!("{said}"))
}
