//! The command line of the preview: every value it runs with has a default here, and each one can
//! be changed by an argument (the preview does not go through the registry of settings).

use std::ffi::OsString;
use std::path::PathBuf;

use crate::card::Pattern;

/// Default: the width of the window at its opening, in points (logical pixels): room for the
/// list, the view and the fiche side by side.
const DEFAULT_WIDTH_POINTS: f64 = 1440.0;

/// Default: the height of the window at its opening, in points (logical pixels).
const DEFAULT_HEIGHT_POINTS: f64 = 900.0;

/// Default: the entities of the world at the opening.
const DEFAULT_ENTITIES: u64 = 400;

/// The most entities `--entities` takes: a world beyond would not fit the memory of a machine.
const MAX_ENTITIES_ARGUMENT: f64 = 100_000_000.0;

/// The help the preview prints for `--help`.
const USAGE: &str = "\
p2-apercu: a window that shows the world of the engine in 3D, drawn on the processor (the engine
has no renderer yet) and presented through Metal.

Usage: p2-apercu [options]

Options:
  --seconds <n>      close by itself after n seconds (exit code 0)
  --snapshot <path>  at the end, write the last image composed to <path> (BMP)
  --width <points>   width of the window at its opening, in points (default 1440)
  --height <points>  height of the window at its opening, in points (default 900)
  --pattern <name>   at the opening: space (default, the 3D view), card or field
  --entities <n>     the entities of the world at the opening (default 400; keys + and - change
                     them by ten times)
  --self-test        resize, minimize, hide the window by itself, click the buttons, choose an
                     entity by the list and by the view, check every image, then close (exit
                     code 0 if every check passed); the mouse and keys of a person are ignored
                     meanwhile
  --help             print this help

The window is laid out as an editor: a bar of tools at the top (pause, new entity, delete, undo,
redo, camera back, show or hide each column), the list of the entities on the left (the wheel
scrolls it, a click chooses), the 3D view in the middle, the fiche of the entity chosen and a panel
of commands on the right, the band of the last command and a status bar at the bottom.

In the 3D view, a click chooses the entity under the mouse; drag (or A, D, W, S) to turn the camera,
the wheel (or Z, X) brings it closer or farther, C puts it back. N makes an entity, Delete removes
the one chosen, Cmd+Z undoes, Cmd+Shift+Z redoes, L hides or shows the list, H the right column.
Escape or Cmd+Q closes, Space changes the pattern (the 3D view, the test card, a field of colors),
+ and - change the entities, P pauses the world. The band says the last command and its answer.";

/// What the preview runs with.
#[derive(Debug, Clone)]
pub(crate) struct Options {
    /// Close by itself after that many seconds, if given.
    pub(crate) seconds: Option<f64>,
    /// Where to write the last image composed, at the end, if given.
    pub(crate) snapshot: Option<PathBuf>,
    /// The width of the window at its opening, in points.
    pub(crate) width_points: f64,
    /// The height of the window at its opening, in points.
    pub(crate) height_points: f64,
    /// The pattern shown at the opening.
    pub(crate) pattern: Pattern,
    /// Whether to run the self-test.
    pub(crate) self_test: bool,
    /// The entities of the world at the opening.
    pub(crate) entities: u64,
}

/// What the command line asks.
#[derive(Debug)]
pub(crate) enum Parsed {
    /// Run with these options.
    Run(Options),
    /// Print the help and stop.
    Help,
}

/// The help text.
pub(crate) fn usage() -> &'static str {
    USAGE
}

/// Reads the arguments (the program's name already taken off).
pub(crate) fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Parsed, String> {
    let mut options = Options {
        seconds: None,
        snapshot: None,
        width_points: DEFAULT_WIDTH_POINTS,
        height_points: DEFAULT_HEIGHT_POINTS,
        pattern: Pattern::Space,
        self_test: false,
        entities: DEFAULT_ENTITIES,
    };
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        let name = argument.to_string_lossy().into_owned();
        match name.as_str() {
            "--help" | "-h" => return Ok(Parsed::Help),
            "--self-test" => options.self_test = true,
            "--entities" => {
                let value = positive(&name, arguments.next())?;
                if value.fract() != 0.0 || value > MAX_ENTITIES_ARGUMENT {
                    return Err(format!(
                        "{name} needs a whole number up to {MAX_ENTITIES_ARGUMENT}"
                    ));
                }
                options.entities = value as u64;
            }
            "--seconds" => options.seconds = Some(positive(&name, arguments.next())?),
            "--width" => options.width_points = positive(&name, arguments.next())?,
            "--height" => options.height_points = positive(&name, arguments.next())?,
            "--pattern" => {
                let value = arguments.next().unwrap_or_default();
                options.pattern = match value.to_string_lossy().as_ref() {
                    "space" => Pattern::Space,
                    "card" => Pattern::Card,
                    "field" => Pattern::Field,
                    other => return Err(format!("{name} is space, card or field, not {other:?}")),
                };
            }
            "--snapshot" => {
                let path = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a path"))?;
                options.snapshot = Some(PathBuf::from(path));
            }
            _ => return Err(format!("unknown argument: {name} (see --help)")),
        }
    }
    Ok(Parsed::Run(options))
}

/// The value of `name`: a finite number above zero.
fn positive(name: &str, value: Option<OsString>) -> Result<f64, String> {
    let value = value.ok_or_else(|| format!("{name} needs a number"))?;
    let text = value.to_string_lossy();
    match text.parse::<f64>() {
        Ok(number) if number.is_finite() && number > 0.0 => Ok(number),
        _ => Err(format!("{name} needs a number above zero, not {text}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<OsString> {
        line.split_whitespace().map(OsString::from).collect()
    }

    #[test]
    fn defaults_and_values_are_read() {
        let Ok(Parsed::Run(options)) = parse(words("")) else {
            panic!("no argument runs with the defaults");
        };
        assert_eq!(options.seconds, None);
        assert_eq!(options.width_points, DEFAULT_WIDTH_POINTS);
        assert_eq!(
            options.pattern,
            Pattern::Space,
            "the 3D view at the opening"
        );
        let Ok(Parsed::Run(options)) = parse(words("--seconds 5 --snapshot out.bmp --width 640"))
        else {
            panic!("the arguments are read");
        };
        assert_eq!(options.seconds, Some(5.0));
        assert_eq!(options.snapshot, Some(PathBuf::from("out.bmp")));
        assert_eq!(options.width_points, 640.0);
        let Ok(Parsed::Run(options)) = parse(words("--pattern field")) else {
            panic!("a pattern is read");
        };
        assert_eq!(options.pattern, Pattern::Field);
        let Ok(Parsed::Run(options)) = parse(words("--pattern space")) else {
            panic!("the view in space is read");
        };
        assert_eq!(options.pattern, Pattern::Space);
        assert!(parse(words("--pattern stripes")).is_err());
        let Ok(Parsed::Run(options)) = parse(words("--self-test")) else {
            panic!("the self-test is read");
        };
        assert!(options.self_test);
        assert_eq!(options.entities, DEFAULT_ENTITIES);
        let Ok(Parsed::Run(options)) = parse(words("--entities 40000")) else {
            panic!("the entities are read");
        };
        assert_eq!(options.entities, 40_000);
        assert!(parse(words("--entities 1.5")).is_err());
    }

    #[test]
    fn wrong_arguments_are_refused() {
        assert!(parse(words("--seconds")).is_err());
        assert!(parse(words("--seconds -1")).is_err());
        assert!(parse(words("--seconds nan")).is_err());
        assert!(parse(words("--frobnicate")).is_err());
        assert!(matches!(parse(words("--help")), Ok(Parsed::Help)));
    }
}
