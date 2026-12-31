//! The command that says what the desktop chose for its windows, and its event.

pub(crate) use set::{DESKTOP_CHANGED, SET};

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{CommandError, NoArgs, ObserveCtx};

    use crate::desktop::DesktopSource;
    use crate::module::SystemUiState;

    /// What `system_ui.desktop.get` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.desktop_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Desktop {
        /// `followed`, `refused` when the desktop does not answer, `not_asked` before the first
        /// window whose buttons are drawn here opens, and on a system that draws them itself.
        #[reflect(trusted)]
        pub source: String,
        /// Why the desktop does not answer.
        pub reason: Option<String>,
        /// The buttons the desktop says: those of the left, a colon, those of the right.
        #[reflect(trusted)]
        pub layout: Option<String>,
        /// The buttons a window has: `system_ui.buttons.layout`, else the desktop's, else
        /// `system_ui.buttons.fallback_layout`.
        #[reflect(trusted)]
        pub layout_used: String,
        /// What a double click on a header does: `maximize`, `minimize`, `lower`, `window_menu` or `none`.
        #[reflect(trusted)]
        pub double_click_used: String,
        /// What the second button on a header does, by the same names.
        #[reflect(trusted)]
        pub second_click_used: String,
        /// What the middle button on a header does, by the same names.
        #[reflect(trusted)]
        pub middle_click_used: String,
        /// Whether the person prefers a dark interface; absent when the desktop does not say.
        pub dark: Option<bool>,
        /// Whether the bars of scrolling hide while nothing scrolls; absent when the desktop does not say.
        pub bars_hide: Option<bool>,
    }

    /// What the desktop chose for the headers of the windows, and what is used of it.
    #[command(name = "system_ui.desktop.get", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn system_ui_desktop_get(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Desktop, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| {
            let said = state.ui.desktop();
            let values = state.ui.shared.values.load();
            Desktop {
                source: said.source.name().to_owned(),
                reason: match &said.source {
                    DesktopSource::Refused(why) => Some(why.clone()),
                    DesktopSource::NotAsked | DesktopSource::Followed => None,
                },
                layout: said.layout().map(|layout| layout.text()),
                layout_used: said.layout_used(&values).text(),
                double_click_used: said.double_click_used(&values).name().to_owned(),
                second_click_used: said.second_click_used(&values).name().to_owned(),
                middle_click_used: said.middle_click_used(&values).name().to_owned(),
                dark: said.dark,
                bars_hide: said.bars_hide,
            }
        })
    }

    /// What the desktop chose for the headers of the windows changed: `system_ui.desktop.get` says it.
    #[event_topic(name = "system_ui.desktop.changed")]
    pub(crate) type DesktopChanged;
}
