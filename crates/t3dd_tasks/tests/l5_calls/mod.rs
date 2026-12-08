//! What the test programs of lot L5 that call the commands `task.*` share: a source of calls
//! of a person on the machine, granted the scope `admin` or not, and a call answered at once.

use t3dd_command::{CallRequest, Envelope, Registry};

pub use t3dd_command::test_support::local_person as source;
use t3dd_command::test_support::{call_now, result_of};

/// Makes `request` as a person granted every class, without the scope `admin`: a command
/// of reading declared `admin` by mistake is refused here; the envelope, at once.
pub fn call(registry: &Registry, request: CallRequest<'_>) -> Box<Envelope> {
    call_now(registry, &mut source(false), request)
}

/// The result of `name` called with `args`, read as `T`.
pub fn result<T: t3dd_reflect::Reflect + Clone>(registry: &Registry, name: &str, args: &str) -> T {
    let envelope = call(registry, CallRequest::json(name, args));
    result_of(name, &envelope).unwrap_or_else(|said| panic!("{said}"))
}
