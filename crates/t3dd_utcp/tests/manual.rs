//! The manual of real registries (docs/design/commandes.md §3.12.3, §12): the foundation's
//! commands and those of three modules declared with the macros, as a game declares its own.
//!
//! - `utcp_manual_conforms`: every manual, whatever the templates asked for, validates
//!   against our schema of the manual 1.1; each tool has its two schemas, each a valid
//!   schema; each HTTP template aims at 127.0.0.1, written literally; the names of the
//!   tools are those of the catalogue; each example of a command, sent as a client sends it,
//!   is accepted by the inputs of its tool exactly when the catalogue's schema accepts it.
//! - `parity_utcp` (C-8, run by the command-parity step): for three compositions of modules,
//!   each command present is a tool with the schemas of the catalogue, and no command of an
//!   absent module is one.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use serde_json::{Value, json};
use t3dd_base::{HostKind, HostProfile, HostSet, KnownModule, ModuleName, SessionSeed};
use t3dd_command::{
    CORE_MODULE_LABEL, Capabilities, CommandSet, CommandSettingsValues, HostFacts, Registry,
    RegistryBuilder, ShippedOutput, command_args, command_result, command_set, envelope_schema,
    nested_schema,
};
use t3dd_utcp::{ClientSystem, HttpEndpoint, Template, TemplateSet, UtcpEndpoints, utcp_manual};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// Our schema of the manual UTCP 1.1, written from the pages of the specification.
const MANUAL_SCHEMA: &str = include_str!("../schema/manual-1.1.schema.json");

/// The port of the HTTP server of the tests.
const PORT: u16 = 7412;

/// The seed that draws the third composition of modules.
const COMPOSITION_SEED: u64 = 0x7d3d_0005;

/// The arguments of a move.
#[command_args]
#[reflect(name = "garden.move_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MoveArgs {
    /// The plant to move.
    pub plant: String,
    /// How far, in meters.
    #[reflect(range(0.0..=100.0))]
    pub meters: f32,
    /// A seed: any 64-bit value.
    pub seed: u64,
    /// The row and the column of the new place: a tuple.
    pub place: Place,
    /// The places it passes by: a list of tuples.
    pub path: Vec<Place>,
}

/// A row and a column: a tuple of two numbers.
#[command_args]
#[reflect(name = "garden.place", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place(pub u32, pub u32);

/// A count.
#[command_result]
#[reflect(name = "garden.count", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Count {
    /// How many.
    pub count: u32,
}

/// The module `garden`: a read, a change of a state, an edit of a document.
#[command_set(module = "garden")]
mod garden {
    use t3dd_command::{CommandError, ControlCtx, EditCtx, NoArgs, NoResult, ObserveCtx, Plan};

    use super::{Count, MoveArgs};

    /// Count the plants.
    #[command(name = "garden.plant.list", effect = observe, phase = immediate,
              example(args = "{}", result = r#"{"count": 0}"#))]
    fn list(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Count, CommandError> {
        Ok(Count::default())
    }

    /// Water the garden.
    #[command(name = "garden.water.run", effect = control, idempotent, example(args = "{}"))]
    fn water(_args: &NoArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `garden.water.run` would change.
    #[plan]
    fn water_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Move a plant.
    #[command(name = "garden.plant.move", effect = edit, undo = step,
              example(args = r#"{"plant": "rose", "meters": 2.5, "seed": "18446744073709551615",
                                   "place": [3, 4], "path": [[1, 1], [2, 3]]}"#))]
    fn move_plant(_args: &MoveArgs, _ctx: &mut EditCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `garden.plant.move` would change.
    #[plan]
    fn move_plant_plan(_args: &MoveArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// The module `weather`: one read.
#[command_set(module = "weather")]
mod weather {
    use t3dd_command::{CommandError, NoArgs, ObserveCtx};

    use super::Count;

    /// Count the clouds.
    #[command(name = "weather.cloud.list", effect = observe, example(args = "{}"))]
    fn clouds(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Count, CommandError> {
        Ok(Count::default())
    }
}

/// The module `archive`: a write of files and a destruction.
#[command_set(module = "archive")]
mod archive {
    use t3dd_command::{CommandError, DestroyCtx, NoArgs, NoResult, ObserveCtx, PersistCtx, Plan};

    /// Save the archive.
    #[command(name = "archive.save", effect = persist, example(args = "{}"))]
    fn save(_args: &NoArgs, _ctx: &mut PersistCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `archive.save` would change.
    #[plan]
    fn save_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Destroy the archive.
    #[command(name = "archive.destroy", effect = destroy, example(args = "{}"))]
    fn destroy(_args: &NoArgs, _ctx: &mut DestroyCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `archive.destroy` would change.
    #[plan]
    fn destroy_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// The modules of the tests and their sets: every module the engine of the tests knows.
const MODULES: [(&str, &CommandSet); 3] = [
    ("garden", &garden::SET),
    ("weather", &weather::SET),
    ("archive", &archive::SET),
];

/// The directory of the modules of the tests.
static DIRECTORY: &[KnownModule] = &[
    KnownModule {
        name: ModuleName("garden"),
        extra_domains: &[],
        hosts: HostSet::of(&HostKind::ALL),
    },
    KnownModule {
        name: ModuleName("weather"),
        extra_domains: &[],
        hosts: HostSet::of(&HostKind::ALL),
    },
    KnownModule {
        name: ModuleName("archive"),
        extra_domains: &[],
        hosts: HostSet::of(&HostKind::ALL),
    },
];

/// The facts of the host of the tests.
fn host() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0x5),
        steps_per_second: 120,
        project_fingerprint: 0x07c9,
    }
}

/// A registry of the foundation and of the modules `present`.
fn registry(present: &[&str]) -> Result<Registry, Box<dyn std::error::Error>> {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings, host());
    builder.add_set(&t3dd_command::CORE_SET)?;
    for (module, set) in MODULES {
        if present.contains(&module) {
            builder.add_set(set)?;
        }
    }
    Ok(builder.freeze()?)
}

/// The HTTP server of the tests, on `ip`.
fn http(ip: IpAddr) -> Result<HttpEndpoint, Box<dyn std::error::Error>> {
    Ok(HttpEndpoint::loopback(SocketAddr::new(ip, PORT))?)
}

/// The templates `templates`.
fn asked(templates: &[Template]) -> TemplateSet {
    templates
        .iter()
        .fold(TemplateSet::EMPTY, |set, template| set.with(*template))
}

/// Every way of asking for a manual the tests try: HTTP off, then on, for both client systems.
fn every_endpoint() -> Result<Vec<UtcpEndpoints>, Box<dyn std::error::Error>> {
    let v4 = http(IpAddr::V4(Ipv4Addr::LOCALHOST))?;
    Ok(vec![
        UtcpEndpoints::new(asked(&[Template::Cli])).with_system(ClientSystem::Unix),
        UtcpEndpoints::new(asked(&[Template::Cli])).with_system(ClientSystem::Windows),
        UtcpEndpoints::new(asked(&Template::ALL)),
        UtcpEndpoints::new(asked(&[Template::Http])).with_http(v4),
        UtcpEndpoints::new(asked(&[Template::Cli, Template::Http])).with_http(v4),
        UtcpEndpoints::new(asked(&[Template::Cli, Template::Sse])).with_http(v4),
        UtcpEndpoints::new(asked(&Template::ALL)).with_http(v4),
    ])
}

/// The full catalogue of `registry`, read.
fn catalogue(registry: &Registry) -> Result<Value, serde_json::Error> {
    serde_json::from_slice(&registry.catalog().full)
}

/// The list `field` of `value`, empty when it is none.
fn list<'v>(value: &'v Value, field: &str) -> &'v [Value] {
    value[field].as_array().map_or(&[], Vec::as_slice)
}

/// The schema of the arguments a tool's inputs hold, whatever its template.
fn args_schema(tool: &Value) -> &Value {
    let args = &tool["inputs"]["properties"]["args"];
    if args["type"] == "string" {
        &args["contentSchema"]
    } else {
        args
    }
}

/// The inputs a client sends to call `tool` with the arguments `args`.
fn client_inputs(tool: &Value, args: &Value) -> Value {
    if tool["inputs"]["properties"]["args"]["type"] == "string" {
        json!({"args": args.to_string()})
    } else {
        json!({"args": args})
    }
}

/// Whether `url` aims at 127.0.0.1, written literally, with the route of the command.
fn literal_local(url: &str, name: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let Some((authority, route)) = rest.split_once('/') else {
        return false;
    };
    authority
        .parse::<SocketAddr>()
        .is_ok_and(|address| address.ip() == IpAddr::V4(Ipv4Addr::LOCALHOST))
        && route == format!("v1/commands/{name}")
}

#[test]
fn utcp_manual_conforms() -> Outcome {
    let schema: Value = serde_json::from_str(MANUAL_SCHEMA)?;
    jsonschema::meta::validate(&schema).map_err(|error| error.to_string())?;
    let validator = jsonschema::validator_for(&schema).map_err(|error| error.to_string())?;
    let registry = registry(&["garden", "weather", "archive"])?;
    let catalogue = catalogue(&registry)?;
    for endpoints in every_endpoint()? {
        let written = utcp_manual(&registry.catalog().full, &endpoints)?;
        let manual: Value = serde_json::from_slice(written.as_bytes())?;
        let faults: Vec<String> = validator
            .iter_errors(&manual)
            .map(|error| format!("{} at {}", error, error.instance_path()))
            .collect();
        assert!(faults.is_empty(), "{endpoints:?}: {faults:#?}");
        let tools = list(&manual, "tools");
        let names: Vec<&Value> = tools.iter().map(|tool| &tool["name"]).collect();
        let declared: Vec<&Value> = list(&catalogue, "commands")
            .iter()
            .map(|command| &command["name"])
            .collect();
        assert_eq!(names, declared, "{endpoints:?}");
        assert_eq!(written.tool_count(), registry.len());
        // A tuple and a list of tuples are in the manual the schema validated.
        let moved = tools
            .iter()
            .find(|tool| tool["name"] == "garden.plant.move")
            .ok_or("garden.plant.move")?;
        let args = &args_schema(moved)["properties"];
        assert!(args["place"]["prefixItems"].is_array(), "{moved}");
        assert!(args["path"]["items"]["prefixItems"].is_array(), "{moved}");
        for (tool, command) in tools.iter().zip(list(&catalogue, "commands")) {
            let name = tool["name"].as_str().unwrap_or_default();
            for field in ["inputs", "outputs"] {
                jsonschema::meta::validate(&tool[field])
                    .map_err(|error| format!("{name} {field}: {error}"))?;
            }
            let call = &tool["tool_call_template"];
            if let Some(url) = call["url"].as_str() {
                assert!(literal_local(url, name), "{name}: {url}");
            }
            // The inputs say what the catalogue says: an example is accepted as a client sends
            // it exactly when it is valid against the schema of the arguments of the catalogue.
            // Under `cli`, the text of the arguments is read by its `contentSchema`.
            let inputs =
                jsonschema::validator_for(&tool["inputs"]).map_err(|error| error.to_string())?;
            let content =
                jsonschema::validator_for(args_schema(tool)).map_err(|error| error.to_string())?;
            let declared = jsonschema::validator_for(&command["input_schema"])
                .map_err(|error| error.to_string())?;
            for example in list(command, "examples") {
                let sent = client_inputs(tool, &example["args"]);
                let accepted = inputs.is_valid(&sent) && content.is_valid(&example["args"]);
                assert_eq!(
                    accepted,
                    declared.is_valid(&example["args"]),
                    "{name}: {sent}"
                );
                // The examples of the modules of the tests are written valid: the check above
                // is not empty.
                if !command["module"].is_null() {
                    assert!(accepted, "{name}: {sent}");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn our_schema_refuses_what_the_reference_client_refuses() -> Outcome {
    let schema: Value = serde_json::from_str(MANUAL_SCHEMA)?;
    let validator = jsonschema::validator_for(&schema).map_err(|error| error.to_string())?;
    let manual = |items: Value| {
        json!({
            "utcp_version": "1.1.0",
            "manual_version": "1.0.0",
            "tools": [{
                "name": "demo.pair.set",
                "description": "Set a pair.",
                "inputs": {"type": "object", "properties": {"args": {
                    "type": "object", "properties": {"pair": {
                        "type": "array", "prefixItems": [{"type": "number"}], "items": items
                    }}
                }}},
                "outputs": {"type": "object"},
                "tags": [],
                "tool_call_template": {"call_template_type": "cli", "commands": [{"command": "t3dd"}]}
            }]
        })
    };
    // The model of the reference client takes a schema or a list of schemas, never `false`.
    assert!(validator.is_valid(&manual(json!({"type": "number"}))));
    assert!(!validator.is_valid(&manual(json!(false))));
    Ok(())
}

/// The modules of the third composition: each module drawn by a seed written above, the
/// same set at each run.
fn drawn_modules() -> Vec<&'static str> {
    // One draw of the engine per module, the same on every machine.
    (0_u64..)
        .zip(MODULES)
        .filter(|(rank, _)| t3dd_math::draw::word(COMPOSITION_SEED, 0, *rank) & 1 == 1)
        .map(|(_, (module, _))| module)
        .collect()
}

#[test]
#[ignore = "run by the command-parity step"]
fn parity_utcp() -> Outcome {
    let drawn = drawn_modules();
    assert!(
        !drawn.is_empty() && drawn.len() < MODULES.len(),
        "the seed draws a part of the modules: {drawn:?}"
    );
    let compositions: [&[&str]; 3] = [&["garden", "weather", "archive"], &[], &drawn];
    let v4 = http(IpAddr::V4(Ipv4Addr::LOCALHOST))?;
    for present in compositions {
        let registry = registry(present)?;
        let catalogue = catalogue(&registry)?;
        let commands = list(&catalogue, "commands");
        for endpoints in [
            UtcpEndpoints::new(asked(&[Template::Cli])),
            UtcpEndpoints::new(asked(&Template::ALL)).with_http(v4),
        ] {
            let manual: Value = serde_json::from_slice(
                utcp_manual(&registry.catalog().full, &endpoints)?.as_bytes(),
            )?;
            let tools = list(&manual, "tools");
            assert_eq!(tools.len(), registry.len(), "{present:?}");
            for (tool, command) in tools.iter().zip(commands) {
                let name = command["name"].as_str().unwrap_or_default();
                assert_eq!(tool["name"], command["name"]);
                assert_eq!(
                    *args_schema(tool),
                    nested_schema(command["input_schema"].clone()),
                    "{name}"
                );
                assert_eq!(
                    tool["outputs"],
                    envelope_schema(command["result_schema"].clone()),
                    "{name}"
                );
                let tags = list(tool, "tags");
                assert!(tags.contains(&command["effect"]), "{name}");
                assert!(
                    tags.contains(&Value::from(t3dd_command::grammar::domain_of(name))),
                    "{name}"
                );
                let module = command["module"].as_str().unwrap_or(CORE_MODULE_LABEL);
                assert!(tags.contains(&Value::from(module)), "{name}");
            }
            for (module, set) in MODULES {
                for decl in set.commands {
                    let listed = tools.iter().any(|tool| tool["name"] == decl.name);
                    assert_eq!(listed, present.contains(&module), "{}", decl.name);
                }
            }
        }
    }
    Ok(())
}
