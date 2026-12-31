//! The role a program plays, judged at its start (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/009-core-le-multijoueur-par-defaut-compo.md` §3.12, DEC-136): the
//! role decides the tracks the facade makes, and a role whose option, module or host is missing
//! is refused before anything of the conductor is made, with what unblocks it. The facade names
//! no type of an option: it reads whether the command that makes the tracks of a role is in the
//! registry, and whether the module a role needs is present.

use t3dd_base::{EngineError, HostKind, ModuleName, error_codes, message};
use t3dd_command::Registry;

use crate::boot::error;
use crate::settings::foundation::RoleChoice;

error_codes! {
    /// The role needs an option of the build the program was built without.
    pub ROLE_NEEDS_OPTION = "engine.role_needs_option";
    /// The role needs a module the program does not hold.
    pub ROLE_NEEDS_MODULE = "engine.role_needs_module";
    /// The role is not one the program, by the host it is built for, plays.
    pub ROLE_NEEDS_HOST = "engine.role_needs_host";
}

/// Fixed (format): the command that pairs a mirror to the main track, declared by the option
/// `paired-tracks`; the role `local_pair` makes its tracks through it.
const PAIRING_COMMAND: &str = "frame.pairing.create";

/// Fixed (format): the option of the build that declares the pairing.
const PAIRED_TRACKS_OPTION: &str = "paired-tracks";

/// The module of the network, which the roles played with others need: the owner of the
/// reserved domain `net` the grammar declares, so that the name is written once.
const NETWORK_MODULE: ModuleName = t3dd_command::grammar::NET_MODULE;

/// What the program holds that a role may need: the host it is built for, whether its registry
/// declares the pairing, whether the module of the network is present.
pub(crate) struct RoleMeans {
    pub(crate) kind: HostKind,
    pub(crate) pairing: bool,
    pub(crate) network: bool,
}

impl RoleMeans {
    /// What `commands` and the modules `present` give.
    pub(crate) fn of(commands: &Registry, mut present: impl Iterator<Item = ModuleName>) -> Self {
        Self {
            kind: commands.host().kind,
            pairing: commands.find(PAIRING_COMMAND).is_some(),
            network: present.any(|module| module == NETWORK_MODULE),
        }
    }
}

/// Judges `role` against what the program holds: `Ok` for a role whose tracks the facade makes;
/// the refusal that says what is missing and what unblocks it otherwise. The host is judged
/// first: a program built for the host `Server` plays the role `server` only; a program built
/// for `Game` or `Editor` plays every other role; a program built for `Tool` plays none.
///
/// # Errors
///
/// `engine.role_needs_host`, `engine.role_needs_option`, `engine.role_needs_module`; and, for a
/// role whose needs are all there, the refusal of a part of the host: the tracks of a pair, or of
/// a role played through the network, are made by the commands of the option or of the module
/// (`frame-L9`, P9), which no program of this phase carries.
pub(crate) fn judge(role: RoleChoice, means: &RoleMeans) -> Result<(), EngineError> {
    let plays_server = means.kind == HostKind::Server;
    let plays_games = matches!(means.kind, HostKind::Game | HostKind::Editor);
    match role {
        RoleChoice::Server if !plays_server => Err(needs_host(HostKind::Server)),
        RoleChoice::Solo
        | RoleChoice::LocalPair
        | RoleChoice::Host
        | RoleChoice::Join
        | RoleChoice::ScriptedPlayer
            if !plays_games =>
        {
            Err(needs_host(HostKind::Game))
        }
        RoleChoice::Solo => Ok(()),
        RoleChoice::LocalPair if !means.pairing => Err(EngineError::new(
            ROLE_NEEDS_OPTION,
            message!("the role local_pair needs the option {option} of the build", option = PAIRED_TRACKS_OPTION;
                     hint = "build the program with the option {option}, or play another role"),
        )),
        RoleChoice::Host | RoleChoice::Join | RoleChoice::ScriptedPlayer | RoleChoice::Server
            if !means.network =>
        {
            Err(EngineError::new(
                ROLE_NEEDS_MODULE,
                message!("this role needs the module {module}, which the program does not hold", module = NETWORK_MODULE.0;
                         hint = "add the module {module} to the project, then build it again"; hint_command = "project.module.add"),
            ))
        }
        RoleChoice::LocalPair
        | RoleChoice::Host
        | RoleChoice::Join
        | RoleChoice::ScriptedPlayer
        | RoleChoice::Server => Err(error::part(
            "the tracks of the role",
            &"they are made by the commands of the option or of the module the role needs, which this program does not carry yet",
        )),
    }
}

/// The role is played by a program built for the host `host` only.
fn needs_host(host: HostKind) -> EngineError {
    EngineError::new(
        ROLE_NEEDS_HOST,
        message!("this role is played by a program built for the host {host}", host = host.as_str();
                 hint = "start the program built for the host {host}, or play a role of this one"),
    )
}

#[cfg(test)]
mod tests {
    use super::{RoleMeans, judge};
    use crate::settings::foundation::RoleChoice;
    use t3dd_base::HostKind;

    /// Every role, in a program of each host that holds every need: a server plays `server`
    /// only, a game and an editor every other role, a tool none; the roles that make more than
    /// one track are refused as a part of the host, never for a need that is there.
    #[test]
    fn a_role_whose_needs_are_there_is_never_refused_for_them() {
        for kind in HostKind::ALL {
            let means = RoleMeans {
                kind,
                pairing: true,
                network: true,
            };
            for role in [
                RoleChoice::Solo,
                RoleChoice::LocalPair,
                RoleChoice::Host,
                RoleChoice::Join,
                RoleChoice::Server,
                RoleChoice::ScriptedPlayer,
            ] {
                let judged = judge(role, &means).map_err(|refused| {
                    let host = if refused.code.as_str() == "engine.role_needs_host" {
                        refused.to_string()
                    } else {
                        String::new()
                    };
                    (refused.code.as_str(), host)
                });
                let game = matches!(kind, HostKind::Game | HostKind::Editor);
                let wanted = match role {
                    RoleChoice::Server if kind == HostKind::Server => Err("engine.part_refused"),
                    RoleChoice::Server => Err("engine.role_needs_host"),
                    RoleChoice::Solo if game => Ok(()),
                    _ if game => Err("engine.part_refused"),
                    _ => Err("engine.role_needs_host"),
                };
                assert_eq!(
                    judged.as_ref().err().map(|(code, _)| *code),
                    wanted.err(),
                    "{kind:?}, {role:?}"
                );
                // The refusal of the host names the host built to play the role.
                if let Err((_, said)) = &judged
                    && !said.is_empty()
                {
                    let host = if role == RoleChoice::Server {
                        "server"
                    } else {
                        "game"
                    };
                    assert!(said.contains(host), "{kind:?}, {role:?}: {said}");
                }
            }
        }
    }
}
