//! What the tests of the desktop of Linux share: they play its services on the bus of the session, and ask
//! the module by its commands.

use std::error::Error;

use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
use t3dd_module::{Switch, SwitchSense};
use t3dd_platform::WindowHeader;

use crate::hosted::{Hosted, args};

pub(crate) type Done<T> = Result<T, Box<dyn Error + Send + Sync>>;

/// Waits until `held`, which `what` names.
pub(crate) fn until(what: &str, mut held: impl FnMut() -> bool) -> Done<()> {
    if until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut held) {
        eprintln!("{what}");
        Ok(())
    } else {
        Err(what.into())
    }
}

/// Fails with `said` unless it has each of `words`.
pub(crate) fn has(said: &str, words: &[&str]) -> Done<()> {
    for word in words {
        if !said.contains(word) {
            return Err(format!("{word}: {said}").into());
        }
    }
    Ok(())
}

/// The number of the request a command answers in `said`.
pub(crate) fn request_of(said: &str) -> Done<u64> {
    let number = said.split("\"request\":\"").nth(1);
    let number = number.and_then(|rest| rest.split('"').next());
    Ok(number.ok_or("no request")?.parse()?)
}

/// The loop of the windows goes on: another window opens, answers a command, and closes.
pub(crate) fn loop_goes_on(hosted: &mut Hosted) -> Done<()> {
    let other = hosted.window(WindowHeader::System);
    hosted.call("system_ui.buttons.get", &args(other, ""));
    let closed = hosted.client.request_destroy(other);
    closed.map_err(|error| error.to_string())?;
    Ok(())
}

/// Switches the module off, and waits until it is.
pub(crate) fn switched_off(hosted: &mut Hosted) -> Done<()> {
    let switch = Switch {
        sense: SwitchSense::Off { cascade: false },
        admin: true,
        invocation: 0,
    };
    let board = hosted.host.board();
    let _asked = board
        .request(t3dd_system_ui::MODULE_NAME.0, switch)
        .map_err(|error| error.to_string())?;
    hosted.serves_until("the module off", |hosted| {
        t3dd_system_ui::system_ui(&hosted.world).is_none()
    });
    Ok(())
}
