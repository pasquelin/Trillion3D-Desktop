# Presentation

The module `present` shows the engine's images in its windows. For each window it keeps one
output: a stage of the conductor that asks for an image at each refresh of the display, the graph
of that image, which the module `render_graph` makes, and a thread of presentation (`t3dd-present-<n>`) that owns the surface of the
window and puts each finished image on screen, by a copy, at the last moment.

## Not wired yet

- **The signal of the display is read under macOS only.** There, each window follows the display link of
  its surface. Elsewhere an output asks its images on a timer, at the refresh rate the system gives for
  the window's display. The other signals (the waitable object of DXGI, the wait of presentation of
  Vulkan, the choreographer of Android) come with the surfaces of their systems: `present.path.list`
  says each one is blocked, and why.
- **An output shows what it is given.** The graph copies the image the output is told to show
  (the test pattern of the first window example); without one, nothing is presented and the image
  is counted `empty`. A new image to show asks one image of the output, at its next refresh.
- **Without a window, nothing is presented yet.** With the module `window` absent or off,
  `present.status` says `no_window`; presenting off screen comes with the next part of the
  presentation.
- **Only Metal presents here.** Vulkan and Direct3D 12 surfaces follow their realizations; the
  path where the thread of presentation makes its own surface is tried on the reference.

## Choosing the module

A new project takes the module for the game and the editor; a dedicated server and the tools
never have it. It requires `gpu` and `render_graph`: it starts after them, stops before them, and
a reload of either stops and starts it again, the windows open meanwhile. Chosen and switched off, it makes nothing: no thread, no surface. It
presents only where the module `window` runs and the host has a conductor; otherwise
`present.status` says why no output exists (`no_window`, `no_output_board`, `no_device`).

## What happens to a window

- **A window opens**: at its next point of service, `present` opens an output of the graph of
  rendering for it, whose one pass, `present_copy`, copies the image shown. The pass compiles in
  the background; once its graph is ready, `present` poses the window's stage on the conductor and
  starts its thread. Under the systems of Apple that thread asks the main thread
  for a surface, made there and then moved to it; elsewhere it makes the surface itself. The
  surface takes the first format of the standard range it carries (8-bit BGRA in sRGB, else
  8-bit RGBA in sRGB), and the output the same. Whatever gives the output its image to show
  gives it in the output's format, read from the output (`OutputShared::output_format`) at each
  image, since a read of the capabilities may change it: an image of another format is not copied
  and counted `format_mismatch` by `present.status`.
- **A window is resized**: under Apple the surface is lent to the main thread for its new size,
  then given back; elsewhere the thread of presentation makes the chain again itself. The card is never
  waited for, and no graph is compiled for the new size: each image reads the output it copies
  into, and its size, as it starts. An image drawn at the size before no longer fits: it is counted
  `recreating` and never shown, and the next one is presented.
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
  again, its next image is asked at once. A new graph is put in place meanwhile, and tried when the
  window comes back. A window is hidden as soon as `window.set` hides or minimises it, whether or not
  the system says so.
- **An image is lost on its way to the screen**: another one is asked by itself, so that a window at
  rest never keeps what it showed before a change. A queue another thread submits on is no loss at
  first: the presentation is tried again for `present.queue_retry_periods` periods. When every image
  is lost for as long as `present.rest_wake_ms`, a window at rest asks one per such time only.
- **A surface is made again** (a size, another format, other images of its layer): an image is asked
  by itself, at rest too.
- **The graph of a window changes** (a module adds, changes or takes back its passes): the new form
  compiles in the background while the one in place draws, then replaces it between two images. It
  is on trial until its first image leaves. If its images are lost by a fault of a pass,
  `render_graph.trial.lost_images` in a row, the form before draws again, the last image presented
  stays on screen meanwhile, and `render_graph.form_rejected` says it. A texture replaced while an
  image was drawn, or an image without a reserve, never counts against a form.
- **A part of `present` panics during an image**: that image alone is lost, the journal says it, and
  the window goes on. At each image, the output fails with the code `present.node_panicked`.
- **No form is left to draw** (the first form is refused, its compilation is interrupted, or it loses
  its images, or a form that drew loses them later): the output fails (`present.output_failed`), and its graph is opened again at
  most `present.output.max_restarts` times. A module that adds passes deposits them again on the
  new output of the graph.
- **A consumer of the simulation panics** (the code of a module that a window feeds at each image):
  that image is lost and another is asked. The graph of the window is not at fault: its form is
  neither tried nor rejected for it. `render_graph.trial.lost_images` such images in a row fail the
  output (`present.consumer_panicked`), which starts again at most `present.output.max_restarts`
  times. `present.output.list` counts these images (`consumer_faults`), `frame.consumer.list` names
  the consumer, and the journal gives the text of the first panic of a series.
- **The display asks for an image**: under macOS, its signal starts each image, and the image
  comes from the layer of the window. `present.status` says `clock: display_link`. A window with nothing new to show, or
  hidden, stops the signal: nothing wakes the program. Its next image starts the signal again.
- **The signal of the display stops coming**: a signal is missed after `present.signal_timeout_periods`
  periods without one (`signal_missed`), and one image goes on without it. After `present.signal_fallback_after` misses in a row, the
  window goes on with the timer, and `present.status` says `clock: timer` and `clock_reason: signal_lost`.
  The next signal takes the window back. The engine also asks a new signal once, and once more when the
  window comes back in sight: a display that slept may leave the old one silent. A signal the system refuses says `link_refused`, and
  `link_refusal` gives the code.
- **A display does not say its cadence** (some systems never do): the output runs on a timer at
  `present.fallback_refresh_hz`.
- **The capabilities are read again** (`present.output.reread`): the thread of presentation asks
  the system again what the surface carries (its formats and colour spaces, its modes), reads the
  high dynamic range of the display, and compares them with what the surface announced when it
  was made; when they changed, the surface is configured again in the first format of the
  standard range it still carries, the output made again in it, its mode set again, and
  `present.hdr_changed` is said. A surface that carries no such format fails
  (`present.format_not_carried`) and starts again as any failed output.
- **The display of a window changes** (its brightness, its range, or the window moved to another
  display): the thread of presentation sees the version of the list of the displays move, or the
  window given another display, at its next turn, before its next image; it reads the range of its
  own display and compares it, by its bits, with the one it holds. The same (another display
  changed): nothing more is read. Only the range differs: it is taken and `present.hdr_changed`
  is said, the surface kept as it is, no image lost. The formats or the modes changed too: the
  surface is configured again as above. A read the system refuses, or a device out of reach, is
  tried again at most once per `present.rest_wake_ms` (sooner at the next change of the displays),
  never a failure of the output; only `present.output.reread` fails on a refusal. A format no
  longer carried, or a configuration refused, fails the output whatever asked the read.
  `present.status` counts the reads and the changes (`capability_reads`, `capability_changes`),
  of three causes together: a read `present.output.reread` asked, a read a change of the range of
  the display of the window caused, and a change found when a surface is made again. Under Metal the layer's
  formats and modes are fixed by the system, so a read finds them unchanged; the high dynamic range
  of the display is read there too.
- **The mode of presentation** (`present.mode`): `auto` takes, in order, the synchronisation paced
  on the signal of the display where one is read, the mailbox, then the plain synchronisation;
  never `immediate` unless chosen. A mode chosen that the surface does not carry falls back to the
  plain synchronisation. `present.status` says the mode asked, the mode in service, why
  (`mode_reason`) and the mode of the surface; `present.mode_changed` says each change. Where no
  signal of the display is read, `auto` takes the mailbox where the surface carries it.
- **The images in flight**: `present.status` says those asked (`in_flight_asked`), those kept
  (`in_flight_effective`) and why (`in_flight_reason`): as chosen, as `auto` decides, or held one
  under the images of the layer, or one under `gpu.images_in_flight_capacity`, the image recorded
  taking the last. The windows of one card share that number, each keeping one at least: with the
  default of 3, two windows keep one image each. More windows than that take turns: together they never
  keep more, and an image waits for the end of another, never lost. A hidden window whose images are paused takes no
  share. `auto` keeps one image, the least latency, while
  the work of an image holds in a refresh (`auto_one_the_work_holds`). It goes to two when images are
  late, still in flight at the next refresh (`auto_two_images_late`) or when the work passes its share
  of a refresh (`auto_two_the_work_is_long`), and comes back to one after
  `present.in_flight.hysteresis_ms` without an image late. `present.in_flight_changed` says each change. A refresh that finds too many
  images in flight waits for the end of one, not for the next refresh.
- **A window closes, or the engine stops**: its surface goes first, then the window. Under Apple
  the main thread destroys it once its thread deposited it, and waits for that; elsewhere the
  thread of presentation destroys it, and the window is « closing » meanwhile, without a wait. If a
  surface takes longer than `window.surface_release_warn_ms`, the event
  `window.surface_release_slow` and a warning of the journal say so, and the wait goes on.
- **`present` is switched off**: each surface goes; the windows stay open.
- **A thread of presentation fails** (an error, a panic): its surface goes, and the module poses
  the command `present.output.run` with `reason` `failure` for its output, applied at the next
  boundary of the commands, which counts the restart; at most `present.output.max_restarts`
  times; the count starts afresh after `present.output.healthy_run_ms` of healthy run. Each
  failure and each restart is written to the journal channel `present`. Past the bound, or under
  `present.output.failure_policy = stay_failed`, the output stays failed until
  `present.output.run` starts it again; `present.status` gives the cause, the restarts and that
  command. A restart that could not be posed (the queue of the commands full) is counted
  (`restarts_unposed`) and leaves the output failed.
- **The device has no watcher** (a device opened outside the module): no output is posed, and
  `present.status` says `device_unwatched`; the gate of the image is never asked again of that
  device (`gates_asked` counts the asks, one per device).

## From a terminal

```
t3dd call present.status                       # every output: state, images, losses by reason
t3dd call present.status '{"output":"0v1"}'    # one output, by its window
t3dd call present.output.list                  # outputs, their state, what fills them, restarts and graph
t3dd call render_graph.graph.get '{"output":"0v1","detail":"passes"}'  # the passes of a window
t3dd call present.path.list                    # the paths of the clock and the final profiles, taken or blocked
t3dd call present.output.reread '{"output":"0v1"}'  # read the capabilities of its surface again
t3dd call present.output.run '{"output":"0v1"}'     # start a failed output again
```

`present.output.list` says of each output where its graph stands. `graph_output` is the name the
commands `render_graph.*` take: it is not the name of the window. `present.status` gives it too, for each
output. `graph_state` is one of:

| `graph_state` | Meaning |
|---------------|---------|
| `compiling` | the first form compiles; no image yet |
| `waiting` | a graph waits for its exchange between two images |
| `on_trial` | the form in place has no image that left yet |
| `in_force` | the form in place drew |
| `refused` | the last form or the last graph was refused; a form in place draws on |

`graph_failure` is the code of the last form refused or given up, while it stands.

`present.status` counts in `presented_incomplete` the images shown although the card skipped commands of
theirs: what they show is not whole. `incomplete_reason` says why the last one was: `faulty` (a command
recorded wrong), `object_gone` (a command names an object gone), `not_resident_yet` (a resource still on
its way) or `path_blocked` (a command this card does not have).

`consumer_faults` counts the images lost because a consumer of the simulation panicked. They are
counted among the images lost (`image_aborted`) too.

Events: `present.output_failed` (the window, the cause, the restarts counted, the bound, whether a
restart follows), `present.output_restarted` (the window, the cause, the restarts counted, every
restart so far, whether after a failure), `present.hdr_changed` (the window, whether the range is
extended, the headroom of its display), `present.mode_changed` (the window, the mode in
service, its reason) and `present.in_flight_changed` (the window, the images in flight, their
reason). A cause is the rank of its code among the codes of `present` plus one, 0 for
a code of another domain; `present.status` names it.

## Settings that matter

| Setting | What it does |
|---------|--------------|
| `present.mode` | `auto`, `fifo_paced`, `mailbox`, `fifo` or `immediate`: how images are presented |
| `present.images_in_flight` | `auto`, `one` or `two`: images allowed in flight; `auto` goes from one to two when the rate is not held |
| `present.in_flight.auto_budget_permille` | the share of a refresh the work of an image must hold in for `auto` to keep one image |
| `present.in_flight.auto_late_images` | the images late within the hysteresis that take `auto` to two images |
| `present.in_flight.hysteresis_ms` | the least time between two changes of `auto` |
| `present.layer_images` | `auto`, `two` or `three`: images of the layer under Metal |
| `present.thread_class` | the class of the threads of presentation |
| `present.acquire_timeout_periods` | how many periods an acquisition may wait |
| `present.queue_retry_periods` | how many periods a presentation is tried again while another thread submits on the queue of the images; past them the image is lost and another one asked |
| `present.queue_retry_pause_us` | the rest between two of these tries (100 µs by default, 10 to 1000) |
| `present.signal_timeout_periods` | how many periods without a signal of the display make one missed |
| `present.signal_fallback_after` | how many signals missed in a row put an output on the timer, until the next signal |
| `present.occluded_policy` | `pause` or `keep`: whether a hidden window still gets images |
| `present.fallback_refresh_hz` | the cadence of the timer when no display says its own |
| `present.rest_wake_ms` | the longest a thread of presentation sleeps, every cause of work waking it sooner; and the least time between two tries of a read of the capabilities a change of the displays caused and the system refused, and between two images asked in place of lost ones once the losses last |
| `present.final.tone_curve` | `neutral` or `none`: how the highlights of a drawn image reach the screen; the next image shows it |
| `present.final.dither` | whether a drawn image is dithered, so that a slow gradient shows no band; the next image shows it |
| `present.final.stretch_filter` | `smooth` or `sharp`: how an image drawn smaller than the window is enlarged; the next image shows it |
| `present.painted.changed_rects_most` | the rectangles a window painted by the processor sends at most per image; past them, the nearest are joined |
| `present.painted.retries_most` | the images asked again in a row for a painted image that did not reach the output; as many in a row that lack what lies over their view are not shown |
| `present.output.failure_policy` | `restart` or `stay_failed` |
| `present.output.max_restarts` | restarts allowed before an output stays failed |
| `present.output.healthy_run_ms` | the run after which the count of restarts starts afresh |

A new `present.layer_images` waits for the surfaces: each window's surface is made again with
the images asked, at a turn without an image waiting, and only once every surface is does the
value run (`setting.pending.list` shows it waiting until then). A window whose output runs but
has no surface yet — a window of size zero, for one — keeps the value waiting until its surface
is made with it; an output whose thread is stopped makes its next surface with the new value.
A new `present.thread_class` waits for the threads of presentation: each thread sets the class
on itself at its next turn without an image waiting, keeping its surface, its output and its
images, and the value runs once every running thread holds it; `task.thread.list` shows the class
of each thread. A thread started meanwhile starts at the new class.

A new `present.fallback_refresh_hz` waits for the module: at its next point of service it sets
the period of every output again (the cadence of the window's display when it says one, else
of the fastest display read, else the new fallback), taken at the next refresh of the output and its next acquisition, and the value runs
once every output that presents has it. No output is rebuilt and no image is lost.

The period of an output follows the display of its window: when the window moves to another
display, or when a display changes its cadence while the window stays on it, the module is served
and sets the period again. It reads the displays only then: a point of service at which nothing
changed reads nothing but the version of the list of the displays.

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

## Giving an output its image

Whatever draws the image an output shows — the first window example, later the graph of the
image — reaches the outputs at its point of service by `t3dd_present::present_outputs(world)`,
off the image. For each output it reads the size and the format of the output
(`OutputShared::output`, `OutputShared::output_format`), draws its image in that format off the
image, and gives it by `OutputShared::show`. The texture given is laid out as the source of a copy,
and stays so while it is shown: each image reads it. The same texture given again says its content
changed. When nothing new is given and the system asks an image, nothing is copied: the output is
presented again. It asks to be told when the outputs change by
`PresentShared::follow_outputs`: its service is asked each time an output is added, made anew (a
restart, another device, another window) or let go, and each time a surface is made, resized, or
changes format, so it never looks at each image nor at each lot. Several modules may follow at
once. `follow_outputs` gives back a lease (`OutputFollow`): the module keeps it for as long as it
follows, and dropping it ends the follow.

A module may also add passes to the graph of a window: it deposits a contribution on
`OutputRecord::graph` (`RenderGraphs::sink`), at its point of service, and again when that
identifier changes. Its passes draw into textures of its own, one of which it may show, or into the
output of the window itself, as the next section says.

## Drawing into the output of a window

An image computed in linear light is not copied: a pass draws it into the output, in the colours
of the screen. The module `screen_pass` gives that pass; see
[the final pass](../rendering/final-pass.md). Another pass that draws the output imports it by its
cell (`OutputShared::output_cell`) under the name `t3dd_present::DRAWN_OUTPUT`.

The graph of a window that carries this name copies nothing: a window has one writer per image. When
the pass goes away, the copy of the image given to `show` comes back. `present.output.list` says it
for each window: `content` is `none`, `copied` or `drawn`; a drawn window says its `profile` and its
`tone_curve` too.

## Painting a window with the processor

An interface drawn by the processor sends its output only what changed, and may let an image of the
graph show through a rectangle:

1. `declare_painted(&mut set, &shared, view)` adds its passes to a contribution to the window;
   `view` is the texture to show under the interface, or `None`.
2. `PaintedLayer::open(&shared, waker)` takes the output, one painter at a time. `waker` runs on a
   thread of the image: it wakes your loop, nothing more.
3. `target()` gives the size and the format to paint in; `ready()` says whether the last image was
   taken, and wakes you once it is.
4. `hand(size, &changed, view_place, paint)` hands an image: `paint` is called for each rectangle to
   send. `Nothing` means that nothing changed: no image is made.

`ViewPlace` gives the rectangle of the view, and up to sixteen rectangles of the interface over it: its
covers. Place a view only once its texture is published. `present.status` counts the images and the bytes
sent (`painted_sent`, `painted_bytes`), and the times the upload ring could not take one
(`painted_refused`): no room, or its region not open yet. It is sent again by the next image.

Paint a cover over clear pixels, `[0, 0, 0, 0]`, with each colour multiplied by its opacity: the view shows
through a shadow, a round corner and the smoothed edge of a letter. The pass that draws the view blends the
covers over it:

1. `declare_covers(&mut set, &shared, format)` gives the texture that holds them, one pixel for a pixel of
   the window. `ScreenPassPlan::declare_under_interface` calls it for you.
2. After the view, draw each rectangle of `OutputShared::view_place()` that `ViewPlace::over` gives, with the
   blending `source + (1 - opacity) * view`.

Only what changed of a cover is sent. The packet keeps the covers whole, so that a graph made again shows
them without your painter.

Another module may lay something over the view, as the panel of measures does: it takes the output by
`PassSetBuilder::overlay_texture`, in a contribution of a higher rank, and stays within
`OutputShared::view_area()`. The view is copied again when its place changes and when that module
withdraws its passes: nothing of it is left. Never write out of the view: what is there is sent once.

A window without a view takes `painted_alone(&shared)`. The render withdraws it when it draws a view in
that window, since its own contribution then fills the window whole. It puts it back when the view closes.

## Drawing what the simulation moves

A module that draws moving objects inscribes a consumer on each window. At its point of service it
reads `OutputRecord::stage`, the stage of the window and the generation of its place, and calls
`OutputBoard::add_consumer` for each stage it has not inscribed on, with the same key for every
window of one device: each step is then handed over once for the device. It keeps the lease of the
consumer, and drops it once the stage is another. The stage changes when the output starts again or
moves to another device; it stays when the graph or the size of the window changes.

At each image, first, on one node: the settings of the stage are applied, the instant the image
shows is placed, then each consumer is called once, with the steps published since the last image
and that instant. Only after does the graph decide which passes to draw, so a pass sees the steps of
its own image. An image without a new step calls the consumers too: the instant moved on, and what
moves is drawn further along its step.

`frame.interpolation.*` and `frame.consumers.*` apply to the windows. `frame.cadence.lock` has no
effect on a window yet: the instant shown always follows the measured delay.

## The first window example

`examples/p2-fenetre` opens a window and shows the test pattern of the engine in it, at the size of
the window, by the path `copy`. It is driven by commands like any host (`window.*`,
`input.event.simulate`, `present.status`, `engine.stop`; through the module `link` in a build for
development), and closing the window stops it:

```
cargo run -p p2-fenetre --features t3dd-development
```

Without a window, the device opens off screen and the test pattern is drawn into a texture of
`test_pattern.headless_width` × `test_pattern.headless_height` pixels (256 × 256 by default):

```
cargo run -p p2-fenetre --features t3dd-development -- --set module.window.initial_state=off
```

What the example says goes to the journal, channel `test_pattern`; whether its outputs present the test pattern, `present.status` says (`presented` by output). Its settings:

| Setting | What it does |
|---------|--------------|
| `test_pattern.headless_width`, `test_pattern.headless_height` | the size of the test pattern drawn without a window |
| `test_pattern.wait_ms` | the longest wait of the thread that draws (for the card to reach a test pattern, for its submission to leave, for a test pattern to be read no more as it ends); its longest sleep; the longest gap between two tries of a drawing that fails; the gap between two looks of the example for a window or for `present` while it has none |
| `test_pattern.look_pause_ms` | the slice of a wait of the thread that draws, between two looks at a stop asked, at a submission queued or at busy regions; the first gap before a drawing that failed is tried again, and between two looks at a test pattern to give back |
