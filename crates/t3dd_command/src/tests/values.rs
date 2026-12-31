//! The values whose type only the call names (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md
//! §3.3.1): any JSON in a place, read once its type is known, given back as the JSON it holds;
//! bounded by `command.value_max_bytes`; the arguments a batch or a call by name carries, an
//! object.

use super::*;
use crate::codes;
use crate::gate::CallRequest;
use crate::value::{ValueText, read_value_json, write_value_json};
use t3dd_base::test_support::allocations_of;

/// A value of a type the call names `speed`.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "vt.speed", default)]
struct Speed {
    /// How fast.
    #[reflect(range(0..=10))]
    speed: u32,
}

/// A value of a type the call names `seed`: a wide integer, without a narrow range.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "vt.seed", default)]
struct Seed {
    /// The seed.
    seed: u64,
}

/// One entry of a list of values.
#[crate::command_args]
#[reflect(name = "vt.entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
struct Entry {
    /// Its value, a speed.
    value: ValueText,
}

/// The arguments of `vt.read`.
#[crate::command_args]
#[reflect(name = "vt.echo_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
struct EchoArgs {
    /// The type of `value`: `speed`, `seed`, or empty to give it back as it is.
    #[reflect(length(0..=8))]
    kind: String,
    /// The value.
    value: ValueText,
    /// More values, each a speed.
    entries: Vec<Entry>,
    /// A value that may be absent.
    maybe: Option<ValueText>,
}

/// What `vt.read` gives back.
#[crate::command_result]
#[reflect(name = "vt.echo_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
struct EchoResult {
    /// The value, written again from its type.
    value: ValueText,
    /// Whether `maybe` was given.
    maybe_given: bool,
}

/// The path of the place `value` of the entry `index` of `entries`.
fn entry_place(index: u32) -> Result<t3dd_base::FieldPath, CommandError> {
    let args = desc!(EchoArgs);
    let entry = desc!(Entry);
    let mut path = t3dd_base::FieldPath::EMPTY;
    for rank in [
        args.field_rank("entries"),
        Some(index as usize),
        entry.field_rank("value"),
    ] {
        let rank = rank
            .and_then(|rank| u32::try_from(rank).ok())
            .ok_or_else(crate::gate::internal)?;
        path.push(rank).map_err(|_| crate::gate::internal())?;
    }
    Ok(path)
}

fn vt_echo(raw: &dyn Reflect, out: &mut dyn Reflect, _ctx: &mut ObserveCtx<'_>) -> HandlerResult {
    let args = value_as::<EchoArgs>(raw).ok_or_else(crate::gate::internal)?;
    let result = value_as_mut::<EchoResult>(out).ok_or_else(crate::gate::internal)?;
    match args.kind.as_str() {
        "speed" => {
            let mut speed = Speed::default();
            read_value_json(&mut speed, &args.value)?;
            write_value_json(&speed, &mut result.value)?;
        }
        "seed" => {
            let mut seed = Seed::default();
            read_value_json(&mut seed, &args.value)?;
            write_value_json(&seed, &mut result.value)?;
        }
        _ => result.value = args.value.clone(),
    }
    for (index, entry) in args.entries.iter().enumerate() {
        let mut speed = Speed::default();
        let place = entry_place(u32::try_from(index).map_err(|_| crate::gate::internal())?)?;
        read_value_json(&mut speed, &entry.value).map_err(|error| error.at_field(place))?;
    }
    result.maybe_given = args
        .maybe
        .as_ref()
        .is_some_and(|value| value.json().is_some());
    Ok(Applied::Done)
}

static VT_ECHO: CommandDecl = CommandDecl::new(
    "vt.read",
    "Read a value of the type the call names, and give it back.",
    desc!(EchoArgs),
    desc!(EchoResult),
    crate::decl::Entry::Observe(vt_echo),
)
.phase(Phase::Immediate)
.examples(ONE);

/// `vt.read` at the frame boundary: a step of a batch.
static VT_ECHO_AT_BOUNDARY: CommandDecl = CommandDecl::new(
    "vt.read_at_boundary",
    "Read a value of the type the call names at the boundary, and give it back.",
    desc!(EchoArgs),
    desc!(EchoResult),
    crate::decl::Entry::Observe(vt_echo),
)
.examples(ONE);

static VT_SET: CommandSet = CommandSet {
    module: Some(ModuleName("vt")),
    commands: &[&VT_ECHO, &VT_ECHO_AT_BOUNDARY],
    topics: &[],
};

/// A registry of the foundation, `demo` and `vt`, of `values`.
fn vt_registry(values: &CommandSettingsValues) -> Outcome<Registry> {
    Ok(registry_with(values, host(true), |builder| {
        builder.add_set(&VT_SET)
    })?)
}

/// The JSON of the answer of `vt.read` called with `args`.
fn echoed(registry: &Registry, args: &str) -> Outcome<serde_json::Value> {
    let mut source = interface();
    let envelope = called_at_once(registry, &mut source, "vt.read", args)?;
    let mut text = Vec::new();
    envelope.write_json(registry, &mut text)?;
    let written: serde_json::Value = serde_json::from_slice(&text)?;
    // The value built in the process says the same as the text.
    assert_eq!(envelope.json_value(registry), written);
    Ok(written)
}

#[test]
fn a_value_slot_takes_any_json_and_gives_it_back() -> Outcome {
    let registry = vt_registry(&settings())?;
    for value in [
        serde_json::json!({"a": [1, 2.5, "x"], "b": {"c": null}}),
        serde_json::json!([true, false]),
        serde_json::json!("text"),
        serde_json::json!(17),
    ] {
        let args = serde_json::json!({"value": value}).to_string();
        let written = echoed(&registry, &args)?;
        assert_eq!(written["status"], "done", "{written}");
        // An object in, the same object out: never its text.
        assert_eq!(written["result"]["value"], value, "{written}");
    }
    // Absent or null: no value, `null` out.
    for args in [r#"{}"#, r#"{"value": null}"#] {
        let written = echoed(&registry, args)?;
        assert_eq!(
            written["result"]["value"],
            serde_json::Value::Null,
            "{written}"
        );
    }
    // An optional place: absent, `null`, or a value.
    let given = echoed(&registry, r#"{"maybe": {"k": 1}}"#)?;
    assert_eq!(given["result"]["maybe_given"], true, "{given}");
    let none = echoed(&registry, r#"{"maybe": null}"#)?;
    assert_eq!(none["result"]["maybe_given"], false, "{none}");
    // Read by its type, written again from it.
    let speed = echoed(&registry, r#"{"kind": "speed", "value": {"speed": 7}}"#)?;
    assert_eq!(
        speed["result"]["value"],
        serde_json::json!({"speed": 7}),
        "{speed}"
    );
    Ok(())
}

#[test]
fn a_value_past_its_bound_is_refused_at_its_field() -> Outcome {
    let mut values = settings();
    values.value_max_bytes = crate::settings::bounds::VALUE_MAX_BYTES_LEAST;
    let registry = vt_registry(&values)?;
    let long = "x".repeat(2 * usize::try_from(values.value_max_bytes)?);
    let args = serde_json::json!({"value": {"text": long}}).to_string();
    let written = echoed(&registry, &args)?;
    assert_eq!(
        written["error"]["code"],
        codes::INVALID_ARGUMENTS.as_str(),
        "{written}"
    );
    assert_eq!(written["error"]["field"], "/value", "{written}");
    // So is a value of a list, at its own place.
    let args = serde_json::json!({"entries": [{"value": 1}, {"value": {"text": long}}]});
    let written = echoed(&registry, &args.to_string())?;
    assert_eq!(written["error"]["field"], "/entries/1/value", "{written}");
    // Within the bound: taken.
    let written = echoed(&registry, r#"{"value": {"text": "short"}}"#)?;
    assert_eq!(written["status"], "done", "{written}");
    Ok(())
}

#[test]
fn a_value_refused_names_its_path_inside_the_argument() -> Outcome {
    let registry = vt_registry(&settings())?;
    // Past the range of its field, inside the value of the second entry.
    let args = r#"{"entries": [{"value": {"speed": 3}}, {"value": {"speed": 12}}]}"#;
    let written = echoed(&registry, args)?;
    assert_eq!(
        written["error"]["code"],
        codes::INVALID_ARGUMENTS.as_str(),
        "{written}"
    );
    assert_eq!(
        written["error"]["field"], "/entries/1/value/speed",
        "{written}"
    );
    assert!(
        written["error"]["message"]
            .as_str()
            .is_some_and(|text| text.contains("/speed")),
        "{written}"
    );
    // A field the type does not have, named inside the value.
    let written = echoed(&registry, r#"{"kind": "speed", "value": {"sped": 3}}"#)?;
    assert_eq!(
        written["error"]["code"],
        codes::INVALID_ARGUMENTS.as_str(),
        "{written}"
    );
    Ok(())
}

#[test]
fn a_wide_integer_in_a_value_is_text() -> Outcome {
    let mut value = ValueText::default();
    write_value_json(&Seed { seed: u64::MAX }, &mut value)?;
    assert_eq!(value.json(), Some(r#"{"seed":"18446744073709551615"}"#));
    let mut read = Seed::default();
    read_value_json(&mut read, &value)?;
    assert_eq!(read.seed, u64::MAX);
    // Through the gate and the envelope: a text in the object, the same whatever its value.
    let registry = vt_registry(&settings())?;
    for seed in [u64::MAX, (1 << 53) + 1, 5] {
        let args = serde_json::json!({"kind": "seed", "value": {"seed": seed.to_string()}});
        let written = echoed(&registry, &args.to_string())?;
        assert_eq!(
            written["result"]["value"]["seed"],
            seed.to_string(),
            "{written}"
        );
    }
    Ok(())
}

#[test]
fn a_command_without_value_slot_reads_as_before() -> Outcome {
    let registry = vt_registry(&settings())?;
    let id = registry.find("demo.set").ok_or("demo.set")?;
    let decl = registry.decl(id).ok_or("demo.set")?;
    assert!(registry.commands[id.index()].places.is_empty());
    let text = r#"{"value": 4}"#;
    // Warmed once, then counted: the gate reads what the reader alone reads.
    registry.read_call_args(id, decl, text)?;
    crate::gate::read_reflected_args(decl, text)?;
    let at_gate = allocations_of!(|| drop(registry.read_call_args(id, decl, text)));
    let alone = allocations_of!(|| drop(crate::gate::read_reflected_args(decl, text)));
    assert_eq!(at_gate, alone);
    // A command with places reads them through a tree of JSON: more.
    let echo = registry.find("vt.read").ok_or("vt.read")?;
    assert!(!registry.commands[echo.index()].places.is_empty());
    Ok(())
}

#[test]
fn the_schema_of_a_value_slot_is_any_json() -> Outcome {
    let registry = vt_registry(&settings())?;
    let described: serde_json::Value = serde_json::from_slice(&registry.describe("vt.read")?)?;
    let properties = &described["input_schema"]["properties"];
    let value = &properties["value"];
    assert_eq!(
        value[crate::schema::VALUE_KIND_MARK],
        crate::schema::VALUE_PLACE_KIND
    );
    assert!(value.get("type").is_none(), "{value}");
    assert!(value.get("default").is_none(), "{value}");
    let entry = &properties["entries"]["items"]["properties"]["value"];
    assert_eq!(
        entry[crate::schema::VALUE_KIND_MARK],
        crate::schema::VALUE_PLACE_KIND
    );
    // In a result, never trusted.
    let result = &described["result_schema"]["properties"]["value"];
    assert_eq!(result[crate::schema::UNTRUSTED_MARK], true, "{described}");
    assert!(crate::schema::unclassified_text_fields(desc!(EchoResult)).is_empty());
    // Any JSON passes it.
    let validator = jsonschema::validator_for(value)?;
    for any in [
        serde_json::json!({}),
        serde_json::json!([1]),
        serde_json::json!("x"),
    ] {
        assert!(validator.is_valid(&any));
    }
    Ok(())
}

#[test]
fn a_null_args_is_an_empty_object_and_a_list_is_refused() -> Outcome {
    let registry = vt_registry(&settings())?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    // Null or absent: the command named takes no argument.
    for args in [r#"{"name":"vt.read","args":null}"#, r#"{"name":"vt.read"}"#] {
        let answer = called_at_once(&registry, &mut source, crate::batch::CALL_BY_NAME, args)?;
        assert_eq!(
            answer.status,
            crate::envelope::Status::Done,
            "{args}: {answer:?}"
        );
    }
    let batch = r#"{"steps":[{"name":"demo.get","args":null},{"name":"demo.get"}]}"#;
    let answer = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json(crate::batch::RUN_BATCH, batch),
    )?;
    assert_eq!(answer.status, crate::envelope::Status::Done, "{answer:?}");
    // A list, a number, a text: refused, at the place of `args`.
    for (name, args, field) in [
        (
            crate::batch::CALL_BY_NAME,
            r#"{"name":"vt.read","args":[]}"#,
            "/args",
        ),
        (
            crate::batch::CALL_BY_NAME,
            r#"{"name":"vt.read","args":3}"#,
            "/args",
        ),
        (
            crate::batch::RUN_BATCH,
            r#"{"steps":[{"name":"vt.read","args":{}},{"name":"vt.read","args":[1]}]}"#,
            "/steps/1/args",
        ),
    ] {
        let refused = called_at_once(&registry, &mut source, name, args)?;
        let mut text = Vec::new();
        refused.write_json(&registry, &mut text)?;
        let written: serde_json::Value = serde_json::from_slice(&text)?;
        assert_eq!(
            written["error"]["code"],
            codes::INVALID_ARGUMENTS.as_str(),
            "{written}"
        );
        assert_eq!(written["error"]["field"], field, "{written}");
    }
    Ok(())
}

#[test]
fn a_step_cites_inside_the_value_a_step_before_gave() -> Outcome {
    let registry = vt_registry(&settings())?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    // The value of step 0 is the object it holds, never its text: a pointer reaches inside.
    let batch = r#"{"steps":[
        {"name":"vt.read_at_boundary","args":{"value":{"a":{"b":3}}}},
        {"name":"vt.read_at_boundary","args":{"value":{"$step":0,"pointer":"/value/a"}}}]}"#;
    let answer = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json(crate::batch::RUN_BATCH, batch),
    )?;
    let mut text = Vec::new();
    answer.write_json(&registry, &mut text)?;
    let written: serde_json::Value = serde_json::from_slice(&text)?;
    assert_eq!(written["status"], "done", "{written}");
    let cited = &written["result"]["steps"][1];
    assert_eq!(cited["status"], "done", "{written}");
    let given: serde_json::Value =
        serde_json::from_str(cited["result"].as_str().unwrap_or_default())?;
    assert_eq!(given["value"], serde_json::json!({"b": 3}), "{written}");
    Ok(())
}

/// A tree of values: a type met again inside itself, its places without end.
#[crate::command_args]
#[reflect(name = "vt.node", default)]
#[derive(Clone, Debug, Default, PartialEq)]
struct Node {
    /// Its value.
    value: ValueText,
    /// Its children, nodes again.
    children: Vec<Node>,
}

/// A value inside a variant: out of the reach of the gate.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "vt.choice", default)]
enum Choice {
    /// Nothing.
    #[default]
    Nothing,
    /// A value.
    Given {
        /// The value.
        value: ValueText,
    },
}

/// The arguments of `vt.choice.read`.
#[crate::command_args]
#[reflect(name = "vt.choice_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
struct ChoiceArgs {
    /// The choice.
    choice: Choice,
}

fn read_nothing(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    Ok(Applied::Done)
}

static VT_CHOICE: CommandDecl = CommandDecl::new(
    "vt.choice.read",
    "Read a value inside a choice.",
    desc!(ChoiceArgs),
    desc!(crate::commands::NoResult),
    crate::decl::Entry::Observe(read_nothing),
)
.phase(Phase::Immediate)
.examples(ONE);

static VT_CHOICE_SET: CommandSet = CommandSet {
    module: Some(ModuleName("vt")),
    commands: &[&VT_CHOICE],
    topics: &[],
};

#[test]
fn a_value_in_a_recursive_type_is_refused() {
    // The places of a tree would have no end: refused, never cut in silence.
    let found = crate::value::ValueSlots::of(desc!(Node));
    assert_eq!(found.map_err(|out| out.holder), Err("vt.node"));
}

#[test]
fn a_value_in_an_enumeration_is_refused_at_the_registration() {
    let refused = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&VT_CHOICE_SET)
    });
    assert!(
        refused.is_err_and(|error| error.code() == codes::DECLARATION_INVALID
            && format!("{error:?}").contains("vt.choice")),
        "a value out of reach registered"
    );
}
