//! What keeps the program at the priority of one a person uses while the link serves
//! (`link.keep_awake`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/013-commandes-reglages.md
//! §9.4). macOS puts a program none of whose windows is in sight to rest (App Nap): its threads fall to the
//! lowest priority, and on a loaded machine a call waits for seconds. An activity said to the system
//! (`NSProcessInfo.beginActivity`) takes the program out of that rest; it does not keep the machine
//! itself awake. The other systems have no such rest for the whole program.

#[cfg(target_os = "macos")]
use system::Activity;

/// The activity said to the system, held by the thread of the link alone.
#[derive(Default)]
pub(crate) struct Awake {
    held: Option<Activity>,
}

impl Awake {
    /// Says an activity to the system when one is `wanted` and none is held, ends it when none is;
    /// nothing otherwise.
    pub(crate) fn follow(&mut self, wanted: bool) {
        if wanted != self.held.is_some() {
            self.held = wanted.then(Activity::begin);
        }
    }
}

/// The activity of macOS.
#[cfg(target_os = "macos")]
mod system {
    use objc2::rc::{Retained, autoreleasepool};
    use objc2::runtime::{NSObjectProtocol, ProtocolObject};
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

    /// Fixed (format): why the program stays awake, as the tools of the system show it.
    const REASON: &str = "a client of the link waits for an answer";

    /// An activity in course. The system ends it as its object goes (`NSProcessInfo.h`: « If the
    /// object is deallocated before the -endActivity: call, the activity will be automatically
    /// ended »), so its drop is its end.
    pub(super) struct Activity {
        pub(super) token: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    }

    impl Activity {
        /// Begins an activity a person asked, during which the machine may still go to sleep.
        pub(super) fn begin() -> Self {
            // The thread of the link has no pool of its own: what the system lends in the call goes here.
            let token = autoreleasepool(|_| {
                NSProcessInfo::processInfo().beginActivityWithOptions_reason(
                    NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
                    &NSString::from_str(REASON),
                )
            });
            Self { token: Some(token) }
        }
    }

    impl Drop for Activity {
        fn drop(&mut self) {
            autoreleasepool(|_| drop(self.token.take()));
        }
    }
}

/// Nothing to say to this system.
#[cfg(not(target_os = "macos"))]
struct Activity;

#[cfg(not(target_os = "macos"))]
impl Activity {
    fn begin() -> Self {
        Self
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use objc2::rc::Weak;

    use super::Awake;

    /// The system is given back what it was told, as the wait ends and as the thread of the link goes
    /// with a wait in course, an error of its loop comprised: the object of the activity is freed, which
    /// ends it. Fault: an activity kept (the program never rests again).
    #[test]
    fn an_activity_ends_with_the_wait_and_with_its_holder() {
        let mut awake = Awake::default();
        for ends_with_its_holder in [false, true] {
            awake.follow(true);
            let told = awake.held.as_ref().and_then(|held| held.token.as_ref());
            let Some(alive) = told.map(Weak::from_retained) else {
                panic!("an activity is said");
            };
            awake.follow(true);
            assert!(
                alive.load().is_some(),
                "the same one while the wait goes on"
            );
            if ends_with_its_holder {
                drop(std::mem::take(&mut awake));
            } else {
                awake.follow(false);
            }
            assert!(alive.load().is_none(), "ended");
        }
    }
}
