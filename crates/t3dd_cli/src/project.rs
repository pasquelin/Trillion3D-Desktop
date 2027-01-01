//! `project.create`, served by the tool without an editor (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md
//! §9): the folder of a new project, that the editor and the tool open. The editor makes the same
//! one (`editor.project.create`), then opens it; both by [`t3dd_project_settings::NewProject`].

use t3dd_base::sync::MutexThroughPoison;
use t3dd_command::{CommandError, command_args, command_result};
use t3dd_project_settings::{NewProject, StartScene};

use crate::commands::CONTEXT;
use crate::settings::PATH_BYTES_MOST;

/// The arguments of `project.create`.
#[command_args]
#[reflect(name = "project.create_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CreateArgs {
    /// The name of the project, that of its folder.
    #[reflect(length(1..=PATH_BYTES_MOST))]
    pub name: String,
    /// The folder that is to hold it, which exists; empty, or not absolute: from the current folder
    /// of the tool.
    #[reflect(length(0..=PATH_BYTES_MOST))]
    pub folder: String,
    /// What it starts from: `empty`, a scene without an object; no name: that one.
    #[reflect(length(0..=PATH_BYTES_MOST))]
    pub template: String,
}

/// The project made.
#[command_result]
#[reflect(name = "project.created", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Created {
    /// Its folder: what `--project` takes.
    #[reflect(trusted)]
    pub folder: String,
}

/// The project `args` asks for, checked without reading its folders.
fn asked(args: &CreateArgs) -> Result<NewProject, CommandError> {
    let start = StartScene::named(&args.template).ok_or_else(|| {
        CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!(
                "{template} is no template of a project: empty is one",
                template = args.template.clone()
            ),
        )
    })?;
    let folder = std::path::absolute(if args.folder.is_empty() {
        "."
    } else {
        &args.folder
    })
    .map_err(|error| {
        CommandError::new(
            t3dd_project_settings::codes::IO_FAILED,
            t3dd_base::message!("the folder cannot be read: {why}", why = error.to_string()),
        )
    })?;
    NewProject::new(&args.name, folder, start).map_err(|refused| CommandError(refused.error()))
}

/// The commands of a project the tool serves.
#[t3dd_command::command_set]
pub(crate) mod project_commands {
    use t3dd_command::{CommandError, ObserveCtx, PersistCtx, Plan};
    use t3dd_project_settings::codes;

    use super::{CONTEXT, CreateArgs, Created, MutexThroughPoison, asked};

    /// Make a new project in a folder of its name, that the editor and the tool open.
    ///
    /// It holds a folder for each kind of document, an empty scene the project opens with, its
    /// settings, and its files for git as `project.vcs.*` says (`project.vcs.prepare` off: none; git
    /// itself is not run). Its modules are those the engine turns on by default. Made whole or not at
    /// all; a folder that holds something is refused (`project.already_exists`), never written.
    /// The editor makes and opens one at once by `editor.project.create`.
    #[command(
        name = "project.create",
        effect = persist,
        scope = global,
        errors(codes::NAME_INVALID, codes::ALREADY_EXISTS, codes::NO_FOLDER, codes::PATH_TOO_LONG,
               codes::DISK_FULL, codes::NOT_WRITABLE, codes::IO_FAILED),
        example(args = r#"{"name": "Castle", "folder": "/games", "template": "empty"}"#),
    )]
    pub(crate) fn project_create(
        args: &CreateArgs,
        _ctx: &mut PersistCtx<'_>,
    ) -> Result<Created, CommandError> {
        let project = asked(args)?;
        let git = CONTEXT
            .get()
            .map(|context| context.vcs.locked().clone())
            .unwrap_or_default();
        let folder = project
            .create(git.prepare.then_some(&git))
            .map_err(|refused| CommandError(refused.error()))?;
        Ok(Created {
            folder: folder.to_string_lossy().into_owned(),
        })
    }

    /// What `project.create` would make.
    #[plan]
    fn project_create_plan(args: &CreateArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let folder = asked(args)?.folder().to_string_lossy().into_owned();
        Ok(Plan {
            summary: format!("make the project {folder}"),
            changes: vec![folder],
            ..Plan::default()
        })
    }
}

/// The public name of the command, written in clear here alone besides its declaration.
#[cfg(test)]
mod declared_names {
    #[test]
    fn the_names_of_the_set_are_pinned() {
        t3dd_command::test_support::assert_names_pinned(
            &super::project_commands::SET,
            &["project.create"],
        );
    }

    /// It writes on the disk: a program given only the control of a session is refused it, and a list
    /// of the classes to confirm that holds the writings holds it. Fault posed: the class `control` →
    /// a folder made by a program that no one let write.
    #[test]
    fn a_creation_is_of_the_class_of_what_writes() {
        use t3dd_command::{Effect, TypedCommand};
        let made = super::project_commands::ProjectCreateCommand::DECL;
        assert_eq!(made.effect(), Effect::Persist);
    }
}
