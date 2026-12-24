//! The build of the shaders, served by the tool: its commands, `shader_build.*`, run here, in the
//! folder of the project the line names
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/006-surface-de-commande.md`
//! §9).

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use t3dd_engine::ServedBy;
use t3dd_settings::fact_names::{CPU_ALLOWED_UNITS, USER_CACHE_DIR, USER_DATA_DIR};
use t3dd_shader_build::commands::BuildHost;
use t3dd_shader_build::settings::{BuildSettings, SETTING_SETS};
use t3dd_shader_build::signing::SLANGC_VARIABLE;

use crate::entry::{FACT_FLAG_NAME, PROJECT_FLAG, given};

/// Where the build works, as the command line says it, else as the system does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BuildPlace {
    root: PathBuf,
    user_cache: Option<PathBuf>,
    user_data: Option<PathBuf>,
    allowed_units: NonZeroU32,
}

impl BuildPlace {
    /// The place the words of the facade `taken` choose, `here` the current folder of the tool.
    pub(crate) fn read(taken: &[String], here: &Path) -> Self {
        let fact = |name: &str| {
            given(taken, FACT_FLAG_NAME)
                .filter_map(|fact| fact.split_once('='))
                .filter(|(given, _)| *given == name)
                .map(|(_, value)| value)
                .last()
        };
        let folders = t3dd_user_folders::read_user_folders();
        Self {
            root: given(taken, PROJECT_FLAG)
                .last()
                .map_or_else(|| here.to_path_buf(), |folder| here.join(folder)),
            user_cache: fact(USER_CACHE_DIR)
                .map(|folder| here.join(folder))
                .or(folders.cache),
            user_data: fact(USER_DATA_DIR)
                .map(|folder| here.join(folder))
                .or(folders.data),
            allowed_units: fact(CPU_ALLOWED_UNITS)
                .and_then(|units| units.parse().ok())
                .or_else(|| {
                    let units = std::thread::available_parallelism().ok()?;
                    NonZeroU32::try_from(units).ok()
                })
                .unwrap_or(NonZeroU32::MIN),
        }
    }
}

/// Gives the commands of the build their place and their settings, and follows these.
pub(crate) fn serve(served: &ServedBy, place: BuildPlace) {
    let given = BuildHost {
        registry: Arc::downgrade(&served.commands()),
        root: place.root,
        user_cache: place.user_cache,
        user_data: place.user_data,
        search: std::env::var_os("PATH"),
        slangc_variable: std::env::var_os(SLANGC_VARIABLE),
        allowed_units: place.allowed_units,
        settings: BuildSettings::read(|set| served.resolved(set)),
    }
    .serve();
    let followed = SETTING_SETS
        .iter()
        .all(|set| served.follow(set, Box::new(BuildHost::follow)));
    if !(given && followed) {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the build of the shaders is not served whole: its settings are read at the next start"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of the line choose the folder of the project, the folders of the person and the
    /// cores; the last of a word given twice counts. Faults: a build in the folder the tool is
    /// launched from while the line names another; a cache written outside the folder given.
    #[test]
    fn the_line_chooses_the_place_of_the_build() {
        let words = [
            "--project=game",
            "--fact",
            "os.user_cache_dir=/cache",
            "--fact=os.user_data_dir=/data",
            "--fact=cpu.allowed_units=3",
            "--fact=cpu.allowed_units=5",
        ]
        .map(str::to_owned);
        let place = BuildPlace::read(&words, Path::new("/here"));
        assert_eq!(
            place,
            BuildPlace {
                root: PathBuf::from("/here/game"),
                user_cache: Some(PathBuf::from("/cache")),
                user_data: Some(PathBuf::from("/data")),
                allowed_units: NonZeroU32::MIN.saturating_add(4),
            }
        );
        assert_eq!(
            BuildPlace::read(&[], Path::new("/here")).root,
            Path::new("/here")
        );
    }
}
