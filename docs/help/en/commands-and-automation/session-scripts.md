# Recording a session and replaying it

The calls you make to the engine, from a terminal, an AI agent or the editor, enter the
record of your session, except the commands played at once that start no job (a read, a
`job.cancel`): those are not recorded. `session.export_script` turns that record into a
script (`t3dd.script.v1`, one JSON object per line); `script.run` replays it, and gives back
the same results and the same identities, unless a job ends sooner than it did when it was
recorded (see below).

## What the record keeps

- **The calls applied on a track**, at the boundary of that track, and the **global
  commands**, applied once per pass of the service lot. An export of the main track merges
  both, in the order they applied, even when the engine is at rest and many lots share one
  step.
- **The game actions the inputs made** on the track: a press, a turn of the view, with their
  value, their player and their step. No session sent them. An export writes those of the player
  your session plays for (the first local player, unless `play.binding.set` chose another), and a
  replay plays them again. It leaves out those of the other players, and says how many in
  `other_actions_left`. To take them too, ask `"other_players":true`: it needs the `control`
  scope. Under confirmation, the person is asked each time, even after « Accept for this session ». An action the engine refused (past the quota of its player, for example) played nothing:
  the script leaves it out. Such a line says `"sampled":true`, so that the replay never takes it for
  an action sent twice.
- **The background jobs you start**: a write of a setting file, a nested `script.run`, a
  command of the tooling (`dev.build_time.measure`). Each job enters the record when it
  starts, at the place where it started among your other calls.
- **The end of a job that changes the world**, at the place where it was applied. It is a
  line of end, not a second call: a replay never runs a job twice. A job that does not touch
  the world (a measure of the tooling, a check) has no line of end: the lines after it do
  not wait for it, except with `"timing":"asap"`.

`session.list_calls` reads the record:

```
t3dd call session.list_calls '{}'                       # the calls of the main track
t3dd call session.list_calls '{"scope":"global"}'       # the global commands
t3dd call session.list_calls '{"scope":"started"}'      # the jobs your own session started
t3dd call session.list_calls '{"scope":"started","track":1}'
t3dd call session.list_calls '{"track":1}'              # in the editor: its own commands, `editor.*`
```

An entry of the `started` scope names its job (`job`), whose current state `job.status`
gives. An entry marked `job_end` is the end of a job, not a call.

## What a script looks like

```
{"format":"t3dd.script.v1","seed":"00000000000000a1"}
{"call":"setting.set","args":{"name":"editor.growth","value":"100"},"track":0,"tick":0}
{"call":"setting.project.set","args":{"name":"setting.list_page_size","value":"50"},"track":0,"tick":0}
{"call":"dev.build_time.measure","args":{"mode":"no_change"},"track":0,"tick":1,"provider":"dev"}
{"job_end":{"of":3,"at":2}}
```

- `job_end` says where the end of the job of the call of line `of` applied, at step `at`:
  here, the write of `settings/project.toml` started on line 3.
- `provider` names the program outside the engine that declared the command (the tooling,
  for instance). Without it, the engine plays the command of that name, whoever declares it.

A script without a job is written exactly as before: older scripts read and write the same.

## When each line plays

- Each track counts its own steps. `tick` counts steps of the track of the line from the start
  of that track in the replay: the step that track plays next when `script.run` starts. A track
  not open yet starts at 0, its first step once open.
- A global command (a setting, a module, the engine) applies on the steps of the main track,
  whatever track its line names: the main track paces it. A checkpoint is paced by the main
  track; a line of end by the track of the call it names.
- At its recorded steps (the default timing), each line is dated at its step on the track that
  paces it. A game action (a command of play, such as a move of a player) waits on its track
  until that step, and applies there. A track that runs slower or faster than the main track
  keeps the steps recorded between its lines.
- The lines play in the order of the script: a line not due yet holds back the lines after
  it, whatever their track. A line of a track that is closed is given at once, without a date,
  and the engine answers it as any call to a closed track. A replay that waits for a step of a
  track that closes goes on at once. A track opened again at its number starts again at 0.
- An export (`session.export_script`) covers one track, and counts the steps of that track from
  its first line. The export of the main track holds the global commands too, counted on the
  steps of the main track.
- The replay wakes one step before a line, on the track that paces it, so that the line reaches
  its track before its step begins. The pass of that track that opens a step reaches that step.
  A pass without a step reaches only the step before it, and nothing before the first step: the
  replay waits for the pass that opens it. A game action that still comes late follows `command.play.late_policy`:
  by default it applies at the first step it can, and its answer says by how many steps
  (`late_by` in its stamp). At `drop`, it is refused (`play.too_late`) and counted (`late_dropped` in
  `play.player.list`), except the release of a button held, and an action that only waited for a
  place in a step.
- A game action that waited for a place in a step says for how many steps (`"late":1`). The replay
  gives it at the step it played at, before the actions of that step, as it did.
- The main track waits for its lines. While a replay at its recorded steps runs, the main track
  does not begin the step of its next line until the replay gave that line, even when the
  engine runs as fast as it can or the machine is late. Lines of other tracks do not hold their
  track; only a setting it applied in the session does (below). The track waits at most
  `script.hold_max_ms` (5000 ms by default; 0: it never waits);
  past it, the track goes on and the line comes late. The report says how many lines came after
  their step had begun (`lines_late`), and `frame.status` counts the waits (`replay_waits`, in
  `holds`). The first line counts from the first step the main track had not planned yet when
  the replay started. Nothing is held while the replay waits for a person or for the end of a
  job. The end of a pause also counts again from the first step the main track had not planned
  yet, after the steps already planned.
- A line never plays before its step. The pass of the step before may read it early: it keeps
  the line for the next pass.
- A replay gives one order of the clock (`frame.pause`, `frame.resume`, `frame.step`) at each pass
  of a track. The lines after that order wait for the next pass.
- A setting written in a session takes effect at the same step in its replay. The main track does
  not begin the step after the line of a global command until the engine answered it, and a line
  of a track placed after it waits for that answer too.
- Another track takes a setting at a step of its own. The line of the setting says which:
  `"applied":{"1":45}` means that track 1 applied it at its step 45, counted from the birth of that
  track. The replay holds track 1 before that step until the setting is there, for at most
  `script.hold_max_ms`. A track already past that step applies the setting at once, and
  `lines_late` counts the line: the replay is then not exact. A script without `applied` replays
  too; its other tracks take the setting at any step.
- A setting that a person writes during a replay takes effect at once, as without a replay. It
  never goes before an older setting that waits for its step.
- A setting written while a track is paused stays, in the export, between the pause and the resume.
- While a track is paused, its steps do not pass. Give the line that follows a pause
  (`frame.resume`, `frame.step`) the step of the pause or the step just after it: both play. A line
  with a later step waits until something else resumes the track. A line after a `frame.resume`
  waits for the answer of that call, then for its own step. Each track follows this rule on its
  own steps.
- A call that the engine holds until its end (`frame.step`, which plays steps of a paused
  track) answers twice: first `pending`, then its end. The line of that call answers with the
  **end**, as the line of a job does.
- A call that waits for an event (`event.read` or `job.wait` with `wait_ms`) answers
  `pending` in a replay: the replay does not wait for it.
- With `"timing":"asap"`, the lines carry no step: each one is given once the one before it
  answered.

## How a replay treats jobs

- The line of a job answers with the **end** of its job, not with its first `pending`
  answer. Its expected result (`expect`) is compared to that end.
- At a line of end, the replay **waits** until that job has ended: nothing recorded after it
  runs before it. The lines after it keep their recorded spacing, each on its own track: a
  pause of the replay counts, on each track, the steps that track played during it.
- If a job ends sooner than it did when it was recorded, the replay does not hold it back;
  the report counts it in `ends_early`.
- With `"timing":"asap"`, each line waits for the one before to answer, jobs included.
- When the replay ends (done, stopped at an error, or cancelled), the jobs it still waits
  for are cancelled.

## When a provider is missing

A line that names its `provider` is refused **before anything runs**, by `script.validate`
and by `script.run`, with `command.unavailable`, when:

- that provider is not declared, or is switched off — declare it, or switch it on
  (`command.provider.enable`); `command.provider.list` lists the providers;
- the engine now declares that name itself;
- another provider now holds that name.

The error gives the line (`details.line`), the provider (`details.provider`) and, when
someone else holds the name, who does (`details.held_by`). A provider switched off during a
replay makes its next line fail with `command.unknown_command`.

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `session.calls_capacity` | 4 096 | the calls each track keeps in its record |
| `session.args_log_bytes` | 4 MiB | the bytes of the arguments each session keeps; a call whose arguments are gone can no longer be exported |
| `session.starts_capacity` | 256 | the job starts each session keeps; 0 keeps none |

`lost_calls`, in the answer of `session.export_script`, counts what the record lost before the
export could read it, job starts included. A start overwritten before the export read it no
longer says its track: when the exported track kept none of its own starts, every start lost
counts, those of other tracks too, so the number may be higher than what that track lost, never
lower.
