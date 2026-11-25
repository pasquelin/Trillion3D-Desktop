//! What the test programs of lot L5 that call the commands `task.*` share: a source of calls
//! of a person on the machine, granted the scope `admin` or not, and a call answered at once.

use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, Envelope, Grants, Registry, Status,
};

/// A source of calls of a person on the machine: every class granted, and `admin` when
/// `admin`.
pub fn source(admin: bool) -> CallSource {
    let grants = Grants::NONE.grant_all();
    CallSource::new(
        1,
        CallOrigin::Local,
        if admin { grants.grant_admin() } else { grants },
        (AuthorKind::Person, 0),
        true,
    )
}

/// Makes `request` from `source`; the envelope, at once.
pub fn call_from(
    source: &mut CallSource,
    registry: &Registry,
    request: CallRequest<'_>,
) -> Box<Envelope> {
    let name = request.name.to_owned();
    match registry.call(source, request).ready() {
        Some(envelope) => envelope,
        None => panic!("{name} answers at once"),
    }
}

/// Makes `request` as a person granted every class, without the scope `admin`: a command
/// of reading declared `admin` by mistake is refused here; the envelope, at once.
pub fn call(registry: &Registry, request: CallRequest<'_>) -> Box<Envelope> {
    call_from(&mut source(false), registry, request)
}

/// The result of `name` called with `args`, read as `T`.
pub fn result<T: t3dd_reflect::Reflect + Clone>(registry: &Registry, name: &str, args: &str) -> T {
    let envelope = call(registry, CallRequest::json(name, args));
    assert_eq!(
        envelope.status,
        Status::Done,
        "{name}: {:?}",
        envelope.error
    );
    match envelope.result_as::<T>() {
        Some(value) => value.clone(),
        None => panic!("{name} answers its result"),
    }
}
