//! The settings of the preparation of a project for git (`project.vcs.*`, docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/010-core-le-temps-du-film-et-de-la-video-l.md
//! §3.15, §9, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 13, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), with the check of the set: each pattern of
//! git it holds is read by git as written, in `.gitattributes` and in `.gitignore`.

use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{CombinationError, SettingList, SettingSetValue, Settings};

/// The list of patterns `patterns`, as a setting holds it.
pub fn pattern_list(patterns: &[&str]) -> SettingList<String> {
    let owned: Vec<String> = patterns
        .iter()
        .map(|pattern| (*pattern).to_owned())
        .collect();
    SettingList::of(&owned)
}

/// `project.vcs.lfs_patterns`, as a refusal of the check of the set names it.
const LFS_PATTERNS_SETTING: &[&str] = &[VcsSettings::LFS_PATTERNS_NAME];

/// `project.vcs.ignore_patterns`, as a refusal of the check of the set names it.
const IGNORE_PATTERNS_SETTING: &[&str] = &[VcsSettings::IGNORE_PATTERNS_NAME];

/// The form of a heavy pattern, said by its refusals.
const PATTERN_FORM: &str = "each pattern holds on one line, without a control character, and is \
never empty: it is copied into .gitattributes, where a line end would add lines and an empty \
pattern would make the attributes after it a pattern";

/// The form of a path git ignores, said by its refusals: the reason of `.gitignore`.
const IGNORE_PATTERN_FORM: &str = "each path holds on one line, without a control character, and \
is never empty: it is copied into .gitignore, where a line end would add lines and an empty \
line ignores nothing";

/// Whether `pattern` can be written as a pattern of a line: not empty, on one line, without
/// a control character.
fn is_pattern_line(pattern: &str) -> bool {
    !pattern.is_empty() && !pattern.chars().any(char::is_control)
}

/// Fixed (structure): what starts a comment of `.gitattributes` and of `.gitignore`: a heavy
/// pattern that starts with it is written in the quoted form, which git reads as a pattern
/// (`git check-attr`, git 2.54); a path git ignores that starts with it is refused, since
/// `.gitignore` has no quoted form.
pub const GIT_COMMENT_MARK: char = '#';

/// Fixed (structure): what escapes a character in a pattern of git: in a quoted pattern of
/// `.gitattributes`, and in a line of `.gitignore`, the last space among them
/// (`gitattributes(5)`, `gitignore(5)`, git 2.54).
pub const GIT_ESCAPE: char = '\\';

/// Fixed (structure): what ends a pattern of `.gitattributes`, unless the pattern is quoted.
pub const PATTERN_END: char = ' ';

/// What starts a negative pattern, which git ignores in its attributes, quoted or not
/// (`gitattributes(5)`; `git check-attr`, git 2.54).
const NEGATIVE_MARK: char = '!';

/// What starts the definition of a macro of attributes, which git reads so, quoted or not
/// (`gitattributes(5)`; `git check-attr`, git 2.54).
const MACRO_MARK: &str = "[attr]";

/// Why a heavy pattern git would read as something else than a pattern is refused.
const HEAVY_PATTERN_MARKS: &str = "a heavy pattern never starts with ! (a negative pattern, \
which git ignores in its attributes) nor with [attr] (the definition of a macro of \
attributes), even quoted: write \\! or \\[ to mean the character itself";

/// Why a path git ignores that git would read as something else than a pattern is refused:
/// `.gitignore` has no quoted form.
const IGNORE_PATTERN_MARKS: &str = "a path git ignores never starts with # (a comment of \
.gitignore) and never ends with a space (git drops it, and a path of spaces only becomes a \
blank line): write \\# to mean the character itself, and \\ before a last space to keep it";

/// What `.gitignore` drops at the end of a line, unless escaped (`gitignore(5)`, git 2.54):
/// the space that ends a pattern of `.gitattributes`.
const TRAILING_SPACE: char = PATTERN_END;

/// Whether the path git ignores `pattern`, once written, is read by git as written: a
/// pattern of a line that does not start with the mark of a comment and does not end with a
/// space git drops. Git reads the backslashes by pairs: a last space is kept only behind an
/// odd count of them (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, point 41).
fn is_ignore_pattern(pattern: &str) -> bool {
    is_pattern_line(pattern)
        && !pattern.starts_with(GIT_COMMENT_MARK)
        && pattern.strip_suffix(TRAILING_SPACE).is_none_or(|rest| {
            rest.chars()
                .rev()
                .take_while(|character| *character == GIT_ESCAPE)
                .fold(false, |odd, _| !odd)
        })
}

/// Whether the heavy pattern `pattern`, once written, is read by git as a pattern: a pattern
/// of a line that does not start with the mark of a negative pattern or of a macro.
fn is_heavy_pattern(pattern: &str) -> bool {
    is_pattern_line(pattern)
        && !pattern.starts_with(NEGATIVE_MARK)
        && !pattern.starts_with(MACRO_MARK)
}

/// The check of the set (REG-6, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, points 34 (e), 38 (c)
/// and 39 (b)): each pattern of git holds on one line, and is never empty; each is read by
/// git as a pattern.
fn patterns_hold_on_one_line(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match value_as::<VcsSettings>(set) {
        Some(settings) => settings.pattern_fault().map_or(Ok(()), Err),
        None => Ok(()),
    }
}

/// The settings of the preparation for git (`project.vcs.*`), declared here (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md
/// §9, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, point 13); the host that inscribes them takes them with the other sets of
/// [`crate::SETTING_SETS`].
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "project.vcs_settings", version = 1, default)]
#[settings(domain = "project.vcs", group = none, check = patterns_hold_on_one_line)]
pub struct VcsSettings {
    /// Whether `project.create` prepares the project for git, unless the command says
    /// otherwise.
    #[setting(default = true, machine = none,
              origin = "reasoning: decision of the maintainer: a project is ready for a team \
                        from its creation; off for a project that does not use git (DEC-145)",
              sources = "user, session", writer = author)]
    pub prepare: bool,

    /// The program of git: a path, or a name found on the search path.
    #[setting(default = String::from("git"), machine = none,
              origin = "reasoning: the program of the system, found on the search path \
                        (DEC-145)",
              sources = "user, session", writer = author, admin)]
    pub program: String,

    /// The heavy files, kept in Git LFS and lockable: the formats that do not merge line by
    /// line, never a text. A module adds its own (P4).
    #[setting(default = pattern_list(&[
                  // Images.
                  "*.png", "*.jpg", "*.exr", "*.hdr", "*.tga", "*.psd", "*.ktx2", "*.dds",
                  // Sounds.
                  "*.wav", "*.flac", "*.ogg",
                  // Videos.
                  "*.mp4", "*.mov",
                  // Meshes and binary scenes of other tools.
                  "*.fbx", "*.glb", "*.blend", "*.usdc", "*.usdz",
              ]),
              machine = none,
              origin = "reasoning: what does not merge line by line; never a text (DEC-145)",
              sources = "project", writer = author)]
    pub lfs_patterns: SettingList<String>,

    /// The paths git ignores: the local state of each person, under `.t3dd/` (the editor's
    /// state, the schemas written there); the build directory; the temporary files of the
    /// writes that lose nothing. The cooking cache (P4) and the caches of shaders and
    /// pipelines (P2) join it with their work packages.
    #[setting(default = pattern_list(&[".t3dd/", "target/", "*.t3dd-writing"]),
              machine = none,
              origin = "reasoning: what is rebuilt or belongs to one person \
                        (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/015-core-reglages.md)",
              sources = "project", writer = author)]
    pub ignore_patterns: SettingList<String>,
}

impl VcsSettings {
    /// The first fault of a list of patterns, as the check of the set refuses it: a pattern
    /// empty or of more than one line, or a pattern git would not read as written; `None` when
    /// every pattern holds.
    pub fn pattern_fault(&self) -> Option<CombinationError> {
        let fault = |patterns: &SettingList<String>, well_formed: fn(&str) -> bool| {
            !patterns
                .values()
                .iter()
                .all(|pattern| pattern.as_text().is_some_and(well_formed))
        };
        let (settings, reason) = if fault(&self.lfs_patterns, is_pattern_line) {
            (LFS_PATTERNS_SETTING, PATTERN_FORM)
        } else if fault(&self.lfs_patterns, is_heavy_pattern) {
            (LFS_PATTERNS_SETTING, HEAVY_PATTERN_MARKS)
        } else if fault(&self.ignore_patterns, is_pattern_line) {
            (IGNORE_PATTERNS_SETTING, IGNORE_PATTERN_FORM)
        } else if fault(&self.ignore_patterns, is_ignore_pattern) {
            (IGNORE_PATTERNS_SETTING, IGNORE_PATTERN_MARKS)
        } else {
            return None;
        };
        Some(CombinationError { settings, reason })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings of today with the heavy patterns `patterns`.
    fn heavy(patterns: &[&str]) -> VcsSettings {
        VcsSettings {
            lfs_patterns: pattern_list(patterns),
            ..VcsSettings::default()
        }
    }

    /// The settings of today with the paths git ignores `patterns`.
    fn ignored(patterns: &[&str]) -> VcsSettings {
        VcsSettings {
            ignore_patterns: pattern_list(patterns),
            ..VcsSettings::default()
        }
    }

    /// The setting the fault of `settings` names, and its reason; `None` when none.
    fn fault_of(settings: &VcsSettings) -> Option<(&'static [&'static str], &'static str)> {
        settings
            .pattern_fault()
            .map(|fault| (fault.settings, fault.reason))
    }

    #[test]
    fn the_patterns_of_today_hold() {
        assert_eq!(fault_of(&VcsSettings::default()), None);
        // Heavy patterns written in the quoted form, or as they are.
        assert_eq!(
            fault_of(&heavy(&[
                "*.png",
                "my sketch.psd",
                "say \"hi\".wav",
                "\"quoted\".bin",
                "a\\b.bin",
                "\\!important.txt",
                "x\"y.bin",
                "#notes.bin",
            ])),
            None
        );
    }

    #[test]
    fn an_empty_pattern_is_refused_with_the_reason_of_its_file() {
        assert_eq!(
            fault_of(&heavy(&["*.png", ""])),
            Some((&[VcsSettings::LFS_PATTERNS_NAME][..], PATTERN_FORM))
        );
        // An empty path is refused with the reason of .gitignore, not that of the attributes.
        let empty = fault_of(&ignored(&[""]));
        assert_eq!(
            empty,
            Some((
                &[VcsSettings::IGNORE_PATTERNS_NAME][..],
                IGNORE_PATTERN_FORM
            ))
        );
        assert!(empty.is_some_and(|(_, reason)| {
            reason.contains(".gitignore") && !reason.contains("attributes")
        }));
    }

    #[test]
    fn a_heavy_pattern_git_would_not_read_as_a_pattern_is_refused() {
        // A negative pattern and a macro: git reads them so even quoted, they are refused,
        // saying why and how to mean the character itself.
        for (pattern, said) in [("!draft.bin", "negative"), ("[attr]heavy", "macro")] {
            let fault = fault_of(&heavy(&["*.png", pattern]));
            assert_eq!(
                fault,
                Some((&[VcsSettings::LFS_PATTERNS_NAME][..], HEAVY_PATTERN_MARKS)),
                "{pattern}"
            );
            assert!(HEAVY_PATTERN_MARKS.contains(said), "{said}");
        }
        // Escaped, they are patterns of the character itself.
        assert_eq!(fault_of(&heavy(&["\\!draft.bin", "\\[attr]heavy"])), None);
    }

    #[test]
    fn a_path_git_ignores_keeps_its_own_rules() {
        // A negative pattern means something there, and an escaped last space is kept; a
        // comment, a last space git drops and a line of spaces only, which .gitignore cannot
        // quote, are refused. Git reads the backslashes by pairs: behind two, the last space is
        // not escaped; behind three, it is.
        assert_eq!(
            fault_of(&ignored(&["!keep.bin", "\\#notes", "a b\\ ", "a\\\\\\ "])),
            None
        );
        for pattern in ["#notes", "   ", "a b ", "a\\\\ "] {
            assert_eq!(
                fault_of(&ignored(&[pattern])),
                Some((
                    &[VcsSettings::IGNORE_PATTERNS_NAME][..],
                    IGNORE_PATTERN_MARKS
                )),
                "{pattern:?}"
            );
        }
        assert!(IGNORE_PATTERN_MARKS.contains("comment"));
    }

    #[test]
    fn a_pattern_of_more_than_one_line_is_refused_by_the_check_of_the_set() {
        assert!(patterns_hold_on_one_line(&VcsSettings::default()).is_ok());
        for (settings, named, reason) in [
            (
                heavy(&["*.png", "*.rs merge=binary\n*.toml"]),
                VcsSettings::LFS_PATTERNS_NAME,
                PATTERN_FORM,
            ),
            (
                ignored(&["target/\r"]),
                VcsSettings::IGNORE_PATTERNS_NAME,
                IGNORE_PATTERN_FORM,
            ),
        ] {
            let fault = patterns_hold_on_one_line(&settings).err();
            assert_eq!(
                fault.map(|fault| (fault.settings, fault.reason)),
                Some((&[named][..], reason))
            );
        }
    }
}
