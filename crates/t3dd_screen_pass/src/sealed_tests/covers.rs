//! What the interface shows over a view, laid over it by the card, against the mix the processor
//! computes. Each test says the fault that turns it red.

use t3dd_gpu::{
    ColorAttachment, LoadAction, PassHeader, RenderPassDesc, StoreAction, TextureFormat,
    TextureRegion, TextureUsage, ViewDesc, ViewResource,
};
use t3dd_present::{Area, ViewPlace};

use super::Card;
use crate::pass::{RECTANGLE, cover_push};
use crate::shaders::generated::{CoverPush, SCREEN_PASS_COVER_BGRA8};

/// Fixed (test): the format of the images.
const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;
/// Fixed (test): the size of the window, and of the target the view is drawn in.
const WINDOW: [u32; 2] = [64, 48];
/// Fixed (test): the bytes of a texel.
const TEXEL: usize = 4;

/// The bytes of an image of the window, `texel` at each pixel.
fn image(texel: impl Fn([u32; 2]) -> [u8; TEXEL]) -> Vec<u8> {
    let [width, height] = WINDOW;
    (0..height)
        .flat_map(|y| (0..width).map(move |x| [x, y]))
        .flat_map(texel)
        .collect()
}

/// `the_covers_are_blended_over_the_view_on_the_card`: a view at a place of the window, two rectangles
/// over it, one of which passes over the other, their opacity from none to whole: each pixel of the
/// view is the painted colour plus what its opacity lets through, to one step, each read at its place
/// of the window; every pixel out of them stays. Faults to be seen: the recipe without its blending;
/// the painted colour multiplied by its opacity again; the texel read without the corner of the view; a
/// pixel of both rectangles blended twice.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn the_covers_are_blended_over_the_view_on_the_card() {
    let Some(card) = Card::open() else {
        return;
    };
    let mut place = ViewPlace::new(Area::new(9, 5, 50, 40));
    assert!(place.cover(Area::new(12, 8, 20, 10)));
    assert!(place.cover(Area::new(25, 14, 30, 20)));
    let corner = place.area();
    // Colours multiplied by an opacity that changes from one pixel to the next.
    let painted_at = |[x, y]: [u32; 2]| {
        let opacity = (x * 13 + y * 29) % 256;
        let part = |weight: u32| u8::try_from(opacity * weight / 8).unwrap_or(u8::MAX);
        let opacity = u8::try_from(opacity).unwrap_or(u8::MAX);
        [part(8), part(3), part(1), opacity]
    };
    let view_at = |[x, y]: [u32; 2]| {
        let part = |step: u32| u8::try_from((x * step + y * 7) % 256).unwrap_or(u8::MAX);
        [part(3), part(5), part(11), u8::MAX]
    };
    let usage = TextureUsage::SHADER_READ.with(TextureUsage::COPY_DESTINATION);
    let painted = card.texture(WINDOW, FORMAT, usage);
    let usage = TextureUsage::RENDER_TARGET
        .with(TextureUsage::COPY_SOURCE)
        .with(TextureUsage::COPY_DESTINATION);
    let drawn = card.texture(WINDOW, FORMAT, usage);
    for (texture, bytes) in [(painted, image(painted_at)), (drawn, image(view_at))] {
        card.card
            .write_texture(texture, WINDOW, &bytes)
            .unwrap_or_else(|error| panic!("a texture is written: {error}"));
    }
    let index = card
        .card
        .view(&ViewDesc {
            resource: ViewResource::Texture(painted),
            writable: false,
        })
        .unwrap_or_else(|error| panic!("the view of the painted image: {error}"));
    let pipeline = card.pipeline_of(
        "covers",
        ["cover_vertex", "cover_fragment"],
        (&SCREEN_PASS_COVER_BGRA8.fixed, size_of::<CoverPush>()),
        FORMAT,
    );
    let mut parts = Vec::new();
    place.over(&mut |part| parts.push(part));
    card.card
        .submit(&mut |region| {
            let mut pass = card.card.device().begin_render(
                &RenderPassDesc {
                    colors: &[ColorAttachment {
                        target: TextureRegion::corner(drawn),
                        load: LoadAction::Load,
                        store: StoreAction::Store,
                    }],
                    depth: None,
                    resumes: false,
                    suspends: false,
                },
                &PassHeader::main(1, region),
            )?;
            pass.set_pipeline(pipeline)?;
            for part in &parts {
                let mut push = cover_push(&place, *part, WINDOW);
                push.set_painted(index);
                pass.push_data(bytemuck::bytes_of(&push))?;
                pass.draw(&RECTANGLE);
            }
            pass.finish()
        })
        .unwrap_or_else(|error| panic!("the covers are drawn: {error}"));
    let seen = card
        .card
        .read_texture(drawn, WINDOW, FORMAT)
        .unwrap_or_else(|error| panic!("the view is read back: {error}"));
    let wanted = image(|[x, y]| {
        let window = [x + corner.x, y + corner.y];
        let covered = place.covers().iter().any(|cover| {
            (cover.x..cover.x + cover.w).contains(&window[0])
                && (cover.y..cover.y + cover.h).contains(&window[1])
        });
        let view = view_at([x, y]);
        if !covered {
            return view;
        }
        let painted = painted_at(window);
        let through = f32::from(u8::MAX - painted[3]) / f32::from(u8::MAX);
        core::array::from_fn(|part| {
            let mixed = f32::from(painted[part]) + through * f32::from(view[part]);
            mixed.round() as u8
        })
    });
    for (at, (seen, wanted)) in seen.iter().zip(&wanted).enumerate() {
        assert!(
            seen.abs_diff(*wanted) <= 1,
            "the byte {at}: {seen} for {wanted}"
        );
    }
}
