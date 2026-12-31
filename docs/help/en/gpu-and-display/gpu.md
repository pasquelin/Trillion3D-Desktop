# The graphics card, its gate of the image and the end of a device

The module `gpu` opens one device per graphics card it uses and owns it alone. This page says
how the graph of an image reaches that device, in which order the nodes of the card run, what
happens to an image when the device ends, and the settings that bound an end.

## Reaching the device to build the graph of an image

Code outside the module reaches the device of the module by `t3dd_gpu::module_device(world)`,
which gives a weak reference: it never keeps the device alive. Whoever builds the graph of an
image does it at its service point, off the image:

1. raise the weak reference for the time of the construction;
2. take the **gate of the image** of the device, `GpuDevice::image_access()`;
3. make the case of the tapes of the output, `ImageTapesSlot::new(&access, kept_places)`, and
   the nodes of the card through the gate;
4. compile and bind the graph, hand it over;
5. let the strong reference go before the service point ends.

Between two service points, the builder holds only gates. A gate does not keep the device
alive: every task of an image enters it for the time of its work and leaves it as it ends.

`image_access` is refused with `gpu.device_unwatched` when the watcher of the device does not
run: never started, or ended as the device closes. Ask again only when `module_device` gives
another device.

**Naming a device.** Each device has a number, `DeviceId` (`GpuDevice::id()`): its number in its
module, the same number as the group of its images (`ImageAccess::group`). Two devices of two
identical cards have two numbers; a device opened outside the module draws a number of its own at
its opening, which no device of a module shares. A command says it as the number itself.
`t3dd_gpu::module_devices(world)` gives every device of the module with its number and a weak
reference, without reaching the device and without an allocation (`ModuleDevices`, one device
today); `module_device` gives the first.

### A device opened outside the module

A bench, a tool or a test that opens a device itself starts its watcher on a scheduler it
holds, then takes its gate:

```rust
device.start_watch_on(&scheduler)?;
let access = device.image_access()?;
```

Run each image to its end before you let the device go, and each compilation of a render graph
too: it enters the gate to ask the size of a resource. Let the device go on your own thread: nobody
is then inside the gate, and the device ends on that thread.

## The memory a resource takes

`GpuDevice::footprint(resource)` gives the bytes a texture or a buffer takes in a heap, and the
alignment of its offset, without making it. Ask it before you place resources yourself in a heap you
made (`create_heap`, then `create_texture` or `create_buffer` with a `Placement`):

```rust
let taken = device.footprint(ResourceDesc::Texture(&desc))?;
let offset = end_of_the_one_before.next_multiple_of(taken.align);
```

- Give the very description you create the resource by: another use may change its size.
- Call it off the image: it asks the driver.
- A description the card does not take is refused, with `gpu.invalid_description` for a size of zero.

## The nodes of the card, in their order

The graph of one output places, in this order:

| Node | What it does |
|------|--------------|
| the nodes that record | each takes the list from the case, adds its tapes, puts it back; the first one of the image takes it by `take_for_new_image` |
| `LendTapesTask` | lends the list to the device |
| `NativeEncodeTask` | encodes the tapes, in blocks, on the workers |
| `SubmitTask` | submits the batches to the card |
| `TakeBackTapesTask` | takes the list back, empties it, puts it back in the case |

A tape kept from one image to the next is added by `ImageTapesSlot::push_kept(&mut tapes, rank,
kept)`; once the list is emptied it comes back to the place of its rank, and the node takes it
again at the next image with `take_kept(rank)` instead of recording it again.

Read `ImageTapesSlot::last_outcome()` when the image returns:

| Outcome | Meaning | What to do |
|---------|---------|------------|
| `TakenBack` | the ordinary end | nothing |
| `Lent` | a node failed after the lend | nothing: the next lend takes the list back |
| `LendRefused` | a list of another output was lent: two images of one device overlapped | give every output of one device the group `access.group()`, so that its images take turns |
| `DeviceEnded` | the device was ending: the gate was closed | build the output again on the device the module holds now |
| `NoList` | the list was lost | build the output again |

### After a fault of a node

A list left lent by a node that failed after the lend is taken back, through the gate, by the
first node of the next image of the same output (`take_for_new_image`), or by its lend when no
node records before it. A list put back full by a node that failed before the lend is emptied by
that same first node. A node of the card that panics gives the lent list back itself, at once, so
that the other outputs go on. All three are counted in `image_tapes_recovered`; the kept tapes
return to their ranks each time. A list left lent by an output whose graph is gone is let go by the next lend of
any output, so that it never blocks the card. A case takes back only its own list:
`ImageTapesSlot::put` sends the list of another case back to its own case; only a list
without a living case is let go.

## One image at a time per device

A device encodes and submits one image at a time. Every output that draws on one device gives
the same group of images, `access.group()`: the conductor never has two images of one group out,
and the outputs of a group take turns. A second window on the same card waits for the image of
the first to come back from its graph on the processor (not from the card): at most one image of
latency more when both are due together.

## The end of a device

Every end of the module — its stop, a panic at its service point, the host dropped without a
stop — gives the device to its watcher. The watcher closes the gate first: a task that tries to
enter after that finds it closed and does nothing, and the image ends `DeviceEnded`. It then
waits for the tasks already inside to leave, writes its end, and only then lets the device go.
The device therefore never ends on a worker of an image, and the end never waits on the thread
of an image or of the conductor.

A task still inside past `gpu.device.image_exit_warn_ms` is said once in the journal (channel
`gpu`) and counted. A task still inside past `gpu.device.close_wait_ms` (a frozen worker) is not
waited for any longer: the device is kept until the end of the process, never ended under that
task, and counted (`image_exits_abandoned`, `devices_kept`). The stop of the host never waits
longer than that.

## What `gpu.status` says

What the strict verifier found is read with `gpu.validate.status`: see
[Checking the order of the work of the graphics card](gpu-validation.md).

| Field | Meaning |
|-------|---------|
| `image_gate.closed` | the gate is closed: the device ends |
| `image_gate.inside` | the tasks of an image inside the gate now |
| `image_gate.late_image_exits` | the closings whose wait passed `gpu.device.image_exit_warn_ms` |
| `image_gate.image_exits_abandoned` | the closings whose wait passed `gpu.device.close_wait_ms` |
| `image_gate.image_tapes_recovered` | the lists left by a fault, emptied back to their case |
| `image_gate.lends_refused` | the lends refused by `gpu.usage_mismatch`, two images of one device overlapping |
| `timing.places` | the places of the history of the ranges of timing of the card now, 56 bytes each |
| `timing.images_held` | the images that history holds now |
| `timing.capped` | `gpu.timing.range_history_bytes` cut the history: it reaches less far back than `gpu.timing.history_ms` |
| `timing.cuts` | the sizes of that history the ceiling cut since the device opened |
| `devices_kept` | the devices of the process kept until its end |
| `api_validation` | the validation of the graphics API (`gpu.validate.api`): `off` when not asked, `on` when in force, `needs_relaunch` when asked and the process was not launched with it |
| `declared_access_check` | the check of the declared accesses at each submission (`gpu.validate.declared_accesses`): `on`, or `off` when the project turned it off |

## The blocks of memory

Durable resources live in blocks the device opens as they are needed. The first block of a kind of
memory takes `gpu.heap.first_block_bytes` (32 MiB). Each next one doubles the largest open, up to
the largest size: a share of the budget, never past `gpu.heap.block_bytes_ceiling` (256 MiB). When
`gpu.heap.block_bytes` is set, every block takes that size. The empty blocks past one per kind of
memory go back to the system between two images; `gpu.memory.trim` gives that last one back too.
`gpu.memory.status` says the bytes of the blocks open and the bytes taken in them.

## The upload ring

The processor sends small blocks to the graphics card through the upload ring: one region per image
in flight, then the background regions. `gpu.memory.status` says its state under `upload`:

| Field | Meaning |
|-------|---------|
| `upload.regions`, `upload.region_bytes` | the regions of the images, and the bytes of a region |
| `upload.readable` | a shader may read the ring: the views of its regions are written |
| `upload.view_bytes` | the most bytes one view of the card names, as the card says it |
| `upload.switch_waiting` | the service points where a change of the ring waited for a background region in use |
| `upload.switch_refused` | the changes the card refused: the ring keeps its buffer |
| `upload.growth_held` | the service points where the budget of memory held a growth |
| `upload.growth` | where its size stands now: `settled`, `growing`, `held_by_budget`, `refused_by_card` or `at_its_largest` |
| `upload.growth_wanted_bytes` | the bytes of a region it wants and has not yet |
| `upload.growth_advice` | what that means and what to do, in plain words; absent when there is nothing to do |

A tape kept from an earlier image is encoded again by the images after it. Its pushed data go in the
region of the image that encodes it, never in the one that recorded it. Once the tape has a native form,
its pushed data are kept with that form: an image that submits it copies nothing and takes nothing from
the ring. A card without native forms (Metal, for now) encodes the tape at each image.

One view names one region. So a region never passes `upload.view_bytes`: a larger one asked by
`gpu.upload.bytes_per_image`, or wanted by a growth, is brought to that bound, and the journal
(channel `gpu`) says it once. The size of a region is also rounded up to the step of a view.

An upload a region has no room for is refused with `gpu.upload_full`, and the ring grows at the next
service points. When it cannot grow, `upload.growth` says why, and the journal says it once. The budget
of memory holds it: the memory of the card is almost full. Load fewer objects at once, or raise
`gpu.memory.critical_permille`; the ring grows by itself as soon as memory is free. Or the card refuses the buffer, or a region is as
large as it may be (send fewer bytes in one image).

A region starts small, whatever the memory of the card: at most
`gpu.upload.bytes_per_image_ceiling` (8 MiB), unless `gpu.upload.bytes_per_image` says its size. An
image that takes more than `gpu.upload.grow_permille` of its region makes the ring grow, before an
upload is refused. A single upload larger than a region is refused once, then the ring holds it; for
a background upload that large, set `gpu.upload.bytes_per_image`.

The views take cases in the resource table when the device opens: two per region, 8 with the default
settings, counted in `gpu.table.resource_slots`. A table too small refuses the opening with
`gpu.table_full`.

The ring grows in two service points. The first makes the new buffer. The next one, once the buffer
is resident, writes its views and changes the ring. The images in flight still read the old buffer:
it is given back, with its views, once the card passed them. No image waits. `gpu.memory.trim` brings the ring back to its setting by the same steps.

An image holds the change from the claim of its region until its submission. A region open ahead of its
image does not: it opens again in the new buffer. An image that starts at the very moment of the change
can be refused whole, before it records (`gpu.usage_mismatch`); the next one goes.

An image opens its own region when no service point did it since the card ended the image that held it:
call `hold_image_region(region)` after `claim_image_cases(region)`, before you record. It never waits.
When it gives `false`, the region is not open for the image, most often because the card still reads it:
do not record the image, keep the last one shown.

A node of the card that panics, at the encoding or at the submission, loses its image alone. The run
of the image fails with `gpu.node_panicked`, the journal gives the text of the panic, the region of the
image is given back, and the next image goes. When the panic comes while the image is sent, the card may
read that region: it is given back only once the card has ended everything sent before.

See [The tapes of an image](gpu-tapes.md) for the reading of the ring by a shader.

## A resource made ready asks for an image

When a service point of the module makes ready a resource an image may name (a texture whose
memory became resident, for one), the module asks the conductor for one image of every output,
at most once per service point. An editor at rest thus shows the resource without any other
event.

## The opening of a device

The preparation of the module opens its device on a thread of its own, `t3dd-gpu-open`,
whatever thread plays the preparation. That thread takes the higher of two classes: the class of
the work a person waits for, `task.waited_class` (`standard` by default, `prompt` under Windows), since a person waits
for that device — the first window of a game, a module switched on —; and the class of the
thread that plays the preparation, so that a launch the conductor helps never opens lower than
the conductor. The class taken from that thread is `critical` at most: the thread that opens is
never real-time. It is born at that class. The opening calls services of the system (the list of the cards, the
preferences, the compiler of the shaders) that serve it at the class of the thread that calls
them: a worker of service, kept at a low class so that the work nobody waits for costs little
(but under Windows, where it takes `prompt`), would otherwise hold the first window behind every
other program of a loaded machine.

Under Linux and Android the class is a niceness, and a thread cannot rise above the niceness of
the thread that made it without a right: the opening is then bounded by the class of the thread
that plays the preparation. The refusal is said in the journal, shown by `task.thread.list` and
counted by `task.status` (`threads_class_refused`), and the device opens at the class the thread has. Where the system does not
read a class back (Linux, Windows), a thread that plays the preparation and that the engine never
posed counts as `prompt`, the level a new thread starts at. Under Linux, from a worker of a low
class, the refusal is said at each opening, since each opening makes a new thread.

The thread lives only while the device opens. It takes one place of
`task.max_dedicated_threads` meanwhile, and the preparation waits for it to give that place back
before it starts the watcher of the device. A panic while the device opens interrupts the
preparation, as a panic on its own thread does; a stop asked before the opening refuses it.

## The pipelines: their ends, their giving back, the end of the loading

- **The end of a creation wakes who waits for it.** A thread watches the ends with
  `watch_pipeline_ends(wake)`; a module, which has no thread of its own, with
  `watch_pipeline_ends_for(requester)`: at each end the pipeline is put in the ring of the
  watcher (`gpu.pipeline.ends_per_watcher` places) and the point of service of the module is
  asked, with no lock and no allocation. `PipelineEnds::take` gives the ends since the last call,
  and says when the ring was full (then read the state of every creation you wait for, once).
  Nothing is read by a period.
- **Giving a pipeline back.** `release_pipeline(id)` makes every handle of before stale at once
  (`gpu.stale_handle`); the native object is given back by the queue of the retirements, after
  the last submission that may bind it, never in the middle of an image, and its memory leaves its
  account then. A pipeline whose creation failed has no native object: its place is free at once.
  It is refused with `gpu.pipeline_in_use` while its creation runs, or while a pipeline held
  names it as its fallback (give that one back first); with `gpu.retire_full` when the queue of
  the retirements is full.
- **Pipelines given back wake the watchers once.** At the next service point of the objects, for
  every pipeline given back since, each watcher is woken once, and `PipelineEnds::take_given_back`
  says it: a module then tries again what waited for a fallback freed or for a place in the table.
- **The end of the loading.** `mark_loading_done` is called by the module `gpu` itself once the
  first window of loading of the engine closes (see *Holding the window of loading* in
  `engine-core/modules.md`): every module that holds the window, `shader` among them, said it
  done first. It is read by a module with `loading_done()`, one load; it wakes the watchers of the
  ends too, so that a module reads it at once.

`gpu.pipeline.status` says, beside `asked`, `ready`, `pending`, `failed` and
`created_after_load`: `released`, the pipelines given back since the opening, and `retiring`,
those whose native object still waits for the card (their places free once it passed them).

## Settings

| Setting | Default | What it bounds |
|---------|---------|----------------|
| `gpu.device.image_exit_warn_ms` | 50 ms | the wait for a task of an image past which the closing says it; from the next closing |
| `gpu.device.kept_max` | 4 | the places of the box of the devices kept until the end of the process; past them the device kept last holds the oldest one, so that every device kept stays held. Read once, at the first abandon of the process: a change after it holds in the next process |
| `gpu.device.close_wait_ms` | `gpu.watch.hang_ms` | the wait of a closing, for the card and for the tasks of an image |

The full reference of the settings and of the commands is generated from the registries.
