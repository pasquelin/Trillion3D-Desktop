//! The notifications of macOS (F40;
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`).
//!
//! The centre of notifications ends a program that does not run from a bundle, by an exception no
//! caller can take back. [`NotificationCenter::install`] is the one way to it, and it reads the bundle
//! first ([`application_bundle`]): no value of that type exists in a bare program, so no call of the
//! centre can be written there.
//!
//! The messages are safe methods of `objc2-user-notifications`. What is not: the class that receives
//! the click of a person (P216 to P218), the two names of the system it compares (P219), and the
//! settings the system hands by a pointer (P220).

use core::cell::RefCell;
use core::ptr::NonNull;

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, define_class, msg_send};
use objc2_foundation::{NSArray, NSBundle, NSError, NSObjectProtocol, NSSet, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationAction, UNNotificationActionOptions, UNNotificationCategory,
    UNNotificationCategoryOptions, UNNotificationDefaultActionIdentifier,
    UNNotificationDismissActionIdentifier, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNNotificationSettings, UNNotificationSound,
    UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

/// Fixed (format): the end of the name of the folder of an application, as macOS writes it.
const BUNDLE_EXTENSION: &str = ".app";
/// Fixed (format): the name of the category of a notification without a button.
const PLAIN_CATEGORY: &str = "t3dd.plain";
/// Fixed (format): the name of the one button a notification may have.
const ACTION: &str = "t3dd.action";

/// What a person did with a notification.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotificationPress {
    /// Its body: the person comes to the program.
    Body,
    /// Its button.
    Action,
    /// The person closed it.
    Dismissed,
}

/// What the person said of the notifications of this program.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotificationPermission {
    /// The system never asked.
    NotAsked,
    /// Allowed.
    Granted,
    /// Refused.
    Denied,
}

/// How a notification shows while the program is in front.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotificationInFront {
    /// Whether it shows on the screen; else it goes in silence to the list of the centre.
    pub banner: bool,
    /// Whether it plays its sound as it shows.
    pub sound: bool,
}

/// What a notification says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotificationWords<'a> {
    /// What happened.
    pub title: &'a str,
    /// The rest; may be empty.
    pub body: &'a str,
    /// The words of its button; none without one.
    pub action: Option<&'a str>,
    /// Whether it plays the sound of the system.
    pub sound: bool,
}

/// What receives the acts of a person: the name of the notification, then the act. Called on the thread
/// the system chooses.
pub type NotificationPressed = Box<dyn Fn(&str, NotificationPress) + Send + Sync>;

/// What says how a notification shows while the program is in front, read as one comes.
pub type NotificationInFrontRule = Box<dyn Fn() -> NotificationInFront + Send + Sync>;

/// What receives a yes or a no of the system, on the thread it chooses.
pub type NotificationAnswered = Box<dyn Fn(bool) + Send + Sync>;

/// The identifier of the application bundle the program runs from; none for a bare program.
///
/// A bare program may carry an identifier in its own section of facts: the folder is read too.
pub fn application_bundle() -> Option<String> {
    let bundle = NSBundle::mainBundle();
    let identifier = bundle.bundleIdentifier().map(|said| said.to_string());
    bundle_of(identifier, &bundle.bundlePath().to_string())
}

/// `identifier`, when the folder `path` is one of an application; else none.
fn bundle_of(identifier: Option<String>, path: &str) -> Option<String> {
    identifier.filter(|said| !said.is_empty() && path.ends_with(BUNDLE_EXTENSION))
}

/// What the class that receives the clicks holds: `Send` and `Sync` values alone (P218).
struct DelegateIvars {
    pressed: NotificationPressed,
    in_front: NotificationInFrontRule,
}

define_class!(
    // SAFETY: P216 — the superclass is `NSObject`, which asks nothing of a subclass; no method of it is
    // overridden, and the class has no `Drop`. Its one constructor (`NotificationDelegate::made`) sets
    // the ivars, then calls `init` of `NSObject` once. Its name is the default of the macro, unique in
    // the process.
    #[unsafe(super(NSObject))]
    #[ivars = DelegateIvars]
    struct NotificationDelegate;

    // SAFETY: P217 — `NSObjectProtocol` is realized by `NSObject`; nothing of it is overridden.
    unsafe impl NSObjectProtocol for NotificationDelegate {}

    // SAFETY: P217 — every method of the protocol is optional; the two realized below have the
    // signatures of the trait of `objc2-user-notifications` 0.3.2, made from the headers of Apple.
    unsafe impl UNUserNotificationCenterDelegate for NotificationDelegate {
        // SAFETY: P218 — the signature of the trait: two objects and a block, nothing given back. The
        // body reads `Sync` ivars alone, on whatever thread the system calls it, keeps nothing it
        // receives, and calls the block once.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            completion: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            completion.call((presentation((self.ivars().in_front)()),));
        }

        // SAFETY: P218 — as above: the signature of the trait, `Sync` ivars alone, nothing kept, the
        // block called once.
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            completion: &DynBlock<dyn Fn()>,
        ) {
            if let Some(press) = press_of(&response.actionIdentifier()) {
                let name = response.notification().request().identifier().to_string();
                (self.ivars().pressed)(&name, press);
            }
            completion.call(());
        }
    }
);

impl NotificationDelegate {
    fn made(ivars: DelegateIvars) -> Retained<Self> {
        let this = Self::alloc().set_ivars(ivars);
        // SAFETY: P216 — `init` of `NSObject`, called once on an object just allocated, its ivars set
        // before.
        unsafe { msg_send![super(this), init] }
    }
}

/// How the system shows a notification that comes while the program is in front: always in the list of
/// the centre, for one shown nowhere would be lost without a word.
fn presentation(rule: NotificationInFront) -> UNNotificationPresentationOptions {
    let mut options = UNNotificationPresentationOptions::List;
    if rule.banner {
        options |= UNNotificationPresentationOptions::Banner;
        if rule.sound {
            options |= UNNotificationPresentationOptions::Sound;
        }
    }
    options
}

/// The act `identifier` names; none for one this program never declared.
fn press_of(identifier: &NSString) -> Option<NotificationPress> {
    // SAFETY: P219 — a constant string of the framework this crate links, set by the loader before any
    // code of the program runs, never written after.
    let body = unsafe { UNNotificationDefaultActionIdentifier };
    // SAFETY: P219 — as above.
    let dismissed = unsafe { UNNotificationDismissActionIdentifier };
    if identifier == body {
        Some(NotificationPress::Body)
    } else if identifier == dismissed {
        Some(NotificationPress::Dismissed)
    } else {
        (identifier.to_string() == ACTION).then_some(NotificationPress::Action)
    }
}

/// What `status` says of the notifications.
fn permission_of(status: UNAuthorizationStatus) -> NotificationPermission {
    match status {
        UNAuthorizationStatus::NotDetermined => NotificationPermission::NotAsked,
        UNAuthorizationStatus::Denied => NotificationPermission::Denied,
        _ => NotificationPermission::Granted,
    }
}

/// The category named `name`, which tells when a person closes the notification, with the button `action`.
fn category(name: &str, action: Option<&str>) -> Retained<UNNotificationCategory> {
    let button = action.map(|words| {
        UNNotificationAction::actionWithIdentifier_title_options(
            &NSString::from_str(ACTION),
            &NSString::from_str(words),
            UNNotificationActionOptions::Foreground,
        )
    });
    UNNotificationCategory::categoryWithIdentifier_actions_intentIdentifiers_options(
        &NSString::from_str(name),
        &NSArray::from_retained_slice(button.as_slice()),
        &NSArray::new(),
        UNNotificationCategoryOptions::CustomDismissAction,
    )
}

/// The centre of notifications of a program that runs from a bundle, with what receives the clicks: held
/// as long as this value, taken off the centre before it goes. On the main thread.
#[derive(Debug)]
pub struct NotificationCenter {
    center: Retained<UNUserNotificationCenter>,
    /// The centre holds it weakly.
    delegate: Retained<NotificationDelegate>,
    /// The categories of the notifications that have a button, by their names.
    buttons: RefCell<Vec<(String, Retained<UNNotificationCategory>)>>,
    /// Kept to the main thread: a category is written, then read by the notification that follows.
    _main: MainThreadMarker,
}

impl core::fmt::Debug for NotificationDelegate {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("NotificationDelegate")
    }
}

impl NotificationCenter {
    /// The centre of this program, `pressed` told of each act of a person; none for a bare program, the
    /// centre then never called. Shows nothing, asks nothing of the person.
    pub fn install(
        main: MainThreadMarker,
        pressed: NotificationPressed,
        in_front: NotificationInFrontRule,
    ) -> Option<Self> {
        application_bundle()?;
        let center = UNUserNotificationCenter::currentNotificationCenter();
        let delegate = NotificationDelegate::made(DelegateIvars { pressed, in_front });
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        let made = Self {
            center,
            delegate,
            buttons: RefCell::new(Vec::new()),
            _main: main,
        };
        made.declare_categories();
        Some(made)
    }

    /// Reads what the person said, asking them nothing; `told` receives it.
    pub fn read_permission(&self, told: Box<dyn Fn(NotificationPermission) + Send + Sync>) {
        let told = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
            // SAFETY: P220 — the system hands its settings, not null by the headers of Apple, alive for
            // the length of the block; the borrow ends in it.
            let settings = unsafe { settings.as_ref() };
            told(permission_of(settings.authorizationStatus()));
        });
        self.center
            .getNotificationSettingsWithCompletionHandler(&told);
    }

    /// Asks the person to allow the notifications. The system asks them once; after that, it answers by
    /// what they said. The sound is always in the question, for they are not asked again when a program
    /// turns it on later; a notification plays one by its own words alone.
    pub fn ask_permission(&self, told: NotificationAnswered) {
        let options = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound;
        let told = RcBlock::new(move |granted: Bool, _error: *mut NSError| told(granted.as_bool()));
        self.center
            .requestAuthorizationWithOptions_completionHandler(options, &told);
    }

    /// Hands the notification `name` to the system, to show at once; `told` receives whether it took it.
    pub fn post(&self, name: &str, words: &NotificationWords<'_>, told: NotificationAnswered) {
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(words.title));
        content.setBody(&NSString::from_str(words.body));
        if words.sound {
            content.setSound(Some(&UNNotificationSound::defaultSound()));
        }
        let of = if words.action.is_some() {
            let made = category(name, words.action);
            self.buttons.borrow_mut().push((name.to_owned(), made));
            self.declare_categories();
            name
        } else {
            PLAIN_CATEGORY
        };
        content.setCategoryIdentifier(&NSString::from_str(of));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(name),
            &content,
            None,
        );
        let told = RcBlock::new(move |error: *mut NSError| told(error.is_null()));
        self.center
            .addNotificationRequest_withCompletionHandler(&request, Some(&told));
    }

    /// Takes the notification `name` away, shown or not yet.
    pub fn withdraw(&self, name: &str) {
        let names = NSArray::from_retained_slice(&[NSString::from_str(name)]);
        self.center
            .removePendingNotificationRequestsWithIdentifiers(&names);
        self.center
            .removeDeliveredNotificationsWithIdentifiers(&names);
        let before = self.buttons.borrow().len();
        self.buttons.borrow_mut().retain(|(of, _)| of != name);
        if self.buttons.borrow().len() != before {
            self.declare_categories();
        }
    }

    /// Declares every category in use: the system forgets those not named again.
    fn declare_categories(&self) {
        let mut categories = vec![category(PLAIN_CATEGORY, None)];
        categories.extend(self.buttons.borrow().iter().map(|(_, made)| made.clone()));
        self.center
            .setNotificationCategories(&NSSet::from_retained_slice(&categories));
    }
}

impl Drop for NotificationCenter {
    fn drop(&mut self) {
        let ours: &ProtocolObject<dyn UNUserNotificationCenterDelegate> =
            ProtocolObject::from_ref(&*self.delegate);
        if self
            .center
            .delegate()
            .is_some_and(|held| core::ptr::eq(&raw const *held, core::ptr::from_ref(ours)))
        {
            self.center.setDelegate(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// The tests run from no bundle, and are read so. The centre is not called here: it would end the
    /// process.
    #[test]
    fn a_bare_program_is_in_no_bundle() {
        assert_eq!(application_bundle(), None);
    }

    /// The editor carries its identifier in its program: outside of its bundle, the folder alone tells.
    #[test]
    fn an_identifier_without_the_folder_of_an_application_is_no_bundle() {
        let read = |identifier: &str, path| bundle_of(Some(identifier.to_owned()), path);
        assert_eq!(read("a.b", "/one/target/debug"), None);
        assert_eq!(read("", "/one/Editor.app"), None);
        assert_eq!(bundle_of(None, "/one/Editor.app"), None);
        assert_eq!(read("a.b", "/one/Editor.app").as_deref(), Some("a.b"));
    }

    #[test]
    fn the_acts_of_a_person_are_told_apart() {
        // SAFETY: P219 — a constant string of the framework, never written.
        let body = unsafe { UNNotificationDefaultActionIdentifier };
        // SAFETY: P219 — as above.
        let dismissed = unsafe { UNNotificationDismissActionIdentifier };
        for (identifier, wanted) in [
            (body, Some(NotificationPress::Body)),
            (dismissed, Some(NotificationPress::Dismissed)),
            (
                &*NSString::from_str(ACTION),
                Some(NotificationPress::Action),
            ),
            (&*NSString::from_str("of another program"), None),
        ] {
            assert_eq!(press_of(identifier), wanted);
        }
    }

    #[test]
    fn a_status_of_the_system_gives_what_the_person_said() {
        use NotificationPermission::{Denied, Granted, NotAsked};
        for (status, wanted) in [
            (UNAuthorizationStatus::NotDetermined, NotAsked),
            (UNAuthorizationStatus::Denied, Denied),
            (UNAuthorizationStatus::Authorized, Granted),
            (UNAuthorizationStatus::Provisional, Granted),
        ] {
            assert_eq!(permission_of(status), wanted);
        }
    }

    /// The class answers the system as its rule says, and the category declares its button.
    #[test]
    fn a_notification_in_front_follows_its_rule() {
        type Options = UNNotificationPresentationOptions;
        let rule = |banner, sound| presentation(NotificationInFront { banner, sound });
        assert_eq!(rule(false, true), Options::List);
        assert_eq!(rule(true, false), Options::Banner | Options::List);
        assert_eq!(
            rule(true, true),
            Options::Banner | Options::List | Options::Sound
        );
        let made = category("one", Some("Open"));
        assert_eq!(made.actions().len(), 1);
        assert_eq!(
            made.options(),
            UNNotificationCategoryOptions::CustomDismissAction
        );
        assert_eq!(category("two", None).actions().len(), 0);
    }

    /// The class the system calls is made and holds what it tells, without the centre.
    #[test]
    fn the_delegate_holds_what_it_tells() {
        let told = Arc::new(Mutex::new(0));
        let count = Arc::clone(&told);
        let delegate = NotificationDelegate::made(DelegateIvars {
            pressed: Box::new(move |_, _| {
                if let Ok(mut count) = count.lock() {
                    *count += 1;
                }
            }),
            in_front: Box::new(|| NotificationInFront {
                banner: true,
                sound: false,
            }),
        });
        (delegate.ivars().pressed)("one", NotificationPress::Body);
        assert_eq!(told.lock().map(|count| *count).ok(), Some(1));
        drop(delegate);
        assert_eq!(Arc::strong_count(&told), 1);
    }
}
