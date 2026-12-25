//! What the desktop chose for its windows, where the interface draws their buttons
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`):
//! the buttons and their sides, the double click and the second click on a header, light or dark. One
//! thread writes it, the main thread and the commands read it: nothing waits on another.

use core::sync::atomic::{Ordering, fence};
use core::task::Waker;
use std::sync::Arc;

use arc_swap::{ArcSwap, ArcSwapOption};
#[cfg(any(target_os = "linux", test))]
use t3dd_math::PAIR_PARTS;
use t3dd_platform::ButtonLayout;

use crate::settings::{HeaderDoubleClick, HeaderSecondClick, Values};

/// Where the choices of the desktop come from.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum DesktopSource {
    /// Not asked: no window whose buttons are drawn here opened yet.
    #[default]
    NotAsked,
    /// The desktop answers, and says each change.
    Followed,
    /// The desktop does not answer: why, in its words. The fallbacks of the settings hold.
    Refused(String),
}

impl DesktopSource {
    /// Fixed (format): its name in a command.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::NotAsked => "not_asked",
            Self::Followed => "followed",
            Self::Refused(_) => "refused",
        }
    }
}

/// What the desktop chose; `None` for what it does not say.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DesktopChoices {
    /// Where the rest comes from.
    pub source: DesktopSource,
    /// The buttons, by the key every desktop shares.
    pub placement: Option<ButtonLayout>,
    /// The buttons, by the older key of one family of desktops: read where the first is absent.
    pub older_layout: Option<ButtonLayout>,
    /// What a double click on a header does.
    pub double_click: Option<HeaderDoubleClick>,
    /// What the second button on a header does.
    pub second_click: Option<HeaderSecondClick>,
    /// Whether the person prefers a dark interface.
    pub dark: Option<bool>,
}

impl DesktopChoices {
    /// The buttons the desktop says.
    pub fn layout(&self) -> Option<ButtonLayout> {
        self.placement.or(self.older_layout)
    }

    /// The buttons of a window: the setting of the person, else the desktop, else the fallback.
    pub(crate) fn layout_used(&self, values: &Values) -> ButtonLayout {
        let chosen = values.buttons.layout.trim();
        if !chosen.is_empty() {
            return ButtonLayout::of_text(chosen);
        }
        self.layout()
            .unwrap_or_else(|| ButtonLayout::of_text(&values.buttons.fallback_layout))
    }

    /// What a double click on a header does: the setting, else the desktop, else it maximises.
    pub(crate) fn double_click_used(&self, values: &Values) -> HeaderDoubleClick {
        match values.header.double_click {
            HeaderDoubleClick::System => self.double_click.unwrap_or(HeaderDoubleClick::Maximize),
            chosen => chosen,
        }
    }

    /// What the second button on a header does: the setting, else the desktop, else the menu.
    pub(crate) fn second_click_used(&self, values: &Values) -> HeaderSecondClick {
        match values.header.second_click {
            HeaderSecondClick::System => self.second_click.unwrap_or(HeaderSecondClick::WindowMenu),
            chosen => chosen,
        }
    }
}

/// What the threads share of the desktop.
#[derive(Debug, Default)]
pub(crate) struct DesktopShared {
    choices: ArcSwap<DesktopChoices>,
    /// What wakes the thread that follows the desktop.
    follower: ArcSwapOption<Waker>,
}

impl DesktopShared {
    /// What the desktop chose, as last read.
    pub(crate) fn choices(&self) -> Arc<DesktopChoices> {
        self.choices.load_full()
    }

    /// Wakes the thread that follows the desktop, which then reads what was written before this call.
    pub(crate) fn wake_follower(&self) {
        fence(Ordering::SeqCst);
        if let Some(waker) = self.follower.swap(None) {
            waker.wake_by_ref();
        }
    }
}

/// What the thread that follows the desktop writes.
#[cfg(any(target_os = "linux", test))]
impl DesktopShared {
    /// Writes what the desktop chose.
    pub(crate) fn say(&self, choices: DesktopChoices) {
        self.choices.store(Arc::new(choices));
    }

    /// `waker` wakes the thread from now on: what it waits for is read after this call.
    #[cfg(target_os = "linux")]
    pub(crate) fn follower_waits(&self, waker: &Waker) {
        self.follower.store(Some(Arc::new(waker.clone())));
        fence(Ordering::SeqCst);
    }
}

/// A value of the desktop, out of the format it travels in.
#[cfg(any(target_os = "linux", test))]
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum DesktopValue {
    /// A text.
    Text(String),
    /// A number.
    Number(u32),
    /// The names of the two ends of a header.
    Ends(Vec<String>, Vec<String>),
}

/// A choice of the desktop that is followed.
#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DesktopKey {
    /// The buttons and their ends, in names.
    Placement,
    /// The same, in one text.
    OlderLayout,
    /// The double click on a header.
    DoubleClick,
    /// The second button on a header.
    SecondClick,
    /// Light or dark.
    Scheme,
}

#[cfg(any(target_os = "linux", test))]
impl DesktopKey {
    /// Every one.
    pub(crate) const ALL: &[Self] = &[
        Self::Placement,
        Self::OlderLayout,
        Self::DoubleClick,
        Self::SecondClick,
        Self::Scheme,
    ];

    /// Fixed (format): the group and the name the desktop knows it by.
    pub(crate) const fn names(self) -> [&'static str; PAIR_PARTS] {
        const SHARED: &str = "org.freedesktop.appearance";
        const HEADERS: &str = "org.gnome.desktop.wm.preferences";
        match self {
            Self::Placement => [SHARED, "button-placement"],
            Self::OlderLayout => [HEADERS, "button-layout"],
            Self::DoubleClick => [HEADERS, "action-double-click-titlebar"],
            Self::SecondClick => [HEADERS, "action-right-click-titlebar"],
            Self::Scheme => [SHARED, "color-scheme"],
        }
    }

    /// The one of these names; none for a choice not followed.
    pub(crate) fn of_names(group: &str, name: &str) -> Option<Self> {
        let mut keys = Self::ALL.iter().copied();
        keys.find(|key| key.names() == [group, name])
    }
}

/// What the actions of a header are called by the desktops that say them.
#[cfg(any(target_os = "linux", test))]
mod actions {
    /// Fixed (format): how the names that maximise start: along one side alone counts as whole.
    pub(super) const MAXIMIZE: &str = "toggle-maximize";
    /// Fixed (format): the window put away.
    pub(super) const MINIMIZE: &str = "minimize";
    /// Fixed (format): the menu of the window.
    pub(super) const MENU: &str = "menu";
}

#[cfg(any(target_os = "linux", test))]
impl DesktopChoices {
    /// Takes `value` for `key`; none, or a value of another form, and the desktop does not say it.
    pub(crate) fn take(&mut self, key: DesktopKey, value: Option<&DesktopValue>) {
        let text = match value {
            Some(DesktopValue::Text(text)) => Some(text.as_str()),
            _ => None,
        };
        match key {
            DesktopKey::Placement => {
                self.placement = match value {
                    Some(DesktopValue::Ends(left, right)) => {
                        let [left, right] = [left, right]
                            .map(|end| end.iter().map(String::as_str).collect::<Vec<_>>());
                        Some(ButtonLayout::of_names(&left, &right))
                    }
                    _ => None,
                };
            }
            DesktopKey::OlderLayout => self.older_layout = text.map(ButtonLayout::of_text),
            DesktopKey::DoubleClick => {
                self.double_click = text.map(|action| match action {
                    actions::MINIMIZE => HeaderDoubleClick::Minimize,
                    action if action.starts_with(actions::MAXIMIZE) => HeaderDoubleClick::Maximize,
                    _ => HeaderDoubleClick::None,
                });
            }
            DesktopKey::SecondClick => {
                self.second_click = text.map(|action| match action {
                    actions::MENU => HeaderSecondClick::WindowMenu,
                    _ => HeaderSecondClick::None,
                });
            }
            DesktopKey::Scheme => {
                /// Fixed (format): what the desktop writes for dark, and for light.
                const DARK_LIGHT: [u32; PAIR_PARTS] = [1, 2];
                self.dark = match value {
                    Some(DesktopValue::Number(scheme)) => DARK_LIGHT
                        .iter()
                        .position(|known| known == scheme)
                        .map(|at| at == 0),
                    _ => None,
                };
            }
        }
    }
}
