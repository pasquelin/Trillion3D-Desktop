//! The address of an entry: a setting has one value per world, per output or per user
//! profile, and an entry of the session may aim at one of them. An address is never part of
//! the name of a setting (`docs/design/reglages.md` §3.4): `frame.sim.rate_hz@preview` is the
//! setting `frame.sim.rate_hz`, for the track `preview`.

use core::fmt;

use t3dd_base::{NameKey, TrackId};

/// A local person: the account of a console, the user of the system, a profile made in a
/// menu. Several live at once on a shared screen.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct UserProfileId(pub NameKey);

impl fmt::Display for UserProfileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// A track, by its number or by the name it was born with.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TrackName {
    /// Its number.
    Id(TrackId),
    /// Its name.
    Named(NameKey),
}

/// What an entry aims at.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Address {
    /// Every world, output or profile that has no entry of its own: the common entry.
    #[default]
    Common,
    /// One track (`name@<track>`, or the long form `name@track:<track>`).
    Track(TrackName),
    /// One output stage (`name@output:<stage>`).
    Output(NameKey),
    /// One user profile (`name@user:<profile>`).
    User(UserProfileId),
}

/// An address that cannot be read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AddressInvalid;

impl fmt::Display for AddressInvalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "an address is `@<track>`, `@track:<track>`, `@output:<stage>` or `@user:<profile>`, each a name `[a-z][a-z0-9_]*` or, for a track, its number",
        )
    }
}

impl std::error::Error for AddressInvalid {}

/// Splits `text` into the name of a setting and its address.
pub(crate) fn split_address(text: &str) -> Result<(&str, Address), AddressInvalid> {
    let Some((name, address)) = text.split_once('@') else {
        return Ok((text, Address::Common));
    };
    let key = |text: &str| NameKey::new(text).map_err(|_| AddressInvalid);
    let track = |text: &str| match text.parse::<u16>() {
        Ok(number) if !text.starts_with('+') => Ok(TrackName::Id(TrackId::from_raw(number))),
        _ => key(text).map(TrackName::Named),
    };
    let address = if let Some(stage) = address.strip_prefix("output:") {
        Address::Output(key(stage)?)
    } else if let Some(profile) = address.strip_prefix("user:") {
        Address::User(UserProfileId(key(profile)?))
    } else if let Some(name) = address.strip_prefix("track:") {
        Address::Track(track(name)?)
    } else {
        Address::Track(track(address)?)
    };
    Ok((name, address))
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Common => Ok(()),
            Self::Track(TrackName::Id(id)) => write!(f, "@{id}"),
            Self::Track(TrackName::Named(name)) => write!(f, "@{name}"),
            Self::Output(stage) => write!(f, "@output:{stage}"),
            Self::User(profile) => write!(f, "@user:{profile}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> NameKey {
        let Ok(key) = NameKey::new(text) else {
            panic!("a valid key: {text}");
        };
        key
    }

    #[test]
    fn addresses_read_in_every_form() {
        assert_eq!(split_address("a.b"), Ok(("a.b", Address::Common)));
        assert_eq!(
            split_address("frame.sim.rate_hz@preview"),
            Ok((
                "frame.sim.rate_hz",
                Address::Track(TrackName::Named(key("preview")))
            ))
        );
        assert_eq!(
            split_address("a.b@track:3"),
            Ok(("a.b", Address::Track(TrackName::Id(TrackId::from_raw(3)))))
        );
        assert_eq!(
            split_address("frame.output.rate_hz@output:wall"),
            Ok(("frame.output.rate_hz", Address::Output(key("wall"))))
        );
        assert_eq!(
            split_address("ui.text_scale@user:p2"),
            Ok(("ui.text_scale", Address::User(UserProfileId(key("p2")))))
        );
        assert_eq!(split_address("a.b@Bad"), Err(AddressInvalid));
        assert_eq!(split_address("a.b@output:"), Err(AddressInvalid));
        assert_eq!(split_address("a.b@+3"), Err(AddressInvalid));
        let written = Address::Output(key("wall")).to_string();
        assert_eq!(written, "@output:wall");
    }
}
