//! The commands of the domain `project` whose logic this crate holds (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md
//! §9), each with its class of effect. The `t3dd` tool declares them in its registry, one
//! call of this crate per command (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md, lot L6); this list is what it
//! declares, so that a command is never missing from one side.

/// The class of effect of a command (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md §3.4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CommandClass {
    /// Reads, changes nothing.
    Observe,
    /// Acts without changing the files of the project, or runs a program that writes on
    /// the disk (`cargo`).
    Control,
    /// Writes the files of the project, keeping the copy it replaces.
    Persist,
}

/// A command of the domain `project`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ProjectCommand {
    /// Its name.
    pub name: &'static str,
    /// Its class of effect.
    pub class: CommandClass,
}

/// Every command of the domain `project` whose logic is here, in the order of the table of
/// docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md §9.
pub static COMMANDS: &[ProjectCommand] = &[
    ProjectCommand {
        name: "project.create",
        class: CommandClass::Persist,
    },
    ProjectCommand {
        name: "project.vcs.generate",
        class: CommandClass::Persist,
    },
    ProjectCommand {
        name: "project.vcs.status",
        class: CommandClass::Observe,
    },
    ProjectCommand {
        name: "project.module.list",
        class: CommandClass::Observe,
    },
    ProjectCommand {
        name: "project.module.describe",
        class: CommandClass::Observe,
    },
    ProjectCommand {
        name: "project.module.add",
        class: CommandClass::Persist,
    },
    ProjectCommand {
        name: "project.module.remove",
        class: CommandClass::Persist,
    },
    ProjectCommand {
        name: "project.module.set",
        class: CommandClass::Persist,
    },
    ProjectCommand {
        name: "project.module.suggest",
        class: CommandClass::Control,
    },
    ProjectCommand {
        name: "project.module.generate",
        class: CommandClass::Persist,
    },
    ProjectCommand {
        name: "project.module.check",
        class: CommandClass::Control,
    },
    ProjectCommand {
        name: "project.module.export_catalog",
        class: CommandClass::Persist,
    },
    ProjectCommand {
        name: "project.module.check_presence",
        class: CommandClass::Control,
    },
];

/// The command named `name`.
pub fn command(name: &str) -> Option<&'static ProjectCommand> {
    COMMANDS.iter().find(|command| command.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_names_follow_the_grammar() {
        for (at, command) in COMMANDS.iter().enumerate() {
            let segments: Vec<&str> = command.name.split('.').collect();
            assert_eq!(segments.first(), Some(&"project"), "{}", command.name);
            assert!((2..=4).contains(&segments.len()), "{}", command.name);
            assert!(
                segments.iter().all(|segment| {
                    segment.starts_with(|first: char| first.is_ascii_lowercase())
                        && segment.chars().all(|letter| {
                            letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_'
                        })
                }),
                "{}",
                command.name
            );
            assert!(
                COMMANDS[..at]
                    .iter()
                    .all(|earlier| earlier.name != command.name),
                "{} twice",
                command.name
            );
        }
        assert_eq!(
            command("project.module.add").map(|found| found.class),
            Some(CommandClass::Persist)
        );
        assert_eq!(
            command("project.module.check").map(|found| found.class),
            Some(CommandClass::Control)
        );
        assert!(command("project.module.enable").is_none());
    }
}
