//! The page of a new project in the window of a new document
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md):
//! its name, refused with its reason as it is typed, the folder it goes in, chosen by the box of the
//! system, and why the last creation was refused.

use t3dd_controls::canvas::Canvas;
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{self, Button, ButtonKind, ButtonState, FileNameField, Look};
use t3dd_project_settings::{NameFault, project_name};

use crate::labels::{Label, Language};
use crate::ui::Rect;

/// Fixed (structure): the templates of a new project that make something: the first, « Empty »; the
/// others wait for what they place.
pub(super) const READY: usize = 1;

/// What the page of a new project holds beside its name and its templates.
#[derive(Debug, Default)]
pub(super) struct NewProjectPage {
    /// The folder the project goes in, in words; empty until the editor proposes one.
    pub(super) folder: String,
    /// The button that asks the box of the system for it.
    pub(super) browse: ButtonState,
    /// Why the project asked last was not made, until its name or its folder changes.
    pub(super) refused: Option<Label>,
}

/// Why `name` cannot be that of a project, if it cannot.
pub(super) fn fault(name: &str) -> Option<Label> {
    project_name(name).err().map(|fault| match fault {
        NameFault::Empty => Label::ProjectNameEmpty,
        NameFault::Character(_) => Label::ProjectNameCharacter,
        NameFault::Hidden => Label::ProjectNameHidden,
        NameFault::Reserved => Label::ProjectNameReserved,
        NameFault::Point => Label::ProjectNamePoint,
        NameFault::TooLong => Label::ProjectNameLong,
    })
}

/// The height the name takes with the line of its fault under it.
pub(super) fn name_height(text: &Text, look: &Look) -> i64 {
    FileNameField::height(text, look) + look.gap + text.line_height(look.menu_style)
}

/// Where the line of the folder at `rect` keeps its words, then its button.
pub(super) fn folder_parts(
    (text, look): (&Text, &Look),
    rect: Rect,
    language: Language,
) -> (Rect, Rect) {
    let wide = Button::width(text, look, Label::BrowseFile.text(language)).min(rect.w);
    let words = (rect.w - wide - look.gap).max(0);
    (
        Rect::new(rect.x, rect.y, words, rect.h),
        Rect::new(rect.right() - wide, rect.y, wide, rect.h),
    )
}

impl NewProjectPage {
    /// What the page says under the name `typed`: its fault, never of a name not begun; else why the
    /// project asked last was not made.
    fn said(&self, typed: &str) -> Option<Label> {
        let typed = (!typed.is_empty()).then(|| fault(typed)).flatten();
        typed.or(self.refused)
    }

    /// Draws the line under the name `typed` at `field`, and the folder with its button at `line`.
    pub(super) fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (field, line): (Rect, Rect),
        (typed, language): (&str, Language),
    ) {
        if let Some(why) = self.said(typed) {
            let top = field.bottom() + look.gap;
            let why = why.text(language);
            widgets::draw_alert(canvas, text, look, (field.x, top), field.w, why);
        }
        let (words, button) = folder_parts((text, look), line, language);
        let value = (look.form_style, self.folder.as_str());
        widgets::draw_value(canvas, (text, look), words, value);
        let words = (Label::BrowseFile.text(language), ButtonKind::Neutral, None);
        Button::draw_with(canvas, (text, look), button, words, &self.browse);
    }
}
