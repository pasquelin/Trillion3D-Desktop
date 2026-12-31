# The render graph

The render graph orders the work of the graphics card for each image of an output (a window, or
an image rendered off screen). Each pass says once what it reads and writes; the graph deduces
the order of the passes, the synchronizations between them and the memory of their working
images. It is the module `render_graph`, which requires the module `gpu`.

## What it does for you

- **Compiled once, kept.** The graph of an output is compiled when its passes change, never at
  each image. An image whose passes did not change records nothing again: unchanged passes reuse
  their commands of the image before.
- **Nothing drawn twice.** A view that keeps its output (the 3D view of the editor, say) and
  whose inputs did not change is not submitted at all, nor are the passes that serve only it.
- **Shared memory.** Working images that do not live at the same time share their memory, on
  every graphics API, in one arena per graphics card shared by all its windows.
- **Synchronizations by measure.** Whether the synchronizations are precise or coarse is decided
  per graphics card by a table of policy; a card never measured takes the precise ones.

## Declaring passes

A module that draws gives an output a *contribution*: its working images and buffers, the
resources it imports from outside the graph (the image of a window), the ones it exports (the
image of a view), and its passes. Each use of a pass is a typed call that gives back a token;
the token is the only way to the index a shader reads the resource by, or to the texture or the
buffer a copy names. A token resolves only in its own pass, of its own contribution: any other
gives the neutral image of the card, and is counted.

```rust
let mut builder = PassSetBuilder::new(ContributionId(1), 0);
let scene = builder.texture(name("scene"), &desc);
let window = builder.import_texture(name("window"), imported, Use::Undefined, Use::Present);
let mut pass = builder.pass(name("draw"));
pass.color(scene, LoadAction::Clear([0.0; 4]), StoreAction::Store);
pass.record(Box::new(Draw));
let mut pass = builder.pass(name("show"));
pass.copy_from(DeclaredResource::Texture(scene));
pass.copy_to(DeclaredResource::Texture(window));
pass.record(Box::new(Show));
sink.deposit(output, builder.finish()?)?;
```

Withdrawing a contribution (`sink.withdraw`) is depositing it empty; once an output has no
contribution left, its graph stops and its working memory is given back.

A pass gives a *stamp* of what its recording depends on besides the graph. A pass without one
records at every image (always right, counted by `render_graph.status`). Give one to every pass
that can: it is what lets an unchanged image record nothing.

The stamp follows what the *commands* of the pass depend on: what its code reads outside the graph.
Leave out the content of the images and buffers the pass reads: the graph follows it. When only
that content changes, the pass runs again with the commands it kept. A camera that moves therefore
records only the passes whose stamp follows the camera. The graph itself records a pass again when
the size of the frame changes, when a current image is replaced by another one, or when the producer
of an import goes or comes back.

A pass that reads an image block (the camera of a view) records at every image for now.

An imported image or buffer whose producer is gone (another process ended) is read, until it
comes back, through the neutral image or buffer of the card, all zeros: by its index, and by the
range of a buffer read (the bytes of the neutral buffer, `render_graph.neutral.buffer_bytes`,
256 by default). A pass that writes it, or copies
from it, is skipped: a copy is never given a neutral object. No image is lost for it.

### An image its owner changes at any time

The image of a window is made again when the window changes size; the image shown in it may be
another one at each frame. Import such an image as *current*: its owner keeps a `TextureCell`, the
contribution declares a clone of it, and each frame reads the cell once.

```rust
let output = TextureCell::new(FirstEntry::WithoutContent);
let import = ImportedTexture::Current(output.clone());
let window = builder.import_texture(name("window"), import, Use::CopySource, Use::CopySource);
// Later, from any thread, one writer at a time:
output.publish(Some(CurrentTexture { texture, extent, format }));
```

- Publishing another image compiles nothing and replaces no graph; the next frame uses it.
  Publishing the same image again says that its content changed: the passes that touch it run
  again, with the commands they kept.
- A pass copies a current image, or draws into it as a colour target. A shader cannot read it: the
  compilation is refused with `render_graph.current_import_use`.
- `FirstEntry::WithoutContent` is for an image its owner has just made; `FirstEntry::AsDeclared`
  for one already in the state the import enters with.
- In the code of a pass, `ctx.texture(token)` gives the image and `ctx.current(token)` its size
  and its format too.
- An empty cell (`publish(None)`) skips the passes that touch it. An *optional* pass can say it
  itself: `PassRecord::due` receives the current images of the frame and answers whether there is
  something to do.

### An image block a shader reads

An image block is a small block of data of one image, the camera for one, declared with
`image_block(name, bytes)`. In the code of a pass, `ctx.image_block(id)` gives its address:

- `shader`, an `UploadSpan`: push its `index` and its `offset` to the shader, which reads the block in
  place, with no copy;
- `region` and `offset`: the place of the block in the upload ring, for the node that writes it before
  the submission.

A pass that reads a block is recorded at each image: its tape is not kept. When no shader can read the
upload ring yet, just after the opening of the device, the image is lost, and the next one goes. When
the blocks of an image are larger than a region of the ring, the images are lost until the ring grew,
which takes a few service points; so it is when a pass gives back the refusal of an upload too large.
When the card refuses the block of one pass, `ctx.image_block` gives nothing, and the pass is skipped
with its group and counted, whatever its code gives back.

An image with or without blocks is lost too when the card still reads its region of the upload ring:
nothing is recorded, the image is counted in `images_lost`, and the window keeps the last good one.

### The nodes of the owner of an output

The owner of an output (the module `present` for a window) places its own nodes around the graph
with `OutputHooks`. Each hook receives the `OutputImage` of the graph: `block_slot` and
`block_address` give the camera block to rewrite before the submission; `content_slot` and
`holds_content` say whether an imported image holds its content once the frame ran, and
`ContentSlot::left` in which layout the graph leaves it and which work to wait for: start from
there, never from a guess.

A pass that works on many items (`splittable(items)`) is cut into units recorded in parallel:
as many as its recorded weight asks, at most as many as its items and the cores of the machine.
`render_graph.record.split = false` keeps every pass in one unit.

An optional pass switched off (`render_graph.pass.disable`) stays off in the graphs compiled
after, until it is switched on again; the switch is taken at the next image, even while an image
runs.

## Memory over time

A window made smaller keeps the capacity of its graph for `render_graph.extent.shrink_after_ms`,
then a smaller graph gives the memory back. A graph whose images and buffers do not follow the
size of the window is never compiled again for a size; its capacity is shown as the largest
number. The working memory of a graphics card that no window
needs any more is given back after `render_graph.memory.release_after_ms`.

The size of each working image and buffer is read from the graphics card of the window, when the
graph is compiled: each API adds its own bytes and alignment to the texels. `render_graph.status`
shows the result in `arena_bytes`. When the sum passes the budget of the card, the compilation is
refused with `render_graph.memory_over_budget`. When the card refuses the description of a resource
(a side of zero, too large, a format it does not take), it is refused with
`render_graph.footprint_refused`, which names the resource and gives the code of the card. When the
card is ending, the code is `render_graph.device_ended`. The graph in place stays in every case.

A working or imported image that no shader reads or writes (a depth that is only tested) has no
index of its own: its token gives the index of the neutral image. An imported buffer that is only
copied, or only read as the arguments of indirect commands, gives the index of the neutral buffer in
the same way. Asking for such an index is counted (`tokens_refused`), as a token of another pass is:
to read the resource in a shader, declare that use too.

## Compiling in the background

When the shape of an output changes — a contribution with other declarations, a setting that
shapes the graph, a window or view grown past its headroom, a new output, or a capacity given back
after `render_graph.extent.shrink_after_ms` — the module compiles the new graph in a work of the
background, off every image and off its point of service. The images go on with the graph in
place until the new one is made, bound and taken by the owner of the output: a compilation never
holds an image.

- **Priority.** `interactive` when a person waits for the result (a new output, a window grown
  past its headroom, changed declarations or settings); `normal` when only memory is given back.
- **One at a time per output.** A newer demand during a compilation waits for its end; the
  compilation in flight is cancelled only if it has not begun. A compilation that has begun goes
  to its end and its graph comes into place, so a quick succession of changes (dragging the edge
  of a window) still brings a new graph after each compilation.
- **The shape comes back.** When the shape returns to the graph in place during a compilation
  (a window enlarged, then put back), that compilation is cancelled if it has not begun; begun, its
  graph, or its refusal, is dropped at its end and counted as stale.
- **The same declarations, new code.** A contribution deposited again with the same declarations
  gives its new code to the graph in place at once, whether or not a compilation is in flight.
- **Only the memory changed.** When another output made the working memory of the graphics card
  anew, or `render_graph.memory.trim` gave some back, the graph in place is bound again on it,
  nothing compiled.
- **A compilation that fails, panics or is cancelled by `module.background.cancel`** leaves the
  graph in place; it is not tried again until a contribution is deposited or the shape changes
  again.
- **A post refused.** When the module holds as many works as `module.background_per_module`
  allows, the demand waits for the end of one of them; when the reserve of the jobs is full, it is
  posted again after `render_graph.compile.retry_after_ms` (20 ms by default). When the scheduler
  stops, it is dropped.

`render_graph.status` says, for each output, its `compilation`: its `state` (`idle`, `in_flight`,
`waiting`), `priority`, `age_ms`, the ticket of the work (`ticket_case`, `ticket_sequence`), whether
a newer demand waits, and the code of the last refused post while that demand stands: it goes once
a post is taken, or once the demand goes away (the graph in place or the compilation in flight
answers the shape again); after a refusal for good (the scheduler stopping), its demand is gone
already and the code stays. `render_graph.stats.read` counts, for each output, the compilations
posted (`compilations_posted`), cancelled (`compilations_cancelled`), interrupted
(`compilations_interrupted`), refused at their post (`compilations_refused_to_post`, once per
demand), stale (`compilations_stale`: finished, their graph dropped because the shape had gone
back) and let go (`compilations_let_go`: finished while no board of the outputs was there to make
their graph, posted again), and the time of the last one (`last_compile_us`). The work is named
`render_graph.compile` in `module.background.list`; to stop it, give its ticket to
`module.background.cancel`: the graph in place stays until the shape changes again.

## A new graph is tried first

A new graph replaces the one in place between two frames, and is *on trial* until its first frame
leaves. The graph before it keeps its memory until then.

- When the new graph loses `render_graph.trial.lost_images` frames in a row (2 by default) by a
  fault of its passes, the graph before draws again. The window keeps its last image meanwhile.
  The event `render_graph.form_rejected` says it, and `render_graph.status` shows the code
  `render_graph.form_rejected`.
- A graph rejected for another reason than room is not compiled again by itself: deposit a contribution, or change the shape
  of the output.
- A frame lost for a passing reason (the card had no room for it, an image replaced during the
  frame) does not count.
- A pass the upload ring has no room for (`gpu.upload_full`) does not count while the ring can grow: a
  heavy load may lose many frames in a row on a busy machine. The data a pass pushes to its shaders
  count too: a frame without room for them is lost, never shown without a part of it. The graph asks
  by itself the service point that grows the ring. Once a service point finds, after the first
  refusal, that the ring cannot grow, the next refusals count as faults of the pass. The journal,
  channel `gpu`, says why, and what to raise when a setting holds the ring.
- In an output that shows a scene, the scene sends its data by parts: after a refusal, it sends less in
  the next frame. A refusal counts against a new graph, whatever the pass, only once the scene can send
  no less. The graph before then draws again. The new graph is not wrong: it is compiled again by itself,
  after a wait, once a frame found room. The wait starts at `render_graph.compile.retry_after_ms` and
  doubles each time, nine times at most.
- A proved graph, or a new one without a graph before it, keeps its place whatever the ring refuses to
  an output that shows a scene. The last frame stays until there is room. `render_graph.status` then gives
  `images_without_room`, the frames lost in a row, and `pass_without_room`, the first pass refused. The
  journal, channel `render_graph`, names the pass once per row of lost frames.
- A command the card skips because it was recorded wrong counts as a fault of its pass. One on a
  resource not resident yet does not count, and proves nothing.
- A new graph that names a destroyed object, frame after frame, is given up too, one frame later. An
  image its owner replaces while a window is dragged does not count.
- A compilation that ends without a graph (`module.background.cancel`, an interruption) leaves the
  graph in place and is said by `render_graph.compile_failed`, code
  `render_graph.compile_interrupted`; an output without a graph fails.
- A frame the card did not run whole (an image or a buffer destroyed after the frame was recorded)
  neither proves the new graph nor counts against it. The window shows it without the skipped
  commands, and the next frame records everything again.
- `render_graph.memory.trim` gives back the graph kept behind the one on trial: should the new
  one fail, the output fails.

`render_graph.status` says, for each output, its `trial` (`none`, `waiting`, `on_trial`, `proved`),
`lost_images`, `images_without_room`, `pass_without_room` and `forms_held`: one graph at rest, four at most. `render_graph.stats.read` counts
the graphs rejected (`forms_rejected`).

The owner of the output drives the exchange: `take_ready_graph` gives it the new graph,
`graph_in_force` or `graph_refused` says what became of it, `form_proved` that a frame of it left,
and `graph_before` asks for the graph before: it gives that graph, or says that there is none
(`NoFormBefore`: the output fails), that the new graph was rejected already (`AlreadyRejected`), or
that the number is not the one of the graph on trial (`NotOnTrial`). `outcome_handle` gives how the last frame ended and
`gives_up` and
`names_gone_objects` whether to go back. The owner then calls `give_up` with that end, at once, and `drew`
after each frame that drew; `loss_code` says why, by the most precise code known.

## During a loading

The module holds the window of loading of the engine (see *Holding the window of loading* in
`engine-core/modules.md`). While a window is open, it says it done once none of its outputs
compiles or waits to; a compilation refused counts as ended (the graph before stays), and a
compilation interrupted during the window (`module.background.cancel`, a panic) is posted again
of itself, once per output and window. `engine.loading.status` shows how many outputs are left.

Each graph that comes into place is handed to the module `shader` through the depot
`render.shape_pipelines`, with the pipelines its passes declare, so that they are prepared at the
loading; a graph replaced or an output closed is handed as let go. Without the module `shader`,
nothing is handed. A `shader` started late or again receives every graph in place.

## A pass at fault

A pass whose recording fails, or whose commands the graphics card refuses, is skipped with the
passes that read what it makes. It is recorded again at the next image. When the window depends on
it, the image is lost and the image before stays on the screen.

`render_graph.stats.read` says what went wrong: `faults` counts the passes at fault,
`last_fault_pass` names the last one noted, and `last_fault_code` says why. For example,
`gpu.tape_full` says that the commands of the image do not fit: raise `gpu.tape.commands_per_image`
or `gpu.tape.tapes_per_image`. `gpu.kept_tape_names_upload_ring` says that a pass declared unchanged
sends new data at each image: give it no stamp.

Code that panics never stops the window without a word. A pass that panics as it records is at fault
like any other, with `render_graph.pass_panicked`. A panic in its stamp or in `due`, or in a node of
the graph or of the card, loses the image (`render_graph.node_panicked`, `gpu.node_panicked`, said by
`frame.stage_failed`). The journal, channel `task`, gives the text of the panic once per series.
After `render_graph.trial.lost_images` images lost so in a row, the output goes back to the graph
before, or fails and opens again. For a node that panicked, the output then shows
`render_graph.form_rejected`: the cause is in `frame.stage_failed`.

A pass that declares more images and buffers than the whole place of a list is refused before any
image, with `render_graph.pass_over_declared`: the graph in place stays, and `render_graph.status`
names the pass. Raise `gpu.validate.declared_per_pass`, or declare fewer resources in the pass.

## Events

| Event | When |
|-------|------|
| `render_graph.compiled` | a new graph of an output is ready |
| `render_graph.compile_failed` | a compilation was refused; the graph in place stays |
| `render_graph.form_rejected` | a new graph lost its frames and was given up: the frames lost, and 1 when the graph before draws again |
| `render_graph.pass_skipped` | passes were skipped, or at fault, since the last service: two counts |
| `render_graph.import_lost` | an imported image or buffer lost its producer; a neutral image or buffer, all zeros, is read instead, and a pass that writes it or copies from it is skipped |
| `render_graph.pass_state_changed` | an optional pass was switched on or off |
| `render_graph.declared_unused` | a use a pass never bound during `render_graph.unused.window_ms` of its recordings; said only |

## Commands

| Command | What it does |
|---------|--------------|
| `render_graph.status` | each graphics card and its working memory; each output with its `shape_key`, extent, capacity, last refused compilation (its code, pass and resource), trial of a new graph, counts and compilation in the background; what is blocked, and what it waits for |
| `render_graph.output.list` | the outputs: identifier, name, graphics card, contributions, passes, capacity, `shape_key` (what shapes the graph, which changes only when the graph is compiled again) |
| `render_graph.graph.get` | the compiled graph of an output; `detail` says how much: `summary` (its counts and memory, the default), `passes` (its passes in order, their units), `full` (their uses, the synchronizations of each boundary, the resources) |
| `render_graph.graph.check` | replays the graph against the strictest model of the graphics APIs |
| `render_graph.pass.list` | the passes: contribution, kind, queue, units, what the last image did with each, the size of its recorded commands |
| `render_graph.pass.get` | one pass, named by `pass`: its uses, synchronizations, group of skip and stamp, and its times on the card at the recent images (`card_ns`, the newest first; `card_why` says why there is none) |
| `render_graph.pass.enable`, `render_graph.pass.disable` | switches an optional pass, named by `pass`, and its group |
| `render_graph.resource.list` | the resources: kind, description, life, place in the working memory, the resources sharing it |
| `render_graph.resource.get` | one resource, named by `resource`, and the passes that use it |
| `render_graph.memory.get` | the working memory of each graphics card and of each output, or of one `output`: all of it and for one image in flight (`region_arena_bytes`), its lower bound, its resources by range |
| `render_graph.memory.trim` | gives back the working memory held past what the graphs in place need |
| `render_graph.stats.read` | the counts of the images and of the compilations of an output, each named, the passes culled, and the last pass at fault with its error code |
| `render_graph.timing.read` | the times of each recent image, at most `images`: the processor time of the plan, the recording and the gathering; in `card`, the time of the card, whole and by pass, as `render.stats.read` gives it (see [the render](render.md)) |
| `render_graph.policy.list`, `render_graph.policy.set` | the table of policy of each graphics card, or of one `device`: each line its kind, choice, how it was decided and its measured gain; forcing one of its lines, in the words the list writes |

A setting that changes the shape of the graphs (`order`, `alias.mode`, `cuts.mode`,
`arena.scope`, `memory.warn_permille`, `limits.*`, `timing.per_pass`) compiles them again; the
others (`kept.enabled`, `skip_unchanged`, `record.split`) are read by the next image, without a
compilation.

The times `render_graph.timing.read` gives cover `render_graph.stats.history_ms` at the refresh
period of the fastest output, and never fewer images than `render_graph.stats.history_images`.

The settings `render_graph.*` are listed with their defaults by `setting.list`. They enter the
Settings window of the editor once the editor's engine runs the render graph (with the output of
its windows going through the graph); until then they are changed by `setting.set`.

A contribution deposited again with the same declarations (the same resources, imports and their
version cells, passes and uses) compiles nothing: the graph keeps its working memory and its
resources. The code of its passes is always the one of the new deposit: each pass records once with
it at the next image, then keeps its commands as before; commands recorded by the old code are never
replayed.
