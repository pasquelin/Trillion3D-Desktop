# The editor

The editor of the engine, the program `t3dd-editor` (crate `t3dd_editor`): a real window laid out
as the web editor of Trillion3D (its panels, its layout, its components and its words), that shows a scene of the engine's ECS
in 3D, drawn by the engine on the graphics card, under an interface composed on the processor, and
presented by the engine's module `present`. It runs on macOS; elsewhere the program says that it has
no display yet, and stops.

```sh
cargo run --release -p t3dd_editor
cargo run --release -p t3dd_editor -- --language fr --seconds 5 --snapshot /path/to/image.bmp
cargo run --release -p t3dd_editor --features self-test -- --self-test
```

Run from the terminal, the bar of menus of macOS names the program by the name of its file (`t3dd-editor`). To
see it named « Trillion3D » there (and in the dock), make its bundle in a folder of your
choice, kept out of git, then open the bundle:

```sh
cargo build --release -p t3dd_cli
cargo run --release -p t3dd_editor -- --app-bundle /path/to/folder
open "/path/to/folder/Trillion3D.app" --args --language fr
```

The bundle holds a copy of the program, the tool `t3dd` built beside it, which « Connecter une IA
(MCP)… » names, and the list of facts the system reads (`src/bundle.rs`); without that tool, it is not made;
nothing is written outside the folder, nothing installed. It has no icon of its own yet.

`--help` lists the arguments.

What floats (a menu, a submenu, a list, a bubble) is drawn in a window that lets what is under it
show, its layer not opaque: the surface with the rounded corners of a menu (10 points; a bubble 6),
one edge, and its own shadow (dropped by 8 points, blurred over 24, black at 55 %) in a margin
around it, its pixels premultiplied by their alpha up to the layer. The shadow of the system is
never asked: its dark ring made a second edge. The main window, the settings and the windows of
the editor keep an opaque layer.

`--events-log <path>` writes a journal of the events (`src/events_log.rs`), one line a fact, the
milliseconds since the opening first: each event a window gets from the system (named: `main`,
`menu`, `submenu`, `bubble`, `settings`, `picker`, a window of the editor, or `hidden window` for
one over the content hidden since, whose last events are told and then ignored, never taken for
another window's) — the pointer
entering and leaving, a button pressed or released, the wheel, a key with its modifiers, the focus
gained or lost, the window hidden or shown, a close asked, a size or a scale changed — the moves of
the pointer told in runs (the first, the last, their count); each row of the bar of menus of the
system, once when the system gives it back and once when the loop takes it; each turn of the loop
and what woke it; each command called (where from: a click, a key, a menu) and its answer; each
image of the main window (why it was drawn, how long it took, whether it was presented, or that it
was not composed because the window shows nothing); each window over the content opened, moved or
closed. The lines are written by a thread of their own: the window never waits for the disk.
Without the option nothing is written and nothing allocated.

The messages of the editor go to its stream of errors, and its measures to its standard output, each by
a thread of its own too: neither an image nor the close waits for the program that reads them. When that program is gone (`t3dd-editor 2>&1 | head -1`), the
messages are lost and the editor goes on. As it closes, the last messages have a second to be
written, whatever the limit of the close.

## What it shows

- **The header** (`src/shell.rs`, `src/readout.rs`): the mark, and at its end the readout of the
  engine, three figures parted by the rule of a bar, no glyph before them
  (« 120 FPS │ 7,1 ms │ RAM 375 Mio »): the images shown a second (never more than the screen
  shows), the time of the work of an image (a tenth always written) and the memory the program
  holds; the number of the first two in one colour, that of a warning when the time of an image
  nears the budget of an image shown and of a refusal past it, the units muted. By default the
  images a second are the last image's (one over the time since the image shown before it: no
  average); a click switches them to a mean over a window of time (`--readout-period`) and back,
  by the command `editor.readout.set`, the choice kept with the layout. The time and the memory
  are means over that window either way. At rest (nothing drawn since a period) no rate at all,
  the memory alone, the loop woken once for it, never again at rest. Only an image that drew the
  view counts: one of the interface alone (a hover, a click) writes no rate. Its bubble says each
  figure in a sentence: the way in force, the budget of an image shown, the share of it taken and
  where it goes; once two windows have sent their images to the graphics card at the same moment
  (all of them do as the screen wakes), a last sentence says what it cost: the images sent again,
  those put off to the next update of the screen, the most sent again for one image, and the
  images of the screen let go; the status bar says the images shown a second against the rate of the screen,
  and those late. The words are written again only when a figure as written changes; the memory
  of the graphics card is not read yet. Then the project, the scene and the settings. The menus are never drawn in the window: they are the menus of the
  system on every system (`muda`, `src/sysmenu.rs`; on macOS the bar of menus of the system),
  built from one table (`shell::MENUS`), each row a command of the registry. What the window of the
  system offers (full screen, minimize, close, quit) is not drawn again either: the full screen is
  the system's (the green button of the window), and the header has no button for it. On macOS the header is the bar of
  the title of the window (its three buttons at its start, its title hidden: the own header of `t3dd_platform`, no `unsafe`).
  Its band is the bar of the title, as high as the head of the window (`theme::header_band`): its
  line (a control high, one pixel higher where the room left is odd) with as much air under it as
  over it; the rails and the panels start right under. The module
  `system_ui` keeps the three buttons of the system on that line, in and out of full screen, their
  first one as far from the side as they are from the top (`src/own_header.rs`,
  [the header of a window](../gpu-and-display/window-header.md)). Drag the window by any place of
  the header where nothing is drawn. A double click there does what you chose in the settings of the
  system. With the module off (`module.system_ui.initial_state`, read when the editor opens), the
  buttons stay where the system puts them.
- **The two rails of icons**: on the left the « + » that makes a box, the palette, and at the
  bottom the files; on the right the tree, the properties, and at the bottom the log. A button is
  raised while its panel is open; a click opens or closes it.
- **The fields** (`crates/t3dd_controls/src/widgets/`, the controls of the style): the position of the entity chosen
  takes a drag (one step of undo when released), a click and the keys (Enter keeps, Escape puts
  back); in every field of text, Command-C copies and Command-X cuts to the clipboard of the
  system, Command-V pastes from it in place of the selection (`crates/t3dd_controls/src/widgets/clipboard.rs`, given the system's by `src/clipboard.rs`; a field
  of a number refuses a text that holds no number); in the main window Tab passes from a field
  typed in (a search, an axis of a vector, the value of a colour) to the next in the order of
  reading, Shift and Tab to the one before, turning round at the ends; in the window of settings
  it passes from the search to the fields of the page in their order, and in the window of a new
  document between the name and the folders, the field left validated; one walk for the three
  windows (`crates/t3dd_controls/src/widgets/tab_walk.rs`): a field alone keeps the keys, all its text selected, Tab
  held with Command, Control or Option walks nowhere, and in the window of settings Tab with no
  field typed in goes to the search (Shift and Tab, to the last field); the search of each panel keeps what holds its words (the tree, the palette, the lines of
  the properties, the folders), through the command `editor.filter.set`.
- **The panels** (`src/panels.rs`), each a rounded card with its line of title (its fold and its
  close): the palette « Placer des acteurs » (by category, a tile, a title and a line of help per
  row), the tree « Organiseur » (the scene, an icon per kind, an eye per row), the properties
  « Détails » (of the scene, or of the entity chosen: sections that fold, lines of property, fields
  of the axes), the files « Navigateur de contenu » (the folders of a project read from the disk:
  `--project`, by default `sample-project/` of the crate) and the log « Journal de sortie »
  (every command played and its answer).
- **The document** (`src/documents.rs`, `src/view_tools.rs`): its tab, and over the 3D view the column of tools and the bar
  beside it; the tripod of the axes and the readout of the camera at the bottom right.
- **The status bar**: the buttons of the low zone, the counts of entities.
- **The bubbles of help** (`crates/t3dd_controls/src/widgets/tooltip.rs`): once the pointer has rested on
  a control, a bubble says what the control does (else its name) and its shortcut in brackets;
  it goes when the pointer leaves, at a press, at a key. On macOS and Windows the system draws it, after
  its own delay ([the bubbles of help of the system](../gpu-and-display/system-tooltips.md)). Elsewhere, or with
  `editor.tooltip.host` at `own`, the editor draws it after a second, in a small window without a frame
  the pointer goes through.
- **The menu of a right click on a row of the tree** (`src/scene_menu.rs`): the row is chosen,
  and the menu opens under the pointer, a window of the system as every menu; its eighteen lines
  are those of the style, in its order. Rename, frame, hide or show, and delete play the commands
  below; the others are greyed, and the bubble of each line says what it does or that the engine
  has it not yet.

The scene at the opening is five entities of the ECS: Floor, Box, DirectionalLight, AmbientLight
and Camera, each with a kind (`editor.kind`) that gives its icon. The view draws a sky in a
gradient, the floor and the box, shaded by the direction of the directional light (from its
position towards the origin: moving it changes the shading). A swarm of boxes that move is a
command (`+` and `-`, or the menu Acteur).

The grid of the floor shimmers less as the camera moves. Each line is smoothed by a soft kernel, a
box of a pixel spread by `editor.chart.floor_line_softness` pixels (1 by default: a triangle two
pixels wide; 0 gives hard lines, up to 3 softer ones), which keeps the ink of a line whole wherever
it falls between pixels: a line that slides slowly changes smoothly from one image to the next.
What is left: a far line that moves by more than a pixel from one image to the next, when the
camera goes fast, still jumps; no kernel can smooth that. `editor.chart.floor_faintest` is taken
off every line, which fades to nothing without a step. With `editor.chart.floor_average_tint` (off
by default), the lines of a size that fade leave their average tint on the floor, which then keeps
its light as the camera comes closer or goes away, darker far away. All three are on the page
"view" of the window Settings.

**What the view shows, and which way it moves.** The page "view" takes off the grid of the floor
(`editor.chart.floor_shown`), the mark of the entities you chose (`editor.chart.chosen_shown`; the
handles and the rectangle that chooses stay) and the axes in the corner, with the place of the camera
(`editor.chart.corner_axes_shown`). All three show by default. With
`editor.chart.chosen_over_scene` off, what stands before an entity hides its mark. `editor.navigation.wheel_reversed`
turns the wheel and the slide of two fingers the other way. With
`editor.navigation.pan_moves_camera`, a slide moves the camera the way of your hand; without it, the
scene follows your hand.

**Who draws the view.** The engine draws the 3D view on the graphics card (its module `render`): each
entity that has a shape is a box of its size and its colour, seen from the camera of the editor. The
processor draws the view until the engine has an image of it with all the entities, on a machine
without a graphics card, while the module `render` is off, and past
`editor.chart.view_boxes_at_most` entities. The engine draws the grid and the
axes of the floor too, which the objects hide, then the outline of the entity chosen and the handles
of the tool, seen through the objects. Drag an arrow to move the entity along an axis of the world, a
ring to turn it about that axis, an arm to scale it along its own axis (the three axes by as much with
Shift): both views take the pointer at the same places. With the snapping on, a place and a scale land
on the steps of the bar of the view, and a turn goes by them. In the properties, drag the fields to do the
same: a point of the pointer turns by `editor.chart.rotation_drag_step` (1° by default) and scales by
`editor.chart.scale_drag_step` (0.01). Hold Shift for ten steps, or Option for a tenth of one
(`controls.look.fast_steps`, `controls.look.fine_share`). The inks of the handles are mixed as light is, so that a faint line may look a
little lighter than the processor draws it. Put `editor.view.drawn_by_engine` off to have the view
drawn by the processor; the change is taken at once. `editor.view.visible_capacity` bounds the
visible meshlets of this view alone; empty, it follows `render.cull.visible_capacity` as every view.
While the engine does not draw the view though it should, a card over the view says why and what to do;
the log says it once, and `editor.state.get` gives it in `view_undrawn`. What the engine refuses the
editor (a place among the sources of calls that another client holds) is asked again by itself, every
`editor.engine_host.ask_again_ms` (1000 ms by default): the view, the debugging, the main window.
While a step of the engine is under way, the view looks at it every `editor.engine_host.step_look_ms`
(4 ms).
The bars of tools and the mark of the axes lie over the view: it shows through their shadows, their round
corners and between the axes. [The panel of measures](../tools/debug-panel.md) (images per second,
memory) lies at the top right of the view: Window › Show › Engine statistics shows or hides it.

The engine draws with the packages of shaders of the project (`shader.package.dir`, in
`settings/project.toml`), sealed by the key the editor was built with (`T3DD_GPU_SHADER_TRUST_KEY`,
see [the shaders](../rendering/shaders.md)). Without them the processor keeps drawing the view. The
log of the editor says it once, with the package refused, why, and what to do. `shader.status` lists
every package refused.

**What the engine has not yet** (the other things to place, the lights and the camera as objects
of a renderer, the background and the sky, the surface things are put on, play and stop, the AI bridge) is drawn as the style draws it, dim, and does nothing; in the
menus it says « pas encore dans le moteur ». In the window of settings, the editor's own
settings (`editor.*`, `system_ui.*`) sit on the page their category names, a section a set under
its title. Most are taken at once: the theme (`system` follows the appearance of the system as it
changes), the density and the accent change the window as soon as they are chosen, and the chart
of the editor, the navigation, the readout, the depth of the history, the rate assumed of a
screen (the pace of the windows and, on a screen that tells no rate, the steps of the world and
the budget of the boundary from the next image on) and the full screen follow their values. A few take effect at the next opening, and say so
in their bubble: `editor.zoom` (each window of the editor takes it as it opens: its size, its
least size and the density of what it lays out) and `editor.swarm` (the world is made at the
opening),
`editor.window.open_maximized`, `editor.window.open_full_screen` (the full screen of the system, as `--full-screen`) and `editor.window.default_size_pt.*`, `editor.project.path`,
`editor.font.path`, `editor.present.images_in_flight`, `display_margin_ms`, `late_busy_retries`,
`busy_wait_most_us` and `close_wait_ms` (the ring of images, the margin of the threads of
presentation, how many times a thread woken late still sends an image again when another window
holds the queue of the graphics card, the longest a window sleeps waiting for that queue before it
tries again, the window that holds it waking it sooner, and the end of the device) and
`editor.view.bands`, `threads_most` and `bands_per_thread` (how the view the processor draws is cut and shared among the workers of the engine). Some lines
are greyed, and say why: the lines of a set the engine declares but the editor does not apply
yet, those the build fixes, and those only a platform or a scene sets; « Reduce motion », since the editor has no animation to reduce yet. The choice `system` of
`editor.tooltip.host` says why it shows none: Linux has no bubble of its own. With it, no bubble shows there but the readout's. `editor.unbuilt.list` lists all of them, each with what its line says,
answered at the next image. The history goes back to a step at a
click, and is forgotten once the person agreed.

## The actions are commands of the engine

The actions below are commands of the engine's registry (`t3dd_command`, module `editor`,
`crates/t3dd_editor/src/command.rs`), declared once with the registry's macros: choose an entity, make, remove, move,
name, colour, show or hide one, undo, redo, move the camera, take a tool, open or close a panel,
scroll the tree, choose a folder, sort the files, the full screen, the swarm, the pause, close. A
key, a button, a row of a menu or a gesture of the mouse calls it by its name
(`session::Host::call`); it is applied at the boundary of the next image on the session
(`session::Session`, which the registry reads as the world of its track); its answer is written in
the log. Every gesture that changes what the editor keeps is a command: what it keeps (the documents
open, the layout and its sizes, the sections folded, the lists, the fields of example, how far each
panel is scrolled, what the window of settings shows…) is written by the commands alone, and the
self-test fails when it changes with no command. A gesture shows its result at once and its command
keeps it at the next image (a handle or a scroll bar dragged sends one call an image). The one
exception: a gesture left half done when a world starts to be made (a value dragged, a handle
pulled, a colour picked) is put back on the world without a command (until a later step makes a
gesture a transaction the engine cancels). The window plays the commands at its boundary, and so
does a terminal, an agent (MCP) or a tool (UTCP): they reach the same commands by the entry point
of the host (see « From a terminal » below).

| Command | Plays |
|---|---|
| `editor.selection.set`, `.clear` | a click in the view or on a row of the tree; Escape |
| `editor.selection.add`, `.remove` | the same click with Shift (in the view) or Command: the object is chosen too, or no more. The last one chosen leads: it has the handles, and the properties show it |
| `editor.selection.set_all` | Command-A, Édition › « Tout sélectionner »: everything shown, at most `editor.chosen_most` objects (4096) |
| `editor.selection.set_to` | a click with Shift on a row of the tree: the rows from the object that leads to that one; those hidden between the two are left out |
| `editor.selection.set_within` | the rectangle drawn in the view (the left button alone in the profiles `select_and_fly`, `middle_orbit` and `always_fly`; with Control and Option in the others): what it touches, or only what it holds whole with `editor.navigation.rectangle_whole`; Shift or Command keeps what was chosen, Escape gives the rectangle up; let go out of the window, it ends where it left it. A program gives the sides in shares of the view, from 0 to 1 |
| `editor.entity.create`, `.remove` | the « + » of the rail, the cube of the palette, N; Delete, « Supprimer » of the menu of a row of the tree. A program may give the first `kind`, `position` and `name`, and reads the object made with its `entity`; it names the object to remove by `entity` or by `name`, else the one chosen goes |
| `editor.entity.get` | no button: gives a program the name, shape, place, angles, scale, size, colour and visibility of an object, named by `entity` or by `name`, else of the one chosen |
| `editor.capture` | no button: gives a program an image of the view of the scene as a PNG, or of the whole main window with `{"what": "window"}`, its longest side at most `editor.capture_side_most` pixels; it shows what every command before it did, and waits for the window to draw that and for the end of a resize, `editor.capture_wait_ms` at most, then says what to do; an agent of MCP receives it as an image; refused while the window is covered or put away, and for the view while another document is in front |
| `editor.mcp_config.copy` | « Connecter une IA (MCP)… » of the menu of tools: puts on the clipboard the entry an agent of MCP takes to reach this editor by the folder of its project |
| `editor.position.set`, `editor.entity.move` | a drag on an axis of the entity chosen (its moves, then one step of undo); the others chosen go with it, as far (`together`). A program sends `editor.entity.move` alone, with the new place: where the entity starts is read in the scene, and the move is one step of undo. `editor.position.set` sent alone is a whole step too; only the calls that say `"ongoing": true` make one step together, ended by `editor.entity.move` or by a call without it. A drag nobody ends is a step of undo too, and marks the scene changed. It stays one step when a program edits the scene meanwhile; when the program moves the same object by `editor.entity.move`, two steps stay |
| `editor.rotation.set`, `editor.scale.set` | a drag on a ring or an arm of the entity chosen, or the fields « Rotation » and « Échelle » of the properties. The angles are in degrees, about the axis x of the world, then y, then z; the scale is on each axis of the entity, 1 for its own size. An axis left out keeps its value. Each call is a step of undo; those that say `"ongoing": true` make one step together, ended by a call without it. With `together`, the others chosen turn around the entity named, or are scaled about it, in the same step |
| `editor.colour.set`, `editor.colour_shown.set` | the field of the colour in the properties: its picker, a window of its own (the colour shown as it changes, then one step of undo), or its value typed. `editor.colour_shown.set` sent alone is a whole step; only the calls that say `"ongoing": true` make one step together, ended by `editor.colour.set` or by a call without it. A colour shown and never given is a step of undo too, and marks the scene changed |
| `editor.visibility.set` | the eye of a row of the tree, the switch of the properties, « Masquer l’objet » or « Afficher l’objet » of the menu of a row |
| `editor.visibility.set_chosen` | H, the tool « Masquer » of the column, Fenêtre › « Masquer la sélection »: the entities chosen hidden, in one step of undo |
| `editor.entity_name.set` | F2 on a row of the tree, or « Renommer l’objet » of its menu: its name typed over, kept by Enter or a press elsewhere, left by Escape; or the field « Nom » of the properties of the entity chosen, kept by Enter, Tab or a press elsewhere |
| `editor.edit.undo`, `.redo` | Cmd+Z, Cmd+Shift+Z, Édition › Annuler, Rétablir: on the scene while it is the document in front; refused, saying why, while another document or the welcome is (their rows greyed, as while there is nothing to undo or redo) |
| `editor.history_step.set` | a click on a row of the history: the scene back, or forward, to it; its first row is the scene as it opened, or « Plus ancienne étape gardée » once older steps were forgotten past the room of the history |
| `editor.history.clear` | « Effacer l’historique » in the head of the history, once the person agreed in an alert of the system that says it cannot be undone (greyed, saying why, while it is empty); of the class that loses something for good (`destroy`), so that a call by name waits for a person's agreement too, and its plan and its line of the log say it cannot be undone |
| `editor.camera.move`, `.restore` | Option and a drag of the left button (it turns around what it looks at), Option and a drag of the right button, the wheel (closer); C |
| `editor.camera.move_around` | the same drag of an orbit, around the middle of what is chosen while the view shows it (`editor.navigation.orbit_selection`, on by default), or around what is under the pointer (`editor.navigation.orbit_pointer`, off by default): the point stays where it is in the view |
| `editor.camera_view.set` | Fenêtre › « Point de vue »: the camera looks at the same point from the front, the back, the right, the left, the top or the bottom; in the profile `middle_orbit`, 1, 3 and 7 of the keypad (with Command, the other side), and 4, 6, 8 and 2 turn by a step |
| `editor.camera_walk.set` | Fenêtre › « Marcher, pointeur capturé » (Shift-\` in the profile `middle_orbit`): the pointer is held, the mouse turns the head, the keys of the flight move, the wheel changes the speed; Escape, a button of the mouse, another window or another document in front ends it; asked while another window has the keys or another document is in front, it ends at once |
| `editor.camera.move_head` | a drag of the left button alone (it walks: up and down forward and back along the floor, left and right it turns its head), a drag of the right button alone (it looks around where it stands) |
| `editor.camera.move_across` | a drag of the middle button, or of Shift, Option and the left button: the view slides |
| `editor.navigation.list` | nothing changes: the profiles of the navigation, the one chosen, what each press does and the keys each changes. `setting.set` on `editor.navigation.profile` chooses one for the session, and `setting.save` keeps it for the next opening, as the list « navigation » of the column of the view does; `editor.navigation.custom_orbit`, `custom_pan`, `custom_dolly`, `custom_left_drag` and `custom_fly` set the profile `custom` |
| `editor.shortcut.list`, `editor.shortcut.restore` | the page of the shortcuts: the keys of every action (`keys`, as `editor.shortcut.set` takes them; `shown`, as the menus write them: on a French keyboard the way forward is `W` in the first, `Z` in the second); its button that puts back the keys of the profile |
| `editor.camera.step` | while a button holds the drag (the left, or the right alone), the shortcuts of the flight (by default W or ↑ forward, S or ↓ back, A or ← left, D or → right, E up, Q down; others on the page of the shortcuts, read by the place of the key on the keyboard whatever the layout types there, with Option or Shift held when that is not the key of the boost), the key of `editor.navigation.boost_key` held faster (Shift by default, or Option; a press during a flight starts no other gesture, Option held or not), never with Cmd or Control, and a way is never given the key of the boost, at the speed of the camera; out of it these letters are not the camera's |
| `editor.camera_speed.set` | the list « vitesse » of the bar of the view: the speed of a flight and of a walk |
| `editor.camera_target.set` | Enter on a row of the tree, or « Cadrer la sélection » of its menu: the camera frames its entity |
| `editor.camera_target.set_chosen` | F, in the tree or in the view, Fenêtre › « Cadrer la sélection »: the camera frames all that is chosen (with none chosen, or another document in front, F does nothing, as Delete) |
| `editor.tool.set` | the tools of the column: `choose` (V), `move` (G), `rotate` (R), `scale` (S). In the profiles `walk_and_fly` and `select_and_fly`, W moves, E turns, R scales; in `always_fly`, ⌘1 chooses, ⌘2 moves, ⌘3 scales, ⌘4 turns, for S flies back there |
| `editor.snapping.set` | the magnet of the column, M, Fenêtre › « Magnétisme »: the handles go by the steps of the bar of the view, or freely; a command always goes exactly where it says |
| `editor.panel.set` | the rails, the status bar, the close of a panel, the menu Fenêtre |
| `editor.scroll.move` | the wheel or the scroll bar of a panel: the tree of the scene (without `panel`), the palette, the properties, the game setup, the quality, the generation, the log (down to older lines), the history (back from its end), the list, the tiles and the column of folders of the file browser, the tiles of a library (the column and the welcome past the panels); each place stops at its end as last drawn, and a place whose end is not known yet goes no further down than `editor.scroll_unknown_most` lines |
| `editor.folder.set`, `editor.sort.set` | a row of the files, their order |
| `editor.document.open`, `.set_chosen`, `.close` | a recent document of the welcome (its card's button, a double click on its tile), Fichier › Documents récents; a tab chosen in the band or in the list of its overflow; the cross of a tab. `.close` of the scene with changes not saved is refused (`editor.unsaved`) unless `discard` forgets them: the file of the scene is then read again |
| `editor.layout.size.set` | a handle between two zones dragged: the width of a column or the height of the low band in points, from `editor.chart.column_least` to `editor.chart.column_most` (8 192 by default, never under the least), or the share of two halves within `editor.chart.split_range`; past them, refused (`editor.bad_size`) |
| `editor.fold.set` | the chevron of a section, the button of a head that folds or opens everything, the head of a category of the palette, the head of the recent documents of the welcome (`panel` past the panels) |
| `editor.view_tool.set` | a line of a list of the bar over the view: the mode, the field of view, the steps of the grid, of the angle, of the scale |
| `editor.files_view.set` | the grid or the list of the file browser, the side of its tiles: 0 for the side of the chart, else from `controls.look.tile_least` to `controls.look.tile_most` points (refused past them, `editor.bad_size`); the slider of the tiles keeps within them at any density. The choice is kept with the layout, as is what the log shows |
| `editor.recent_project.remove` | « Remove from the list » of the window of the projects: the project leaves it and File › Projets récents, no file removed; a folder that is gone stays, greyed, until then; refused for a folder not among them (`editor.unknown_name`) |
| `editor.collection.create` | the « + » of the collections in the column of folders; refused (`editor.full`) once `editor.collections_most` collections are kept |
| `editor.field.set` | a list of a panel that carries no setting, a field of a file, the model of the generation, the category of the palette, the kind and the template of a library, a field of a form validated, the lock of an axis of the position |
| `editor.project.open` | the row « Ouvrir un projet » of the chooser of the project and File › Ouvrir un projet… (⌘O), which show the system's box of folders; a row of File › Projets récents, the projects opened, the most recent first, at most `editor.recent_projects_most` (16 by default), kept from one opening of the editor to the next: the folder of a project, read away from the images; then the scene closes, the engine of the project before stops and another starts on this one, the editor and its windows staying open (see « Open a project » below). Refused while the scene has changes not saved (`editor.unsaved`) unless `discard` forgets them, and while another project opens (`editor.changing_project`); a folder that cannot be read is refused in the log, the project before staying open; once read, the window alone says it with `opened` (any other folder said read is refused, `editor.not_read`): the project comes first among the recent ones, and the folder chosen and the scroll of the browser start again |
| `editor.project.create` | the page « New project »: `name`, `folder`, `template` (`empty`), and `tab`, `window`, `discard` as `editor.project.open` takes them: the project is made whole, then opens; the answer is `pending`, `editor.project.get_change` says the end. Refused for a name no system takes (`project.name_invalid`) and for a folder that holds something (`project.already_exists`) |
| `editor.project.close` | File › Close Project, the line of the menu of the project and the button that closes the main window: the scene closes, the engine stops, the window of the projects shows. Refused with changes not saved (`editor.unsaved`) unless `discard` forgets them, and without a project (`editor.no_project`); the answer is `pending`, `editor.project.get_change` says `closed`. With other tabs, the one beside takes its place. `folder` closes a tab not shown, at once |
| `editor.project.open_next` | Option+Cmd+Right shows the project of the next tab, Option+Cmd+Left that of the one before (`back`): the same change as `editor.project.open`; refused with one project alone |
| `editor.project.list` | the list and the search of the window of the projects: the name and the folder of each project opened before, the one open, those whose folder is gone, and the folder of the project of example |
| `editor.project.open_files` | « Show the folder » in the window of the projects: the folder of a project opened before, shown by the system |
| `editor.project.get_change` | nothing in the window: the view and the status bar say it; where the change of project asked last is (`state`), the number of the call that asked it (`invocation`), the folder asked, the one whose engine served last, whether an engine serves, and why the project did not open: the text, its code, the file with its line and column, and what to do |
| `editor.settings.open` | Cmd+,, the gear of the header, Fichier › Réglages; with `page`, Aide › Raccourcis and `--settings`; a page chosen in its list and a search typed keep themselves by it; with `name`, the line of a setting: its page, scrolled to it, the focus on it; asked again while open, the window comes to the front, unless `in_place` (what the window asks of itself) |
| `editor.scene_root.set` | the chevron of the root « Scène » of the tree, Right and Left on it |
| `editor.folder_branch.set` | the chevrons of the collections and of the project in the column of folders of the file browser, Right and Left on them |
| `editor.swarm.add`, `.remove`, `editor.world.pause`, `.resume` | `+`, `-`, P |
| `editor.fullscreen.set` | no control of the window: the full screen is the system's (the green button of the window); the command is in the registry for the terminal to come |
| `editor.app.close` | Quit of the menu of the system; Cmd+Q; the red button of the window. Refused while the scene has changes not saved (`editor.unsaved`), unless `discard` is given: the window asks first (see « The file of a scene »). A saving not finished is waited for: if the disk refuses it, the editor stays open and the log says why; `unwaited` closes without waiting for it (`discard` too when the scene has changes not saved), and the saving may then be lost |
| `editor.app.cancel_close` | Cancel of the question asked while the close waits for the disk: the close is given up, the saving goes on |
| `editor.scene.open` | a double click on a scene in the file browser; `--scene` at the launch: the file of a scene, in the folder of the project unless its path is absolute. Refused while the scene shown has changes not saved (`editor.unsaved`) unless `discard` forgets them, for a file that is no scene (`editor.not_a_scene`), when no file is named (`editor.no_name`), and for a file out of the folder of the project (`editor.outside_project`, `..` and links resolved) |
| `editor.scene.save` | File › Save, Cmd+S: the scene into its file; refused for the scene of example, which has none yet (`editor.no_file`): the window then asks for one. Asked while the editor closes, it answers once the file is written, or why it is not (`editor.not_written`) |
| `editor.scene.save_as` | File › Save the scene as…, Shift+Cmd+S: the system's box, open on the folder of the project, names the file; refused for a file out of the folder of the project (`editor.outside_project`, `..` and links resolved): nothing is written |
| `editor.scene_file.restore` | nothing of the window: with the `save` given by `way_back` of a saving, the version this saving replaced goes back into the file. The version it replaces is kept in turn, and its own `way_back` undoes it. The scene shown does not change: open it again to see the version put back |
| `editor.scene.get` | nothing of the window: its file, its name, whether it has changes not saved, its entities, the savings not yet written |
| `editor.rescue.get` | nothing of the window: the rescue copy offered, the file of its scene, whether that file changed since, whether it is offered without its lock (`unlocked`, a disk that keeps none); refused when there is none (`editor.no_rescue`) |
| `editor.rescue.restore` | Restore, in the question of a rescue copy: its scene is shown with changes not saved, its file written only when you save. Refused without a copy (`editor.no_rescue`), and while the scene shown has changes not saved (`editor.unsaved`) unless `discard` forgets them. Called by a program or a terminal, a scene out of the project is not saved in its place until you agree to it: its first saving is refused, and asks you |
| `editor.rescue.remove` | Delete the Copy, in the same question: this cannot be undone; refused without a copy (`editor.no_rescue`) |
| `editor.rescue.get_kept` | nothing of the window: the rescue copy written while you work, whether it holds every change, and why the last one was refused |

A command that changes or closes something says in its answer how to undo it (`way_back`, see
[Undo what a command took away](../commands-and-automation/commands.md#undo-what-a-command-took-away)):
an edit of an object by `editor.edit.undo`, a scene or a project left by the command that opens it
again, a shortcut by `editor.shortcut.set` with the keys of before, a saving by
`editor.scene_file.restore`. When changes not saved were forgotten (`discard`), the answer says so:
nothing brings them back. A saving keeps the version it replaces in `.t3dd/backup`, beside the scene
(`editor.scene_file.copies_kept` says how many). `editor.scene_file.restore` knows the savings made
since the editor started; for an older one, copy the file of `.t3dd/backup` back.

The keys of a command are written once, in `src/command.rs`: the menus of the system, the tooltips
and the page of the shortcuts read them there; each row, key and button names its command by the
constant the registry's macro makes, never by a text, and a test resolves every one of them by the
registry. An action a key plays has a name, that of its command, and a variant where two play the
same (`editor.camera.step:forward`, `editor.tool.set:move`): `editor.shortcut.set {"action":
"editor.edit.undo", "slot": 0, "keys": "⌘U"}` gives it keys (a digit of the keypad is written
`Num1`: it is another key than the `1` of the row of the letters), and the file of the shortcuts
(`shortcuts.txt`, version 2) writes the name; a file of the version before, which wrote a number,
is still read. A row the engine cannot play yet keeps its key for
itself (L the space of the handles, O, H with Option, the digits of
the bookmarks): no other command plays it. Where a key goes follows the hand (the zone pressed
last): Delete, F, H and Escape, which act on what is chosen in the scene, play from the view and
from every panel of the scene (the tree, the properties, the log…), never from the file browser
nor the library, which keep them; the letters of the tools, the flight and the keys of the swarm
play only from the view; Cmd+Z, Cmd+, play from everywhere. A press in the view, its bars or the
band of the tabs gives the hand to the document, one in a panel to that panel; a button of a rail,
of the header or of the status bar gives it to the editor of the scene (Delete still plays; the
letters of the tools and the flight wait for the next press in the view). Backspace removes what is
chosen as Delete does, from the same places, and Cmd+Z gives it back.

Undo keeps `editor.history.depth` edits (64 by default; `--history` writes it for the session). A world made again (the swarm) carries over the
entities that do not move, under new handles (the plan of `editor.swarm.add` and `.remove` says what is lost): their edits are kept; those of the boxes of the swarm
are forgotten, and the editor says how many.

## From a terminal

The editor has one registry of commands: the one of the host of the engine it carries. Its own
commands (`editor.*`) are written in it beside those of the engine (`setting.*`, `command.*`…),
and the entry point of the host, the module `link`, opens once the window holds the track of its
commands,
when that module is on: `module.link.initial_state` says it (on by default in development, off by
default in a shipped profile); off, nothing opens and nothing runs for it. A terminal, an agent
(MCP) or a tool (UTCP) reaches both by that one entry point, as it reaches any host:
`t3dd editor state get`, or `t3dd call editor.state.get` (with `--attach <pid>` when several hosts
answer), says what the editor shows and holds now — the entity chosen, the tool, the document in
front, the readout, the window of settings and its page.
`t3dd call command.list --args '{"domain": "editor"}'` lists the commands of the editor. A call
from a terminal is played at the boundary of the next image of the window, as a key is: the window
wakes for it, and draws nothing more when nothing changes. The status bar says whether that entry
point serves: « AI: bridge on » while a terminal or an agent can reach the editor, « AI: bridge
off » otherwise (no host, the host still starting, its entry point switched off or stopped). Once
you accepted an agent for the session, it says « AI: session approved ✕ »: click it to take that
approval back, and the agent asks again for each change. It also ends when another project opens.

Not yet: the events of the editor (a choice, the scene, the layout, the document changed), the list
of the windows, the layout read and applied, the history listed, a capture of another window than the
main one and the export of a
session come in later steps; the log of the engine does not yet write who called each command.

## The file of a scene

The editor opens and saves the scenes of a project. A scene is a file of the engine's format
(`*.scene.toml`, `format = "t3dd.scene.v1"`): each entity of the view is an object of it, with its
stable identity, its name (« Box 3 ») and its components `editor.position`, `editor.tint`,
`editor.kind`, `editor.extent`, `editor.visibility`, `editor.rotation` and `editor.scale` (a file
without the last two gives its entities not turned, at their size). The boxes of the swarm, which move, are a
measure and are never saved.

- **Make a project**: File › New Project (⌥⌘N), « New project… » in the menu of the project, or the
  button of the window of the projects. Type a name, choose the folder that holds it with Browse…,
  then Create, or Enter. The editor makes a folder of that name, with a folder for each kind of file,
  an empty first scene (`Scenes/Main.scene.toml`), its settings, and its files for git
  (`.gitignore`, `.gitattributes`; `project.vcs.prepare` turns them off). The project then opens. The
  folder proposed is the one of your last project, or `editor.project.new_folder`. A name no system
  takes is refused as you type, with the reason. A folder that holds something is never written: the
  page comes back, your words kept, and says why. It comes back too when you cancel a question that
  follows Create. A project is made whole or not at all. Only the
  template « Empty » makes something today; the others stay in grey. A program uses
  `editor.project.create` with `name`, `folder`, and `tab` or `window`; without an editor,
  `t3dd project create`.
- **Open a project**: File › Open a project… (Cmd+O), the chooser of the project in the header, or
  `--project <folder>` at the launch. The file browser lists its folders, then its scenes (every
  `*.scene.toml` under its folder, hidden folders passed over, `editor.scene_file.most_listed` at
  most). With another project open, the editor asks first what becomes of changes not saved. Its
  windows stay; the view says « Closing the previous project… », then « Opening the project… »,
  while one engine stops and the next starts. If the project does not open, the editor stays open
  without an engine, says why, and offers to try again, to go back to the previous project or to go
  on without an engine. A file of settings of the project that cannot be read at all
  (`settings/project.toml`, a platform, a profile) is such a failure: the project never opens on the
  default settings in its place. The question names the file, the line and the column; correct the
  file, then try again. The editor does not change it. A file that a newer editor wrote is not
  damaged: the question says to open the project with that version. The same holds for the project
  of `--project` at the launch. One wrong line, or a damaged file of your own settings, stops
  nothing: the log of the editor says what was left out. If a file or the folder cannot be read (no
  right to read it, a folder that is gone), the editor gives its whole path and why, in your
  language, and the project before stays open when only the folder was read. Opening the project
  already open only reads its folder again.
- **The window of the projects**: it shows at the launch when no project was opened before (or
  always, with `editor.project.at_launch`), when a project closes, and by « Manage projects… » in the
  menu of the project. Type to search, choose a project, then Open (Enter), In a new window, Show
  the folder or Remove from the list, which deletes no file. A right click on a project gives the
  same four in a menu; a grey line says why under the pointer. A folder that is gone stays in grey and can only
  leave the list. Closing this window without a project open quits the editor; Escape only empties
  the search.
- **Close a project**: File › Close Project, or the button of the main window. The editor stays open.
  Quit (⌘Q) quits; `editor.project.confirm_quit` asks first, even with everything saved.
- **Open a second project**: the editor asks where: in a tab, in a new window or in place of the one
  open. `editor.project.open_second` keeps the answer. Where the system cannot show the question
  (Windows and Linux for now), the project opens in a tab. The menu of the
  project in the header lists the projects opened before.
- **Projects in tabs**: the header shows a tab for each project once two are open. Click a tab, or
  press ⌥⌘→ and ⌥⌘←, to go from one to another. Each comes back as you left it: its scene, its changes
  not saved, the edits to undo, the choice, the camera and the panels. A dot marks changes not saved.
  Only the project shown has an engine. With work under way, the editor asks: Finish First, Stop the
  Work, or Cancel. A program uses `editor.project.open` with `tab`, `editor.project.open_next`,
  `editor.project.close` with `folder`, and reads `editor.project.list`.
- **Open a file**: File › Open File… (⇧⌘O). For a scene outside the project, the editor asks: the file
  alone, or its folder as a project. `editor.project.outside_file` keeps the answer. A program passes
  `outside` to `editor.scene.open`: you are then asked each time, whatever answer is kept. On a system
  that cannot show the question, the file you choose opens alone; the file a program names stays
  closed. The log says so, and what to do.
- **Drop it on the window**: drop the folder of a project, or a scene, on any window of the editor. It
  opens as by File › Open Project… or File › Open File…, with the same questions. Drop one item at a
  time. The log says what does not open. A program uses `editor.project.open` or `editor.scene.open`.
- **One project runs at a time**: the last window chosen. The other keeps its last image and says it
  is paused; click in it to resume. A hidden window pauses too (`editor.project.pause_out_of_sight`),
  and its title says so. A window that crashed pauses no other. A window seen without the focus draws `editor.project.unfocused_rate_hz`
  images a second, its world keeping its step; a run that measures, or writes `--events-log`, keeps them
  all. `runs`, in the answer of `editor.project.get_change`,
  says which.
- **Open a project from a program**: `editor.project.open` answers `pending` at once, and
  `editor.project.get_change` says where the change is: `reading`, `stopping`, `starting`, then
  `ready`, or `failed` with its `error`. When the engine refused the project, `error_code` gives the
  code (`engine.file_refused`, `engine.project_unreadable`), `file`, `line` and `column` the place
  to correct, and `remedy` what to do. The link of the program is cut while the engine changes, and
  the next engine opens another, with another token. `t3dd` (terminal, MCP, UTCP) attaches again by
  itself and answers at the end: `done`, or `host.project_not_opened` with the reason, the remedy
  and the name of the command that gives the file and the line. Past `cli.call_timeout_ms` it gives
  the `pending` answer; read `editor.project.get_change` then. When its `invocation` is not the
  number your answer gave, another project was asked since. While a box of the system about the
  scene is open, or a world is made, the change waits: `reading`, and `waits_for` says `box` or
  `world`. With changes not saved, a call with `discard` waits for your approval, whatever way it
  comes by; so do `editor.scene.open`, `editor.document.close`, `editor.app.close` and
  `editor.rescue.restore`. The alert says first that the changes will be lost. An approval given to
  an agent does not pass from one engine to the next. The values in Trial of the settings go with
  their engine too, except one thing: the scopes you took back from the agents while an engine
  served (`link.grants`, `link.confirm_classes`) stay taken back until you give them again. A scope
  you added is not passed on.
- **Open a scene**: a double click on it in the file browser (`editor.scene.open`), or
  `--scene <file>` at the launch (`editor.scene_file.open_at_start` for the session). Without one, a
  project opens on `Scenes/Main.scene.toml` when it has it; one that cannot be read leaves the scene
  of example, and the file as it is. The file is read away from the images; its entities then show in the tree of the scene and in the view, the
  history starts empty. A file that cannot be read is said in the log, and the scene shown stays.
- **Change it**: place, move, remove, rename, colour, show or hide, as before; each change is a step
  of undo.
- **The mark of changes not saved**: the dot after the name of the scene in the header and on its
  tab, and the dot in the red button of the window (macOS). It falls once the scene is written, and
  comes back with an undo past what was written; an undo back to it makes the scene saved again.
- **Save**: File › Save (Cmd+S) writes the scene into its file; the scene of example, which has no
  file, asks for one first. File › Save the scene as… (Shift+Cmd+S) writes it into another file,
  which becomes its file once written. The writing is safe: into a file beside it, synced to the
  disk (`editor.scene_file.durable`), then renamed over it: a crash or a cut of the power never
  leaves a file half written. Whatever the editor does not know in a file (a component of another
  module, a comment, an object without a place) is written back as it was read.
- **Before closing**: closing the tab of a scene with changes not saved, opening another scene, or
  quitting asks Save, Don't Save or Cancel (`editor.scene_file.ask_on_close`; off, it is saved without asking, then closes, as macOS does). Don't Save forgets the changes: the file is read again.
- **While closing**: the editor waits for the savings not finished, unless you close without waiting, and can still be used. After
  `editor.scene_file.close_notice_ms` (2 seconds by default), or when you quit again, it says that
  it waits for the disk, and asks Wait, Close Without Waiting or Cancel. A change made while it
  waits is never forgotten: the editor asks again before it closes.
  It waits `editor.scene_file.close_wait_most_ms` at most (30 seconds by default; Wait begins it
  again), then closes without the disk and writes each saving not finished in its journal of the
  events. That limit is for the whole close. Its last part, `editor.scene_file.rescue_wait_most_ms`
  (8 seconds by default, half of the limit at most), is kept for what the editor writes as it ends: the rescue copy, your
  layout, your shortcuts, the projects opened, the stop of the engine. It follows
  `engine.stop.user_files_budget_ms` and `editor.engine_host.stop_margin_ms` by itself; if you write
  it lower than they need, the log says so. Close without waiting waits for that part alone. A
  graphics card that answers no more never holds the close past the same limit: the journal says
  it. `editor.present.close_wait_ms` can only make that wait shorter.
  The file of the scene holds all of what it held, or all of the new scene. A change made
  after the last saving asked is never dropped: the editor asks about it instead.
- **Rescue copy**: when the display of the main window fails, the editor must close. If the scene
  has changes not saved, it first writes a copy of the scene in the folder `rescue`, beside your
  preferences, never in the project; the file of the scene is not touched. It does the same when it
  closes before a saving is finished. If the disk finishes that saving after all, the copy is
  removed and you are not asked.
  It does the same when the system asks the editor to stop (`kill`, Ctrl+C in its terminal, a terminal
  closed): it closes in order and asks nothing, as nobody may be there. `engine.stop.system_signals`
  off leaves the signals to the system, which ends the editor at once, with no copy. A second signal
  ends it `engine.stop.second_signal_exit_ms` later at most. Only when there is no folder for the copy does
  the editor ask you instead, at each signal: it then ends once you answered. The command `engine.stop` stops the
  engine alone: the editor stays open.
  The next time you open
  the project, it asks: Restore, Delete the Copy or Later. It says so when the file of the scene
  changed since the copy. A scene restored is marked as changed, and the copy stays until you save
  it. With `editor.scene_file.rescue_offered` off, no copy is offered: it stays in its folder, and is
  offered the next time you open the project with the setting on. A damaged copy is never offered: it is put aside, its name ending in `.unread`, and the log
  says why. A copy larger than `editor.scene_file.most_bytes` stays in its folder: the log names that
  setting, and the copy is offered once the setting lets it be read.
- **Rescue copy while you work**: an editor killed by force (`kill -9`), a crash or a cut of the power
  loses little. While a scene has changes not saved, the editor writes its rescue copy every
  `editor.scene_file.rescue_every_s` (30 seconds by default, 0 for never). Each project open in a tab
  has its own. The file of your scene is not touched. Open the project again: the same question asks
  Restore, Delete the Copy or Later. The copy goes once you save, or agree to lose the changes. If the
  disk refuses the copy, the log says it once: save your scene. A large scene is read a part at a time
  (`editor.scene_file.rescue_objects_a_turn`), so that no image waits.
- **A secondary window that fails** (the settings, a panel taken out, a menu): it closes alone, and
  the log says which and why. Open it again to get a new one.

A saving keeps a copy of the version it replaces: `editor.scene_file.copies_kept` says how many
(10 by default, 0 for none, 100 at most). They lie beside the scene, in `.t3dd/backup`, the oldest
dropped. A copy that cannot be kept (a folder that refuses it, a full disk) does not stop the
saving: the scene is saved, and the log warns you and says why.

When another program, or another window of the editor, wrote the file since you opened or saved the
scene, the saving always keeps a copy of that version, even with 0 copies asked, and the log says
where. If that copy cannot be kept, nothing is written: save the scene under another name.

The settings: `editor.scene_file.durable`, `.ask_on_close`, `.close_notice_ms`, `.close_wait_most_ms`, `.rescue_wait_most_ms`, `.rescue_every_s`,
`.rescue_objects_a_turn`, `.most_listed`, `.most_walked` (the
entries the walk of a project visits at most; each folder it reaches is read whole and sorted
first, so that the cut is the same on every machine, and no folder is read past it), `.most_bytes` (a larger
file is refused, never read) and `.open_at_start`, on the page « General » of the window of
settings.

## At rest it draws nothing

An image is composed only when something asks for it (EX-2, EX-3): an input, a command, a world made
on its thread, a change of the window. While the swarm moves, a world is being made, or a key of
the flight is held, the view is drawn image after image; that demand has its reason
(`Running::live_reason`) and ends with it. That the loop at rest asks no image is not measured yet:
its proof is the bench of the editor at rest, still to write.

## Words and languages

Every word the window shows is in one table (`src/labels.rs`), in the fifteen languages of the web
editor; `--language` chooses one, by default the language of the system. The words are those of
the web editor; the names of the code are ours.

The letters come from the fonts of the system, then from the fonts the editor ships: Noto Sans for
Latin, Greek and Cyrillic, Arabic, Devanagari, the signs, Chinese, Japanese and Korean, under the licence OFL-1.1.
The fifteen languages are read on a machine whose system has none of their letters. A font shipped is
read the first time a letter of it lacks, and never before; the one the language of the window needs is
read before the window draws in it. The signs of the keys Enter, Tab, Page Up and Page Down are drawn as
⮐, ⭾, ⎗ and ⎘ where no font has ↩, ⇥, ⇞ and ⇟.

- `controls.text.shipped_fonts` says when they draw: `after_system` (the default), `before_system` for a
  text that is the same on every machine, or `off`.
- Chinese, Japanese and Korean write the same ideographs in different forms. The language of the window
  chooses them. `controls.text.han_fallbacks`, `japanese_fallbacks` and `korean_fallbacks` name the
  families of the system asked first; without any, the font shipped for the language draws.
- The ideographs are shipped in the regular weight alone: a bold title is not bolder in them.

A letter can still lack: a file named in Thai, for example. A box is drawn in its place, and a card over
the 3D view says which writings lack and what to do. Press in the view to put the card away while it shows.
The log keeps the line, and `editor.state.get` gives it in `letters_lacking`.

A game takes the fonts by the module `fonts`: add `t3dd_fonts` to its dependencies, with the features of
the writings it uses (`latin`, `arabic`, `devanagari`, `symbols`, `chinese`, `japanese`, `korean`). A game without
that dependency holds none of their bytes.

## What is of the engine, what is not

Of the engine: the loop, the windows, their children and the events of the system (`t3dd_platform`), the maths of the view (`t3dd_math`),
the ECS of the scene (`t3dd_ecs`, with the reflection its components carry, `t3dd_reflect`), the
registry of commands (`t3dd_command`), the host of the engine (`t3dd_engine`), which the editor
starts on the project it opens and whose registry of settings the window of settings reads and
writes, its conductor of images, whose module `window` runs the loop of the editor (`window.list`
shows every window of the editor: the main one, the settings, the palettes, a menu or a bubble of help
while it is open; `window.set` moves one, the main one too, gives it a size, never under its least, or the
focus; while a window fills the screen, its place and its size are refused; `window.destroy` asks the editor
to close it, as its button does; a menu and a bubble, which have none, stay the editor's to close, and
`window.destroy` is refused for them; it is refused for the main window too, which `editor.app.close` closes
with the editor, saying first what is not saved; the title and whether a window is shown stay the editor's;
`window.get` says each change refused and why), and the bridge to Metal. Not of the engine: the image
of the interface, drawn on the processor;
the panels and their pieces, the text and the icons, the editor's own (the engine has no interface
nor rendering of text yet); the icons are glyphs of the web editor, the outlines of Material Design
Icons 7.4.47, filled by their coverage (`crates/t3dd_controls/src/icons.rs`): each icon is the glyph the web draws for
the element its documentation names, but where an icon also serves another element, that element
may still show another glyph than the web's, until a later task gives it its own. The values of
the editor itself are settings of the engine's registry, shown in the window of settings: its
behaviour (`editor.*`: the history, the readout, the bubbles of help, a click, the wheel, the
window, the project, the font, the presentation, the view, the measures, the navigation and the
camera), its appearance (`editor.look.theme`, `.density`, `.reduce_motion`, with the accent of the
controls, `controls.look.accent`), its chart (`editor.chart.*`, `editor.chart_light.*`,
`editor.chart_compact.*`) and those of the module `system_ui`: the header of its
window (`system_ui.buttons.*`, `system_ui.header.*`, `system_ui.full_screen.*`), the menus
(`system_ui.menu.*`, `system_ui.app_menu.*`), the alerts and the boxes of files (`system_ui.os_dialog.*`) and the notifications
(`system_ui.notification.*`) of the system, and the lists and bubbles over a window
(`system_ui.popup.*`, which the lists of the editor do not follow yet), then its identity and its name for
Windows and Linux (`system_ui.app_id`, `system_ui.app_name`, `system_ui.os_dialog_class`), nine sections of the page
General. The three
settings `editor.system_buttons.*` of before are now `system_ui.full_screen.pointer_recalls`,
`.settle_looks` and `.settle_every_ms`: a value you kept under a former name is read under the new
one. A setting has one name: a
line of the window that shows it is written by the setting's name, never by its own. The command
line is one of their sources: `--history`, `--readout-period`, `--width`, `--height`, `--language`,
`--project`, `--font`, `--zoom`, `--swarm`, `--icons`, `--icon-bytes`, `--least-presented`,
`--most-idle-wakes` and the options of the full screen write their setting for the session. The settings of the engine the editor does not apply
are shown greyed, their bubble saying so.

## The host of the engine in the editor

The editor starts the host of the engine at its launch, on a thread of its own
(`t3dd-editor-engine-host`), on the project `--project` names (else the sample beside the editor).
The host reads the machine, the files of settings of the project, the file of the player of this
project and the command line; it knows the settings of every module the editor links (the GPU, the
input, the window, the presentation, the link), which it declares without running them. The editor
waits for it before its first image, at most `editor.engine_host.start_wait_ms` (`--host-wait <ms>`,
default 10 000). The same wait holds for the buttons of its window: past it, the window shows
without them and the journal of the events says so. When the engine stops while the editor is open
(`engine.stop` from a terminal, a fault), the editor goes on without it and its log says so: you can
save your scene and close the window; the settings of the engine no longer change, and a terminal no
longer reaches the editor. At its close, the editor waits for the stop of its host at most the budget the
host keeps for the files of the person (`engine.stop.user_files_budget_ms`) and a margin
(`editor.engine_host.stop_margin_ms`, `--host-stop-margin <ms>`, default 2 000), both as the host
holds them when the editor waits: a value the person's file or the window gives counts, the command
line before them. Before it writes its layout and its preferences, the window plays the calls
that still wait on its main track (a burst of a terminal or an agent), a boundary after the other,
at most `editor.engine_host.close_boundaries` boundaries (default 64); what still waits past that
bound is answered by the closing of the track, and the journal of the editor says so. Each file
of your preferences (the layout, the shortcuts, the recent projects) is written the safe way, as a
scene is: into a file beside it, renamed over it. A scene is synced to the disk, then its folder,
as `editor.scene_file.durable` says; a file of your preferences, as `editor.preferences.durable`
says (default on). A crash never leaves it half written; synced, a cut of the power never leaves
it empty. On a disk that keeps no lock (a network share without its service of locks), a scene
is refused, as another editor may write it; your preferences are written anyway, without the
lock, and so is a rescue copy, as its name is new to the session of its editor and no other editor
writes it: the journal of the events then says "rescue copy written without a lock (the disk keeps
none)". At the next launch, such a copy is read without its lock: one that the file of its scene
holds is removed; another is offered all the same, as losing your work is worse than a question
asked twice. Its question warns you: "This disk keeps no lock: another editor open may offer the
same copy." The journal and the messages name it: "rescue copy offered without a lock: the disk
keeps none", and `editor.rescue.get` answers `unlocked`. A copy restored without its lock is never written over: another editor may have restored it too, so a later rescue copy of that scene gets a name of its own. Once that copy is written whole, the copy restored is removed: the new one holds all it held.
A copy read without its lock is removed only if nothing changed it since: written by another editor, it
stays, and the journal says "rescue copy not removed" with why. A copy restored that is still there
but does not read any more is said in the journal too, with why. Some disks that keep locks have none
to give for a moment ("no locks available"): the editor waits `editor.lock_pause_ms` (default 25)
and asks again. It waits at most one time fewer than `editor.lock_tries_most` for all the copies
together, before it takes the disk for one that keeps no lock. When that disk already gave a lock,
or another editor holds one there, the copy is not offered: it stays for the next launch, and the
log says why. Two editors of yours may write the same file of your preferences on such a disk at the
same instant: the file stays whole, and one of the two writings says that it failed. A folder of the
preferences that is missing is made by that writing; it is synced only when
`editor.preferences.durable` is on. A folder of the rescue copies that is missing is made by the
writing of a copy, and always synced, as a copy always is. An editor of an earlier version wrote
each file of your preferences into `<file>.writing` first, without a lock, and a close cut short
left that file. At its launch, before it reads your preferences, the editor removes it when no
program holds it and it is unchanged for `editor.preferences.leftover_quiet_ms` (default 60 000):
a file changed since may be another editor's writing it still. The journal of the events says what
became of each. The lock of the folder of the test images and that of a rescue copy are made
again when another editor's cleaning removes them as they are taken, at most
`editor.lock_tries_most` times (default 16); past that, or when the system cannot say whether it
holds the lock, the taking is refused and says why: the pane of the test image, or the log for a
rescue copy, which is then not offered. Started again on another project, the editor
first says it waits for the end of the host before, at most
`editor.engine_host.restart_wait_factor` times that bound (`--host-restart-factor <n>`, default
4); a host that does not stop leaves the editor without a
host, said as a start refused. A host not ended within its bound is left to the end of the program,
and the journal of the editor says so. The window of settings reads the events of the settings
changed at most `editor.engine_host.events_per_read` at once (default 64). A host that
cannot start, or that takes longer, leaves the editor open on the
defaults of its settings: the window of settings then says, at the head of its first page, that the
engine did not start, and why.

The window of settings is a client of that host, as a terminal or an agent is: it reads the
settings by `setting.get_schema` and `setting.list`, and follows what another writer changes by the
topic `setting.changed`. When another writer moves only the origin of a value (it writes the
default's value, or clears a level that held it), the topic `setting.origin.changed` tells the
window: the line then shows the new level and its « modified » mark at once. When a profile gives
the value, the line names the profile, not the level where its selector is chosen. It never waits for an
answer: a line shows the value the host gives back.

**Where a value is kept.** The head of the window chooses it: « Auto », « Global », « This
project », « Trial » (the setting `editor.settings.save_target`, default `auto`). The levels go
Default < Global < Project, the most precise winning. Auto keeps a setting of the engine or of a
module in this project (`settings/project.toml`, for the whole team, versioned with it) and a
preference of the editor in Global (for you, in all your projects, on this machine). This project
keeps a preference of the editor in the file of the player of this project, out of the project: a
preference never enters the versioned project. Trial keeps the value in the session, lost when the
editor closes or another project opens. A line the session does not hold is greyed while Trial is chosen, and says why: a trial never falls back to a file. Global is the file `<folder of configuration>/t3dd/all-projects.toml` of the person (the setting
`setting.all_projects_file`), read by a host of development only, never by a game shipped. A tooltip
says where a value goes when it is elsewhere than the target means (the nearest level the setting
takes).
The target chosen lives in the session and goes when the window closes. A target kept in a file
(`editor.settings.save_target` in Global, or in the file of the player of this project) is the one
the window opens on: it starts from Auto only when no file keeps another.

A value is written at Apply or OK: in the session of the host first (`setting.set`); once the
values of every line applied are answered, the session is read again, and the values of the lines
kept at a level go to its file by one `setting.save` with all their names: one write of the file, one
previous version kept (`backup.list`), one line of the file changed a setting, its comments and its
order kept. A line whose value of the trial another writer changed meanwhile has the window's value
written straight at its level, and says so. A
setting the session does not take is written straight in its file (`setting.project.set`,
`setting.user.set`). Before a value is kept in a file, the window asks the host by a dry run whether
a stronger level would mask it: the line then says, under its sentence, which level sets which value
here, with a button that takes that value back. A write refused (a file that cannot be written), or a
file a teammate changed on the disk since the host read it (the value is written into the file as it
is now, the teammate's lines kept), is said on the line too, and a refusal in the log, with the
setting and why. Only a setting the build fixes, or one only a platform or a scene sets, is greyed
and says which.

The button at the end of a line takes the value back from the level that gives it, one level at a
time (`setting.clear`, `setting.project.clear`, `setting.all_projects.clear`, `setting.user.clear`);
its tooltip says which
level, and, once the host answered `setting.source.list`, which value comes back. A right click on
a line opens its menu: « Put in the project » for a value of the trial or of Global, « Put in
Global » for a value of the trial, « Remove from the platform <name> » for a value of a platform, the platform named as
the host gives it. The values the editor itself gives (the project it opens, a list of a panel,
the self-test) stay in the session, whatever the target: only OK, Apply and the buttons and menu of
a line keep a value where the target places it. The words of the host a line quotes (why a write
was refused, a profile that gives a value) are in English until they are translated.

**What each line of the engine says.** Its title, as its declaration gives it (its technical name
until it declares one), its sentence always written under it, and its technical name in small under
the sentence, the one a terminal types; « Copy the name » in the menu of the line (a right click)
plays `editor.setting.copy_name {name}`, which puts it on the clipboard of the system (the same
command from a terminal or an agent). After the title, a mark names the level that gives the value:
Default, Global, Project, Player, Trial, Platform <name>, Scene, Level <selector>. Resting the
pointer on the mark asks the host once for the whole provenance (`setting.source.list`): every
position that has a value, from the strongest, where each was posed (a line of a file, a call),
the masked ones said, the value that would come back, the limit of this device, what the rule of
a default that follows the machine reads. A value that waits for a reload says both values and
what it waits for (« 4 now · 8 at the next launch of the editor »); for a module, its button
« Reload the module » turns the module off with the modules that require it (`module.disable` with
`cascade`, after a dry run that names them), then turns each on again, in the reverse order
(`module.enable`), without one waiting for another; a module that does not come back on, or that
waits for something missing, is said on the line and in the log. The editor reads what came of each switch
(`module.get_switch_outcome`) every `editor.engine_host.switch_poll_ms` (100 ms by default) until
it ends. The button is shown only for a module its
description (`module.describe`) says may be reloaded. A line of a module that is off
says so, with its button « Turn on » (`module.enable`). A value a limit of the device brought
within it says the value asked, the value taken and the limit. A setting the build fixes is greyed;
its tooltip gives the reason of its declaration and the command that changes the build
(`project.build_setting.set`). A setting of administration (what an agent may do, where files come
from) carries a lock after its title: you write it here without confirming. A number shows its
unit at the end of its field. A decimal between two bounds is a slider and, at its end, the field
of its number: drag the slider and the value lands on its step, counted from zero and drawn from
the range (a power of ten times 1, 2 or 5, about a hundredth of the range: 0.02 over 0 to 1.57);
type in the field and the value is kept exactly as typed. The arrows move it one step, from a value
between two steps to the next one that way. A drag let go where it began, a field left as it was,
change nothing. A drag of a slider or of the box of a number goes on when the pointer leaves its
line or the view, and the wheel does not scroll the page meanwhile; switching to another application
or changing the language of the editor ends it, and the value dragged waits for Apply. A whole number of 64 bits whose
bounds go past 2^53 is typed in a text field, none of its digits lost; a text that is no such number
is refused. The field is as wide as the widest value with its unit; the symbols of the
International System are the same in every language, the units that are words are translated.
Three settings of the page General say how the numbers of this window move, from its next opening:
`editor.slider_steps` (100: about how many steps a slider holds over its range),
`editor.number_step` (0.01) and `editor.number_decimals` (3), for a number whose declaration says
neither.
The alert that asks you to accept a command of a program shows 600 characters of its arguments, 40
at each end of a long text and 12 names of a list: `editor.ask_args_shown`,
`editor.ask_text_ends_shown` and `editor.ask_names_shown` change that.
The handles of the object chosen take their size, their reach and their thickness from
`editor.chart.handle_size`, `editor.chart.handle_reach` and `editor.chart.handle_shaft_radius`.
`editor.chart.file_tiles_most` (64, 4 096 at most) says how many files the browser shows as tiles.
`editor.chart.mode_share_quality`, `_balanced`, `_performance` and `_ultra` are the shares of the
view, in percent, the modes of the resolution name (67, 59, 50 and 33); the engine draws in none of
these modes yet.
The sliders of the lines of example have a readout only, with no field. The lines of example of the window, which wait for their setting, are written by
`editor.sample.set` and `editor.sample.clear`. When the editor closes, the host stops in its
order: what the file of the player waits for is written before the editor ends.

`--self-test` exists only in a build with `--features self-test`
(`cargo run --release -p t3dd_editor --features self-test -- --self-test`): the editor
built without it, the one shipped, holds nothing of the self-test, neither its script, nor its checks,
nor its option, which it refuses as an unknown argument, and its `--help` does not name it. It plays by itself what a person would do: sizes, minimized, hidden; the swarm, the pause;
a button of a rail pointed at, held, released, released off it; a box made, undone, removed; an entity
chosen by the tree and by the view; the camera; a move along an axis and a colour, undone; the tools;
Cmd+Q. Every image is checked. Its mouse and keys are the ones it plays: those of a person at the
machine are ignored meanwhile. When another window covers the editor, the system gives it no image
and the test fails for that reason, which it says.

`--sweep hover|type` measures images of the interface alone, as `--spin` measures images of the
view: at every image the screen allows, the pointer goes from the first row of the tree of the scene
to the second and back (`hover`), or a letter is typed in the search of the tree and taken away
(`type`). `--spin` and `--sweep` measure one thing each: the editor refuses them together.
`--tab <folder>` opens a project in a tab beside the one of `--project`, once it is served; give it
again for one more tab. The last one stays shown. `--returns <n>` shows each project open again in
turn, n times in all, and `--events-log` says what each took and the memory counted (`tab: back in …`).
Such a run reads and writes nothing of what you keep: recent projects, windows, rescue copies
(`bench/editeur-projets-en-onglets`).
`--images-in-flight <n>` sets `editor.present.images_in_flight` for the session (1 to 4).
`editor.present.link_latency_images` (2, or 1) is what the link to the screen keeps in flight, and
`editor.present.rest_updates` (2, 1 to 240) how many updates without an image come before it rests.
The journal keeps `editor.measure.journal_images` times of images (72 000), and
`editor.measure.journal_lines` lines (1 024, 65 536 at most) may wait for the disk; the close tries again every
`editor.measure.journal_rest_ms`.
`editor.present.changed_rects_most` (16 by default, 1 to 64) bounds the rectangles an image sends
to the GPU: past it, the pair whose union adds the fewest pixels is joined; a window takes the
value in force when it opens.
With `--events-log`, each image handed over says the bytes it sent to the GPU and in how many
rectangles (only what changed is sent; the whole image at the opening and after a change of size),
and, at the end, the journal of the images writes each time the screen showed an image of the main
window: the matter of the cadence measures (`bench/editeur-interface-locale`). The journal keeps its
lines in rooms reserved when it opens: when the disk falls behind, a line is lost rather than waited
for, and the next line says how many were.

The self-test and a run with `--spin` or `--sweep` also fail, with a clear line and an exit code that is not zero,
when the images they ask are not presented: fewer than a share of those composed on the screen
(`--least-presented`, 0.5 by default), or, with `--spin`, fewer than that share of the images the
rate of the screen allows over the run; or when the loop turns by its time again and again without
an image (more than `--most-idle-wakes` turns in a row, 1000 by default).
