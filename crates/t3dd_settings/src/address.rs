//! The address of an entry: a setting has one value per world, per output or per user
//! profile, and an entry of the session may aim at one of them. An address is never part of
//! the name of a setting (`docs/design/reglages.md` §3.4): `frame.sim.rate_hz@preview` is the
//! setting `frame.sim.rate_hz`, for the track `preview`.

use core::fmt;

use t3dd_base::{NameKey, TrackId};

/// Fixed (format): what separates the name of a setting from its address, read and written.
const ADDRESS_MARK: &str = "@";

/// The same mark, as the one character it is: a search for it scans the bytes, with no
/// searcher to set up.
const ADDRESS_MARK_CHAR: char = ADDRESS_MARK.as_bytes()[0] as char;
const _: () = assert!(
    ADDRESS_MARK.len() == 1,
    "the address mark is one ASCII character"
);

/// Fixed (format): what starts the address of a track in its long form (`name@track:<track>`);
/// the address is written in its short form, `name@<track>`.
const TRACK_PREFIX: &str = "track:";

/// Fixed (format): what starts the address of an output stage, read and written.
const OUTPUT_PREFIX: &str = "output:";

/// Fixed (format): what starts the address of a user profile, read and written.
const USER_PREFIX: &str = "user:";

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
        f.write_str(t3dd_base::joined_text!(
            "an address is `",
            ADDRESS_MARK,
            "<track>`, `",
            ADDRESS_MARK,
            TRACK_PREFIX,
            "<track>`, `",
            ADDRESS_MARK,
            OUTPUT_PREFIX,
            "<stage>` or `",
            ADDRESS_MARK,
            USER_PREFIX,
            "<profile>`, each a name `[a-z][a-z0-9_]*` or, for a track, its number",
        ))
    }
}

impl std::error::Error for AddressInvalid {}

/// The name of a setting written before the address of `text`; none when `text` has no address.
pub(crate) fn addressed_name(text: &str) -> Option<&str> {
    text.split_once(ADDRESS_MARK_CHAR).map(|(name, _)| name)
}

/// The name of a setting in `text`, its address `@…` aside, if it has one.
pub(crate) fn bare_name(text: &str) -> &str {
    addressed_name(text).unwrap_or(text)
}

/// Splits `text` into the name of a setting and its address.
pub(crate) fn split_address(text: &str) -> Result<(&str, Address), AddressInvalid> {
    let Some((name, address)) = text.split_once(ADDRESS_MARK_CHAR) else {
        return Ok((text, Address::Common));
    };
    let key = |text: &str| NameKey::new(text).map_err(|_| AddressInvalid);
    let track = |text: &str| match text.parse::<u16>() {
        Ok(number) if !text.starts_with('+') => Ok(TrackName::Id(TrackId::from_raw(number))),
        _ => key(text).map(TrackName::Named),
    };
    let address = if let Some(stage) = address.strip_prefix(OUTPUT_PREFIX) {
        Address::Output(key(stage)?)
    } else if let Some(profile) = address.strip_prefix(USER_PREFIX) {
        Address::User(UserProfileId(key(profile)?))
    } else if let Some(name) = address.strip_prefix(TRACK_PREFIX) {
        Address::Track(track(name)?)
    } else {
        Address::Track(track(address)?)
    };
    Ok((name, address))
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let prefix = match self {
            Self::Common => return Ok(()),
            Self::Track(_) => ADDRESS_MARK,
            Self::Output(_) => t3dd_base::joined_text!(ADDRESS_MARK, OUTPUT_PREFIX),
            Self::User(_) => t3dd_base::joined_text!(ADDRESS_MARK, USER_PREFIX),
        };
        f.write_str(prefix)?;
        match self {
            Self::Common => Ok(()),
            Self::Track(TrackName::Id(id)) => write!(f, "{id}"),
            Self::Track(TrackName::Named(name)) => write!(f, "{name}"),
            Self::Output(stage) => write!(f, "{stage}"),
            Self::User(profile) => write!(f, "{profile}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::user_profile;
    use t3dd_base::test_support::name_key;

    #[test]
    fn addresses_read_in_every_form() {
        assert_eq!(split_address("a.b"), Ok(("a.b", Address::Common)));
        assert_eq!(
            split_address("frame.sim.rate_hz@preview"),
            Ok((
                "frame.sim.rate_hz",
                Address::Track(TrackName::Named(name_key("preview")))
            ))
        );
        assert_eq!(
            split_address("a.b@track:3"),
            Ok(("a.b", Address::Track(TrackName::Id(TrackId::from_raw(3)))))
        );
        assert_eq!(
            split_address("frame.output.rate_hz@output:wall"),
            Ok(("frame.output.rate_hz", Address::Output(name_key("wall"))))
        );
        assert_eq!(
            split_address("ui.text_scale@user:p2"),
            Ok(("ui.text_scale", Address::User(user_profile("p2"))))
        );
        assert_eq!(split_address("a.b@Bad"), Err(AddressInvalid));
        assert_eq!(split_address("a.b@output:"), Err(AddressInvalid));
        assert_eq!(split_address("a.b@+3"), Err(AddressInvalid));
        let written = Address::Output(name_key("wall")).to_string();
        assert_eq!(written, "@output:wall");
    }
}
