# The panel of measures

The module `debug_panel` draws a small panel over each window of a game in development. It says how
the image runs: the images per second, the time of an image, the memory, the size of the image.

A project takes it for its outputs for development only. It is not in a game shipped as "test" or
"production". The examples `p2-fenetre` and `p3-premiere-scene` take it with the option
`t3dd-development`: the panel shows as their window opens.

In the editor it lies in the 3D view, at its top right, below the bar of tools there: over that bar when
the view has no room below. It shows once the engine draws the view. The row of the menu writes
`debug_panel.visible` for you in this project: a game of this project that you start in development reads it too.

## Read the panel

| Line | Meaning |
|------|---------|
| `FPS` | the images shown per second, then the cadence of the screen. `SCREEN` says that the images come at that cadence: the screen shows no more, the engine is not slow |
| `FRAME` | the mean time between two images shown |
| `WORST` | the longest time between two images shown |
| `CPU` | the mean time the processor worked on an image, from its start until it was handed to the graphics card. It is not the load of the processor |
| `CPU WAIT` | the mean time the processor then waited for the image to come back. A long wait slows nothing down by itself |
| `GPU` | the mean time the graphics card spent on an image |
| `CPU RAM` | the memory of the program the system holds in place, without that of the graphics card. The activity monitor of the system may show one figure for both: near `CPU RAM` plus `GPU MEMORY` |
| `GPU MEMORY` | the memory of the graphics card the program uses |
| `IMAGE` | the size of the image, in pixels; in the editor, that of the 3D view |

- `--` means that the figure is not measured. It never means zero.
- The times and the images per second are those of the last second (`debug_panel.window_ms`).
- A window with nothing new to show draws no image. The panel then keeps its last figures, and does
  not ask for an image, not even to say so. Such a rest is not counted as a slow image.
- A window that was never in movement has no images per second: `FPS --` is right, and the last line
  says `FPS: MEASURED IN MOVEMENT`. A window that moves shows it until the first figures come.
- The times are those the images showed, when the system says them. Otherwise they are those the
  images were handed to the system, and `debug_panel.status` says `by_display: false`: an image
  replaced before it showed is then counted.

## Show or hide it

| Way | Effect |
|-----|--------|
| `t3dd debug_panel visibility set --args '{"visible":false}'` | hides it, until the setting changes or the program ends |
| `t3dd debug_panel visibility set` | hides the panel shown, shows the panel hidden |
| `--set debug_panel.visible=false` | starts the program with the panel hidden |
| Window › Show › Engine statistics, in the editor | shows or hides it over the 3D view, kept for you in this project |

Hidden, the panel costs nothing: it has no thread, no pass and no buffer, and it measures nothing.

`t3dd debug_panel status` gives the same figures to a tool, window by window.

## Settings

| Setting | Default | Range | What it does |
|---------|---------|-------|--------------|
| `debug_panel.visible` | `true` | | whether the panel is shown |
| `debug_panel.refresh_ms` | 500 | 100 to 2000 | how often the figures change while the window draws |
| `debug_panel.window_ms` | 1000 | 250 to 10000 | the time the images per second, the mean and the worst are taken over |
| `debug_panel.rest_gap_ms` | 250 | 50 to 5000 | the time past which a window with nothing new to show was at rest; a painter that says its rests itself (`Lead`) needs no such time |
| `debug_panel.dot_px` | 2 | 1 to 8 | the size of the letters: the side of one of their dots, before the scale of the window |
| `debug_panel.margin_dots` | 6 | 0 to 100 | the dots between the panel and the corner of its window, or the sides of the 3D view of the editor |
| `debug_panel.ground_color` | `[0.055, 0.063, 0.078]` | 0 to 1 each | the red, the green and the blue of the ground, as the screen takes them |
| `debug_panel.figure_color` | `[0.94, 0.957, 0.973]` | 0 to 1 each | those of the figures |
| `debug_panel.name_color` | `[0.588, 0.659, 0.729]` | 0 to 1 each | those of the names of the lines and of the note |
| `debug_panel.columns` | 34 | 20 to 120 | the width of the panel, in letters; a line that does not fit is cut |
| `debug_panel.screen_share_least` | 0.97 | 0.5 to 1 | the share of the rate of the screen from which the images are said to follow it |
| `debug_panel.untold_most` | 16 | 1 to 240 | the images shown without an answer of the system before the panel says that it gives none |

The page "Debug" of the settings of the editor shows them.

## The Debug panel of the editor

The editor has a panel of its own (Window › Show › Engine debugging), which reads the same figures and says in a
sentence what limits the image. `editor.debug.get` gives a program all it says.

- **One window alone**: with several windows open, every line is of the window of the editor. The line "View
  followed" says so, and `editor.debug.get` gives that window (`window`). Before the engine knows the window
  of the editor, the panel reads the first window measured: the line says "Window not recognized yet", and
  `window` holds its identifier.
- **In motion**, the line of the graphics card is the mean of the last images; the slowest step is that
  of the last image measured.
- **The chart of the images**, in the panel and in the pill, shows the images a second, or the time of each
  with `editor.debug.image_unit` (`images_per_second` by default, `milliseconds`).
- **A pause** longer than `editor.debug.follow_ms` (25 ms by default, 5 to 250) ends a movement: the time
  before the next image is a rest, never a slow image.
- **At rest**, both are of the last image. The card gives the time of an image a few images late: the
  panel reads that time alone until the last image, `editor.debug.card_readings` times at most (8 by
  default, 0 to 64; 0 reads none). It asks for no image. The sentence is written from the lines shown.
- **A step without its own time** is said under the steps, with the reason. `editor.debug.get` gives the
  same words in the `why` of the line `slowest_step`. There are two reasons:
  - The card times a render pass as a whole: the panel names the steps. Turn on `gpu.timing.split_passes`
    to measure each one.
  - The card times each submission as a whole. `gpu.timing.split_passes` changes nothing there.
- **A card that gives no time** (`gpu.timing.get` answers `gives_no_time: true`) leaves its two lines at
  `--`: the sentence and the bubbles of these lines say so. The view at rest is still said at rest.
- **Hidden**, the window draws nothing: the panel says "paused, window hidden", and `editor.debug.get`
  answers `limited_by: "hidden"`. Shown again, it is at rest until the view moves.

| `limited_by` | What it means |
|--------------|---------------|
| `gpu`, `cpu`, `both` | the graphics card, the processor or both work more than the time of an image. The wait of the processor is a line of its own and is never counted |
| `display` | both end in time, and the image waits for its turn on the screen |
| `memory` | the memory of the graphics card is nearly full |
| `nothing` | the image keeps the rate of the screen |
| `still` | the view is at rest: the sentence, and `last_limited_by` by the words of this table, say what limited its last images |
| `hidden` | the window is hidden: the editor draws nothing |
| `stopped` | the engine stopped: nothing is measured |
| `unknown` | not enough measures yet; or, in motion, the card gives no time (`gives_no_time` of `gpu.timing.get`): the cause can then stay unknown |

## What it does not change

The panel is drawn over the output of a window. The texture of a view, and the file that
`gpu.texture.export` writes from it, have no panel.

The panel is written in the format of the output of its window: 8 bits per channel (`Bgra8Unorm`,
`Rgba8Unorm`), the only ones the engine makes for a window so far, or 16-bit floats (`Rgba16Float`), those of
a high dynamic range. In a high range, its colours keep their hue, and its white is the white of a page: it
never dazzles. A window whose output is in another format has no panel: the journal says it once for each
window and each format, on the channel `debug_panel`.
