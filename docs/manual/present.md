# Presentation

The module `present` shows the engine's images in its windows. For each window it keeps one
output: a stage of the conductor that asks for an image at each refresh of the display, the graph
of that image, and a thread of presentation (`t3dd-present-<n>`) that owns the surface of the
window and puts each finished image on screen, by a copy, at the last moment.

## Not wired yet

- **The rhythm comes from a timer.** An output asks its images at the refresh rate the system
  gives for the window's display. The real signals of the displays (the display link under Metal,
  the waitable object of DXGI, the wait of presentation of Vulkan, the choreographer of Android)
  come with the next part of the presentation: `present.path.list` says each one is blocked, and
  why.
- **An output shows what it is given.** The graph copies the image the output is told to show
  (the test pattern of the first window example); without one, nothing is presented and the image
  is counted `empty`.
- **Only Metal presents here.** Vulkan and Direct3D 12 surfaces follow their realizations.

## Choosing the module

A new project takes the module for the game and the editor; a dedicated server and the tools
never have it. It requires `gpu`: it starts after it, stops before it, and a reload of `gpu`
stops and starts it again. Chosen and switched off, it makes nothing: no thread, no surface. It
presents only where the module `window` runs and the host has a conductor; otherwise
`present.status` says why no output exists (`no_window`, `no_output_board`, `no_device`).

## What happens to a window

- **A window opens**: at its next point of service, `present` poses the window's stage on the
  conductor, starts its thread, and that thread asks the main thread for a surface. The surface is
  made on the main thread, then moved to the thread of presentation.
- **A window is resized**: the surface is lent to the main thread for its new size, then given
  back; an image finished meanwhile waits and is presented late (counted `loan_delayed`), never
  lost. The card is never waited for.
- **The layer changes size before the output hears of it** (the system resizes a window on its
  own): an image of the layer that no longer fits is let go and replaced once in the same turn,
  never more; if the replacement does not fit either, the image is counted `recreating` and the
  next one is presented once the surface follows the new size. `present.status` counts the images
  let go (`stale_images`).
- **Which card drives the window's display**: read when the surface is made, by the identifier
  the system gives the display, and said by `present.status` (`display_card`): `this_device`,
  `another_card` (the images cross from one card to the other), `not_said` (the card cannot say),
  `no_display` or `unread`. Under macOS the card is asked display by display; a card that lists
  its displays answers from that list.
- **A window is hidden or minimised**: no image is due (`present.occluded_policy = pause`); shown
  again, its next image is asked at once.
- **A display does not say its cadence** (some systems never do): the output runs on a timer at
  `present.fallback_refresh_hz`.
- **The capabilities are read again** (`present.output.reread`): the thread of presentation reads
  the formats and colour spaces of the surface, its modes, and the high dynamic range of the
  display, and compares them with what the surface announced when it was made; when they changed,
  the surface is configured again and `present.hdr_changed` is said. `present.status` counts the
  reads and the changes (`capability_reads`, `capability_changes`). Under Metal only the high dynamic
  range of the display is read again for now: the layer announces fixed formats and modes there.
- **A window closes, or the engine stops**: its surface goes first, on the main thread, then the
  window. If that takes longer than `window.surface_release_warn_ms`, the event
  `window.surface_release_slow` says so and the wait goes on.
- **`present` is switched off**: each surface goes; the windows stay open.
- **A thread of presentation fails** (an error, a panic): its surface goes to the main thread,
  and the output starts again on its own, at most `present.output.max_restarts` times; the count
  starts afresh after `present.output.healthy_run_ms` of healthy run. Past it, or under
  `present.output.failure_policy = stay_failed`, the output stays failed until
  `present.output.run` starts it again.

## From a terminal

```
t3dd call present.status                       # every output: state, images, losses by reason
t3dd call present.status '{"output":"0v1"}'    # one output, by its window
t3dd call present.output.list                  # outputs, their state and restarts
t3dd call present.path.list                    # the paths of the clock, taken or blocked
t3dd call present.output.reread '{"output":"0v1"}'  # read the capabilities of its surface again
t3dd call present.output.run '{"output":"0v1"}'     # start a failed output again
```

Events: `present.output_failed` (the window, whether a restart follows, the restarts counted),
`present.output_restarted` (the window, whether after a failure, every restart so far) and
`present.hdr_changed` (the window, whether the range is extended, the headroom of its display).

## Settings that matter

| Setting | What it does |
|---------|--------------|
| `present.images_in_flight` | `auto`, `one` or `two`: images allowed in flight; `auto` is one for now |
| `present.layer_images` | `auto`, `two` or `three`: images of the layer under Metal |
| `present.thread_class` | the class of the threads of presentation |
| `present.acquire_timeout_periods` | how many periods an acquisition may wait |
| `present.occluded_policy` | `pause` or `keep`: whether a hidden window still gets images |
| `present.fallback_refresh_hz` | the cadence of the timer when no display says its own |
| `present.rest_wake_ms` | the longest a thread of presentation sleeps; every cause of work wakes it sooner |
| `present.output.failure_policy` | `restart` or `stay_failed` |
| `present.output.max_restarts` | restarts allowed before an output stays failed |
| `present.output.healthy_run_ms` | the run after which the count of restarts starts afresh |

The references of every command and setting are generated from the registries.

## Trying the surface on a real window

The test `metal_child_view_hosts_the_layer_on_winit_view` opens a transparent window, makes its
surface on the main thread, reconfigures it transparent from its thread of presentation, and shows
an image whose corners are transparent for a few seconds. It runs only when asked:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_present --test winit_child_view
```

The test `stale_layer_image_is_replaced_once` resizes the layer of a real window under its surface
and checks that an image that no longer fits is replaced once, never twice:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_present --test stale_layer_image
```
