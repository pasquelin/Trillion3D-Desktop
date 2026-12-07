//! The data shapes of the modules of a project, without behaviour: their names, the hosts
//! a program is built for, its launch profiles, and the directory of every module the
//! engine knows. They live here so that the crates of the commands and of the settings,
//! which the contract of the modules names, receive them without depending on it.

use core::fmt;

use crate::error::BaseError;
use crate::text::read_keyword;

/// Fixed (format): the form named by `base.text_invalid` when a host cannot be read.
const HOST_KIND_TEXT_FORM: &str = "a host: `game`, `editor`, `tool` or `server`";
/// Fixed (format): the form named when a launch profile cannot be read.
const HOST_PROFILE_TEXT_FORM: &str =
    "a launch profile: `development`, `shipped_game` or `headless`";

/// The name of a module, as in the directory and in the descriptors (`scene`, `link`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ModuleName(pub &'static str);

impl fmt::Display for ModuleName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// What a program is built for. A `Server` program always runs headless.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HostKind {
    /// A game.
    Game,
    /// The editor.
    Editor,
    /// A tool, never a host of a game.
    Tool,
    /// A dedicated server, without window.
    Server,
}

impl HostKind {
    /// Fixed (structure): every host.
    pub const ALL: [HostKind; 4] = [Self::Game, Self::Editor, Self::Tool, Self::Server];

    /// The bit of the host in a `HostSet`.
    const fn bit(self) -> u8 {
        match self {
            Self::Game => 1,
            Self::Editor => 1 << 1,
            Self::Tool => 1 << 2,
            Self::Server => 1 << 3,
        }
    }

    /// The text form, as in the `hosts` of a manifest.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Editor => "editor",
            Self::Tool => "tool",
            Self::Server => "server",
        }
    }

    /// Reads the text form.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        read_keyword(text, &Self::ALL, Self::as_str, HOST_KIND_TEXT_FORM)
    }
}

impl fmt::Display for HostKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How a program is launched; it picks the initial state of each module. Headless means
/// without window, not without graphics card: the modules present say that.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HostProfile {
    /// A host of development: the tool, the editor.
    Development,
    /// A game built for players.
    ShippedGame,
    /// Without window: a server, the continuous integration, a bench.
    Headless,
}

impl HostProfile {
    /// Fixed (structure): every profile.
    pub const ALL: [HostProfile; 3] = [Self::Development, Self::ShippedGame, Self::Headless];

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Development => "development",
            Self::ShippedGame => "shipped_game",
            Self::Headless => "headless",
        }
    }

    /// Reads the text form.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        read_keyword(text, &Self::ALL, Self::as_str, HOST_PROFILE_TEXT_FORM)
    }
}

impl fmt::Display for HostProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Which output of the preparation of a game a build is (DEC-113), given by the two features
/// it is built with: what the build mark of a game writes and what a host says of itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum ShippedOutput {
    /// A build for development: `t3dd-development`, hence `t3dd-test`.
    Development,
    /// The output "test" of a shipped game: `t3dd-test` alone; the link to the tools is
    /// present and off at launch, the explanations of the commands kept.
    Test,
    /// The output "production": neither feature; no link, no explanations.
    Production,
}

impl ShippedOutput {
    /// Fixed (structure): every output, in the order the generated list writes them, each
    /// variant of the enumeration once.
    pub const ALL: [ShippedOutput; 3] = [Self::Development, Self::Test, Self::Production];

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Development => "development",
            Self::Test => "test",
            Self::Production => "production",
        }
    }

    /// The output of a build whose game turns on `development` and `test`.
    pub const fn of_features(development: bool, test: bool) -> Self {
        if development {
            Self::Development
        } else if test {
            Self::Test
        } else {
            Self::Production
        }
    }
}

impl fmt::Display for ShippedOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A set of hosts, a bit per `HostKind`: the `hosts` of the manifest of a module.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct HostSet(u8);

impl HostSet {
    /// Fixed (structure): no host.
    pub const EMPTY: Self = Self(0);

    /// The set of `hosts`.
    pub const fn of(hosts: &[HostKind]) -> Self {
        let mut bits = 0;
        let mut at = 0;
        while at < hosts.len() {
            bits |= hosts[at].bit();
            at += 1;
        }
        Self(bits)
    }

    /// Whether `host` is in the set.
    #[inline]
    pub const fn contains(self, host: HostKind) -> bool {
        self.0 & host.bit() != 0
    }

    /// The set with `host` added.
    #[inline]
    pub const fn with(self, host: HostKind) -> Self {
        Self(self.0 | host.bit())
    }

    /// Whether the set holds no host.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// One entry of the directory of every module of the engine. The directory is
/// `&'static [KnownModule]`, its only name: a scene loaded on a server knows that a
/// module of rendering is missing by construction, and a command of a missing module
/// answers "module absent", not "unknown command".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KnownModule {
    /// The name of the module, which is also its domain of commands.
    pub name: ModuleName,
    /// The other domains of commands the module owns.
    pub extra_domains: &'static [&'static str],
    /// The hosts the module lives on.
    pub hosts: HostSet,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HasErrorCode;
    use crate::error::codes;
    use crate::test_support::{Outcome, check_keyword_list};

    #[test]
    fn host_set_holds_its_hosts() {
        const CLIENT: HostSet = HostSet::of(&[HostKind::Game, HostKind::Editor]);
        assert!(CLIENT.contains(HostKind::Game) && CLIENT.contains(HostKind::Editor));
        assert!(!CLIENT.contains(HostKind::Server) && !CLIENT.contains(HostKind::Tool));
        assert!(CLIENT.with(HostKind::Server).contains(HostKind::Server));
        assert!(HostSet::EMPTY.is_empty() && !CLIENT.is_empty());
        assert_eq!(
            HostSet::of(&HostKind::ALL),
            HostSet::EMPTY
                .with(HostKind::Game)
                .with(HostKind::Editor)
                .with(HostKind::Tool)
                .with(HostKind::Server)
        );
        let scene = KnownModule {
            name: ModuleName("scene"),
            extra_domains: &[],
            hosts: HostSet::of(&HostKind::ALL),
        };
        assert_eq!(scene.name.to_string(), "scene");
        assert!(scene.hosts.contains(HostKind::Server));
    }

    #[test]
    fn the_output_of_a_build_reads_its_two_features() {
        assert_eq!(
            ShippedOutput::of_features(true, true),
            ShippedOutput::Development
        );
        assert_eq!(
            ShippedOutput::of_features(true, false),
            ShippedOutput::Development
        );
        assert_eq!(ShippedOutput::of_features(false, true), ShippedOutput::Test);
        assert_eq!(
            ShippedOutput::of_features(false, false),
            ShippedOutput::Production
        );
        let texts: Vec<String> = ShippedOutput::ALL
            .iter()
            .map(ShippedOutput::to_string)
            .collect();
        assert_eq!(texts, ["development", "test", "production"]);
        for output in ShippedOutput::ALL {
            assert_eq!(output.to_string(), output.as_str());
        }
    }

    #[test]
    fn host_texts_stable() {
        let hosts: Vec<&str> = HostKind::ALL.iter().map(|host| host.as_str()).collect();
        assert_eq!(hosts, ["game", "editor", "tool", "server"]);
        for host in HostKind::ALL {
            assert_eq!(HostKind::parse(&host.to_string()), Ok(host));
        }
        let profiles: Vec<&str> = HostProfile::ALL
            .iter()
            .map(|profile| profile.as_str())
            .collect();
        assert_eq!(profiles, ["development", "shipped_game", "headless"]);
        for profile in HostProfile::ALL {
            assert_eq!(HostProfile::parse(&profile.to_string()), Ok(profile));
        }
        for bad in ["", "Game", "client", "shipped game"] {
            assert_eq!(
                HostKind::parse(bad).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{bad}"
            );
            assert_eq!(
                HostProfile::parse(bad).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{bad}"
            );
        }
    }

    #[test]
    fn host_lists_are_whole() -> Outcome {
        check_keyword_list(
            &HostKind::ALL,
            4,
            |host| match host {
                HostKind::Game => 0,
                HostKind::Editor => 1,
                HostKind::Tool => 2,
                HostKind::Server => 3,
            },
            HostKind::as_str,
            HostKind::parse("client"),
        )?;
        check_keyword_list(
            &HostProfile::ALL,
            3,
            |profile| match profile {
                HostProfile::Development => 0,
                HostProfile::ShippedGame => 1,
                HostProfile::Headless => 2,
            },
            HostProfile::as_str,
            HostProfile::parse("shipped"),
        )
    }
}
