//! The pass of the panel: its picture copied over the image of the window, after everything the
//! other modules draw there (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/005-api-publique.md`,
//! the import laid over). No shader, no blend: a copy of a small opaque texture.
//!
//! The pass is deposited while the panel is shown and withdrawn when it is hidden: hidden, the graph
//! of the window has nothing of it.

use t3dd_base::NameKey;
use t3dd_gpu::{EXTENT_AXES, TextureCopy, TextureRegion};
use t3dd_render_graph::{
    ContributionId, CurrentTexture, CurrentTextures, DeclaredResource, DeclaredTexture, ImageFacts,
    ImportedTexture, PassContext, PassRecord, PassSet, PassSetBuilder, RecordFault,
    RenderGraphError, Stamp, TextureCell, Use, UseToken,
};

/// Fixed (structure): the contribution of the panel in an output, the first four letters of its
/// name: no other module takes the same number.
pub(crate) const CONTRIBUTION: ContributionId = ContributionId(u32::from_be_bytes(*b"debu"));
/// Fixed (structure): its rank, the last: over everything the other modules draw.
const CONTRIBUTION_RANK: u16 = u16::MAX;

/// A name of the graph.
const fn key(name: &str) -> NameKey {
    match NameKey::new(name) {
        Ok(key) => key,
        Err(_) => panic!("a name key"),
    }
}

/// Fixed (format): the names of the pass, of the import of its picture and of that of the window.
const PASS: NameKey = key("debug_panel");
const PICTURE_IMPORT: NameKey = key("debug_panel_picture");
const WINDOW_IMPORT: NameKey = key("debug_panel_window");

/// Fixed (format): the stamp of the copy: it depends on its two textures alone, which the graph
/// follows.
const COPY_STAMP: Stamp = Stamp(0);

/// The code of the pass.
struct PanelCopy {
    picture: (DeclaredTexture, UseToken),
    window: (DeclaredTexture, UseToken),
    /// The pixels between the panel and the two sides of the window, from the top left corner.
    margin: u32,
}

/// The part of `picture` the window `window` has room for, `margin` pixels from its corner; `None`
/// without room, or when the two are not of one format, the rule of a copy.
fn shared_part(
    picture: CurrentTexture,
    window: CurrentTexture,
    margin: u32,
) -> Option<[u32; EXTENT_AXES]> {
    let part = [0, 1]
        .map(|axis: usize| picture.extent[axis].min(window.extent[axis].saturating_sub(margin)));
    (picture.format == window.format && part.iter().all(|side| *side > 0)).then_some(part)
}

impl PassRecord for PanelCopy {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        COPY_STAMP
    }

    fn due(&self, _image: &ImageFacts, current: &CurrentTextures<'_>) -> bool {
        current
            .get(self.picture.0)
            .zip(current.get(self.window.0))
            .is_some_and(|(picture, window)| shared_part(picture, window, self.margin).is_some())
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let textures = ctx.current(self.picture.1).zip(ctx.current(self.window.1));
        // Never recorded without its two textures: not due then. A window made smaller since the
        // look of `due` may leave no room: nothing is copied.
        if let Some((picture, window)) = textures
            && let Some(extent) = shared_part(picture, window, self.margin)
        {
            ctx.recorder().copy_texture(&TextureCopy::TextureToTexture {
                from: TextureRegion::corner(picture.texture),
                to: TextureRegion {
                    x: self.margin,
                    y: self.margin,
                    ..TextureRegion::corner(window.texture)
                },
                extent,
            });
        }
        Ok(())
    }
}

/// The contribution of the panel to the window whose output is read from `window`: the picture read
/// from `picture`, `margin` pixels from the corner. Another cell of the picture is another
/// contribution: everything under a panel of another size is drawn again.
///
/// # Errors
///
/// What the graph of rendering refuses of a declaration.
pub(crate) fn contribution(
    picture: &TextureCell,
    window: &TextureCell,
    margin: u32,
) -> Result<PassSet, RenderGraphError> {
    let mut builder = PassSetBuilder::new(CONTRIBUTION, CONTRIBUTION_RANK);
    let picture = builder.import_texture(
        PICTURE_IMPORT,
        ImportedTexture::Current(picture.clone()),
        Use::CopySource,
        Use::CopySource,
    );
    let window = builder.overlay_texture(WINDOW_IMPORT, window, Use::CopySource);
    let mut pass = builder.pass(PASS);
    let read = pass.copy_from(DeclaredResource::Texture(picture)).token();
    let written = pass.copy_to(DeclaredResource::Texture(window)).token();
    pass.optional();
    pass.record(Box::new(PanelCopy {
        picture: (picture, read),
        window: (window, written),
        margin,
    }));
    builder.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use t3dd_base::test_support::{allocations_of, handle_at};
    use t3dd_gpu::conformance::open_reference;
    use t3dd_gpu::{TextureDesc, TextureFormat, TextureId, TextureUsage};
    use t3dd_render_graph::test_support::{CURRENT, image_by_hand, play_by_hand};
    use t3dd_render_graph::{FirstEntry, PassDecision, SkipReason};

    fn texture(extent: [u32; 2], format: TextureFormat) -> CurrentTexture {
        CurrentTexture {
            texture: TextureId::from_raw(handle_at(1)),
            extent,
            format,
        }
    }

    /// The panel is cut by a small window, never written past it, and never copied into another
    /// format. Fault seen failing: the margin left out of the room.
    #[test]
    fn the_panel_stays_in_its_window() {
        const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;
        let picture = texture([100, 50], FORMAT);
        let part = |window, format| shared_part(picture, texture(window, format), 10);
        assert_eq!(part([500, 500], FORMAT), Some([100, 50]));
        assert_eq!(part([80, 500], FORMAT), Some([70, 50]));
        assert_eq!(part([10, 500], FORMAT), None, "no room");
        assert_eq!(part([500, 500], TextureFormat::Rgba8Unorm), None);
    }

    /// The panel is copied when it has a picture, for a new one too, and its image allocates nothing;
    /// without a picture, nothing is copied. Fault seen failing: the pass due without its picture.
    #[test]
    fn the_pass_copies_each_picture_and_allocates_nothing() {
        const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;
        const WINDOW: [u32; EXTENT_AXES] = [64, 64];
        const PICTURE: [u32; EXTENT_AXES] = [16, 8];
        const WARM: usize = 4;
        const IMAGES: usize = 16;
        let device = Arc::new(open_reference().unwrap_or_else(|error| panic!("{error}")));
        let account = t3dd_alloc::declare_account("debug_panel.tests")
            .unwrap_or_else(|error| panic!("an account: {error:?}"));
        let name = t3dd_collections::intern("debug_panel.tests")
            .unwrap_or_else(|error| panic!("a name: {error:?}"));
        let usage = TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION);
        let made = |extent| CurrentTexture {
            texture: device
                .create_texture(
                    &TextureDesc::one_level(extent, FORMAT, usage, account, name),
                    None,
                )
                .unwrap_or_else(|error| panic!("a texture: {error}")),
            extent,
            format: FORMAT,
        };
        let (picture, window) = (
            TextureCell::new(FirstEntry::AsDeclared),
            TextureCell::new(FirstEntry::AsDeclared),
        );
        window.publish(Some(made(WINDOW)));
        let set = contribution(&picture, &window, 2)
            .unwrap_or_else(|error| panic!("the contribution: {error}"));
        let (image, _) = image_by_hand(&device, set, &[CURRENT, CURRENT], WINDOW);
        let play = || {
            assert!(play_by_hand(&image, &device), "the image left");
            image.decision(0)
        };
        let not_due = Some(PassDecision::Skip(SkipReason::NotDue));
        assert_eq!(play(), not_due, "no picture yet");
        let pictures = [made(PICTURE), made(PICTURE)];
        for shown in pictures.iter().cycle().take(WARM) {
            picture.publish(Some(*shown));
            assert_eq!(play(), Some(PassDecision::Record));
        }
        let mut total = 0;
        for shown in pictures.iter().cycle().take(IMAGES) {
            picture.publish(Some(*shown));
            total += allocations_of!(|| {
                assert_eq!(play(), Some(PassDecision::Record));
            });
        }
        assert_eq!(total, 0);
        picture.publish(None);
        assert_eq!(play(), not_due, "the picture taken off");
    }
}
