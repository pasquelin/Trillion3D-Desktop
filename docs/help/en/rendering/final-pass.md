# The final pass

The module `screen_pass` draws the image of the engine into the output of a window. The engine
computes light: values with no upper bound, in a wide space of colour. A screen of the standard
range shows values from 0 to 1, encoded in sRGB. The final pass does the last step, once per window,
with one triangle. It requires the modules `present`, `render_graph` and `shader`; a new project
takes it, switched on.

Without this module, a window keeps the copy of the image it is given
([Presentation](../gpu-and-display/present.md)).

## What it does, in order

| Step | Rule |
|------|------|
| read | one texel per pixel when the source has the size of the output; otherwise a filtered read, stretched to the window |
| clean | a value that is not a number becomes 0; an infinite one becomes the largest value of a half float |
| bring to sRGB | the space of the source to linear sRGB, white adapted; nothing stays under 0 |
| soften | the tone curve of `present.final.tone_curve` |
| encode | the sRGB curve |
| dither | a fixed pattern of half a step of 8 bits at most; exact black and exact white are left alone |

The pattern of the dither depends on the pixel only, never on the time: a still view stays still.

## Settings

The settings belong to `present`, so that they exist without this module.

| Setting | Values | Default | Effect |
|---------|--------|---------|--------|
| `present.final.tone_curve` | `neutral`, `none` | `neutral` | `neutral` is the curve *PBR Neutral* of Khronos: a painted colour stays as it was painted, a highlight softens toward white. `none` cuts every value at 1; it serves a diagnosis |
| `present.final.dither` | yes, no | yes | without it, a sky or a slow gradient shows bands |
| `present.final.stretch_filter` | `smooth`, `sharp` | `smooth` | how an image drawn at another size than the window is enlarged. `smooth` blends the neighbours; `sharp` keeps each pixel of the image a square, for a pixel art game |

They apply at the next image, on a still view too. None creates a pipeline.

## Drawing a window

Whoever produces the image declares the pass in its own contribution to the graph of the window,
after the passes that draw the source. It does so at its point of service, never in an image.

```rust,ignore
let Some(screen) = screen_pass(world) else { return };          // the module is absent or off
let plan = screen.plan(&output.shared)?;                        // the pipeline of the format of the output
plan.declare(&mut set, ScreenSource {
    texture,                                                    // as your contribution declares it
    color_space: ColorSpace::AcesCg,                            // a linear space the engine knows
    extent: SourceExtent::Output,                               // or the part you drew, published
})?;
```

- **Plan again** when the output takes another format, and when the module asks you
  (`ScreenPass::follow`): a pipeline made, a package loaded, a device replaced, the module stopped.
- **A source smaller than the window** is stretched to it. A window resized shows its last source
  stretched for an image or two; nothing is compiled and nothing waits.
- **One final pass per window.** A second one is refused (`render_graph.name_taken`), and the form
  in place goes on.
- **Nothing new, nothing drawn.** The pass is skipped while the source, its size, the settings and
  the output stay the same; the output is presented again as it is.
- When `plan` refuses, declare nothing: the window keeps its copy.

## Commands

```text
screen_pass.status                                        # one line per format and profile: ready, waiting, blocked, refused, and why
present.output.list                                       # content: none, copied or drawn; the profile and the curve of a drawn output
setting.set present.final.tone_curve none                 # another curve, at the next image
render_graph.pass.disable present_final                   # puts the pass out in the graph of a window
gpu.surface.export                                        # the final image, in a file
```

The event `screen_pass.unavailable` says once each format the pass will not draw, with its code.

| Code | Meaning | What to do |
|------|---------|------------|
| `screen_pass.not_ready` | the output has no surface yet, or the pipeline is being made | wait to be asked by `follow` |
| `screen_pass.shader_absent` | the loading ended and no package of shaders holds the pass | prepare the shaders of the project |
| `screen_pass.pipeline_refused` | the package or the card refused the pipeline, or the card refused the sampler of a stretched read; the cause follows the code | read `screen_pass.status`; for `gpu.table_full`, raise `gpu.table.sampler_slots` |
| `screen_pass.format_unserved` | the output has a format the pass does not write | read the formats it writes in `screen_pass.status` |
| `screen_pass.profile_blocked` | a profile of a high range, closed for now | use the standard range |
| `screen_pass.color_space_unserved` | the source is not in linear light, or its space is one a project named | give a linear space of the engine |

## Under an interface painted by the processor

`plan.declare_under_interface(&mut set, texture, color_space)` draws the view into a texture of the graph
instead of the window, and gives it back for `t3dd_present::declare_painted`
([painting a window](../gpu-and-display/present.md)). The same pass blends what the interface shows over
the view: shadows, round corners, smoothed text. Plan once the output has its painter: a plan made before
is refused by `screen_pass.not_ready`. No shipped game holds the pipelines of this blending; when they are
missing, `plan` says so for a painted window, and `screen_pass.status` shows their lines with `covers`.

## Cost

The pass reads three words, pushes 80 bytes and draws one triangle per image. It allocates nothing,
takes no lock and waits for nothing. Its pipelines, one per format an output of the standard range
may take, are made while the game loads and never after: two in a shipped game. A host of development
also makes the four pipelines of the half float target, which serve tests off screen and which no
window uses, and the two that blend an interface over a view. Under an interface, the pass draws two more
triangles per rectangle of it over the view. Read the time of the pass on the card with `render_graph.timing.read`.

## What it does not do yet

The outputs of a high range (`extended_linear`, `hdr10_pq`, `hlg`) are listed and blocked:
`screen_pass.status` and `present.path.list` say so.
