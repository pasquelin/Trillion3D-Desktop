//! The tools of the catalogue and the pages of `tools/list`, serialized once per generation
//! of the catalogue, mode of exposure and scopes (docs/design/commandes.md §3.12.2; retained
//! by `prep-commandes-mcp-liste`): a `tools/list` hands bytes already made, under `rmcp` as
//! under the plan B.

use std::sync::Arc;

use serde_json::{Map, Value, json};
use t3dd_command::grammar::domain_of;
use t3dd_command::{Effect, Grants, envelope_schema};

use crate::settings::{Exposure, META_TOOLS, McpSettings};

/// One command of the catalogue, as the surface needs it after the list: its name, and the
/// schema of its result (where the texts that come from data are marked).
pub(crate) struct CommandView {
    pub(crate) name: String,
    pub(crate) result_schema: Value,
}

/// The catalogue of one generation, read once: its commands in the order of names, and the
/// pages of `tools/list` of the settings of the server.
pub(crate) struct Catalogue {
    pub(crate) generation: u64,
    pub(crate) commands: Vec<CommandView>,
    pages: Vec<Arc<[u8]>>,
}

/// A cursor this server did not give, or of another generation of the catalogue.
pub(crate) struct UnknownCursor;

impl Catalogue {
    /// Reads the catalogue `full` of `generation` and serializes the pages of `settings`.
    pub(crate) fn build(
        generation: u64,
        full: &[u8],
        settings: &McpSettings,
    ) -> Result<Self, serde_json::Error> {
        let mut catalogue: Value = serde_json::from_slice(full)?;
        let commands = match catalogue.get_mut("commands").map(Value::take) {
            Some(Value::Array(commands)) => commands,
            _ => Vec::new(),
        };
        // The pinned tools of the mode `search` carry no `outputSchema` (amendment 26 of
        // docs/design/commandes.md): the initial call stays under 8 KiB; `command.describe`
        // gives the schema of a tool found by the search.
        let output = settings.exposure() != Exposure::Search;
        let grants = settings.grants();
        let mut tools = Vec::new();
        let mut views = Vec::with_capacity(commands.len());
        for mut command in commands {
            let name = command["name"].as_str().unwrap_or_default().to_owned();
            if exposed(&name, settings) {
                tools.push(tool_of(&command, grants, output));
            }
            views.push(CommandView {
                name,
                result_schema: command
                    .get_mut("result_schema")
                    .map(Value::take)
                    .unwrap_or_default(),
            });
        }
        // Sorted here for the lookup by name, whatever order the catalogue has; the pages keep
        // the order of the catalogue, that of the names (§3.12.2).
        views.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Self {
            generation,
            pages: pages_of(generation, tools, settings)?,
            commands: views,
        })
    }

    /// The bytes of the page at `cursor` (the first one without), the result of `tools/list`.
    pub(crate) fn page(&self, cursor: Option<&str>) -> Result<Arc<[u8]>, UnknownCursor> {
        let index = match cursor {
            None => 0,
            Some(cursor) => {
                let (generation, index) = cursor.split_once('-').ok_or(UnknownCursor)?;
                let generation = u64::from_str_radix(generation, 16).map_err(|_| UnknownCursor)?;
                let index: usize = index.parse().map_err(|_| UnknownCursor)?;
                if generation != self.generation || index == 0 {
                    return Err(UnknownCursor);
                }
                index
            }
        };
        self.pages.get(index).cloned().ok_or(UnknownCursor)
    }

    /// The command named `name`.
    pub(crate) fn command(&self, name: &str) -> Option<&CommandView> {
        self.commands
            .binary_search_by(|view| view.name.as_str().cmp(name))
            .ok()
            .map(|index| &self.commands[index])
    }
}

/// Whether `name` is a tool of the list under `settings`. The list keeps the order of the
/// catalogue: a meta-tool the pinned list does not name is listed once, like any other tool.
/// The pinned list is read only in the modes that use it, and in `search` after the three
/// meta-tools.
fn exposed(name: &str, settings: &McpSettings) -> bool {
    let pinned = || settings.pinned().any(|pin| pin == name);
    match settings.exposure() {
        Exposure::All => true,
        Exposure::Search => META_TOOLS.contains(&name) || pinned(),
        Exposure::Domains => pinned() || settings.domains().any(|domain| domain == domain_of(name)),
    }
}

/// What `grants` let this connection do with a command of the class `effect`.
fn access(effect: Option<Effect>, admin: bool, grants: Grants) -> &'static str {
    match effect {
        _ if admin && !grants.admin() => "refused (it needs the scope admin)",
        Some(effect) if grants.grants(effect) => "granted",
        Some(effect) if grants.confirms(effect) => "applied once a person confirms it",
        _ => "refused",
    }
}

/// The tool of `command`: its name, title and description, the schema of its arguments,
/// with `output` that of the whole envelope (so that `structuredContent` conforms to it, even
/// on failure), and the hints of its class, every one set.
pub(crate) fn tool_of(command: &Value, grants: Grants, output: bool) -> Value {
    let effect_name = command["effect"].as_str().unwrap_or_default();
    let effect = Effect::parse(effect_name);
    let mut description = String::new();
    for text in [&command["summary"], &command["details"]] {
        if let Some(text) = text.as_str().filter(|text| !text.is_empty()) {
            description.push_str(text);
            description.push_str("\n\n");
        }
    }
    description.push_str(&format!(
        "Class of effect: {effect_name}. Undo: {}. For this connection: {}.",
        command["undo"].as_str().unwrap_or_default(),
        access(effect, command["admin"] == true, grants),
    ));
    let mut annotations = match &command["hints"] {
        Value::Object(hints) => hints.clone(),
        _ => Map::new(),
    };
    annotations.insert("title".to_owned(), command["title"].clone());
    let mut tool = json!({
        "name": command["name"],
        "title": command["title"],
        "description": description,
        "inputSchema": command["input_schema"],
        "annotations": annotations,
    });
    if output {
        tool["outputSchema"] = envelope_schema(command["result_schema"].clone());
    }
    tool
}

/// The pages of `tools`: `mcp.list_page_size` tools each, in their order, the last without
/// cursor; one empty page when there is no tool.
fn pages_of(
    generation: u64,
    tools: Vec<Value>,
    settings: &McpSettings,
) -> Result<Vec<Arc<[u8]>>, serde_json::Error> {
    let size = usize::try_from(settings.list_page_size()).unwrap_or(usize::MAX);
    let count = tools.len().div_ceil(size).max(1);
    let mut tools = tools.into_iter();
    let mut pages = Vec::with_capacity(count);
    for index in 0..count {
        let mut page = Map::new();
        page.insert("tools".to_owned(), tools.by_ref().take(size).collect());
        if index + 1 < count {
            page.insert(
                "nextCursor".to_owned(),
                Value::from(format!("{generation:x}-{}", index + 1)),
            );
        }
        page.insert("ttlMs".to_owned(), Value::from(settings.list_ttl_ms()));
        // The pages depend on the scopes of the connection: never shared with another.
        page.insert("cacheScope".to_owned(), Value::from("private"));
        pages.push(Arc::from(serde_json::to_vec(&Value::Object(page))?));
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_lists_its_tools() {
        let pinned = ["job.wait".to_owned()];
        let domains = ["garden".to_owned()];
        let settings = |exposure: Exposure| {
            McpSettings::default()
                .with_exposure(exposure)
                .with_pinned(&pinned)
                .and_then(|settings| settings.with_domains(&domains))
                .unwrap_or_else(|error| panic!("{error}"))
        };
        let names = [
            "job.wait",
            "command.call",
            "garden.plant.list",
            "weather.cloud.list",
        ];
        for (exposure, listed) in [
            (Exposure::All, [true, true, true, true]),
            (Exposure::Search, [true, true, false, false]),
            (Exposure::Domains, [true, false, true, false]),
        ] {
            let settings = settings(exposure);
            for (name, listed) in names.iter().zip(listed) {
                assert_eq!(exposed(name, &settings), listed, "{exposure:?}: {name}");
            }
        }
    }

    #[test]
    fn mcp_confirm_classes_alone_sets_what_waits_for_a_person() {
        let tool = |effect: Effect, grants: Grants| {
            let command = json!({"name": "demo.thing.set", "title": "demo.thing.set",
                                 "effect": effect.as_str(), "undo": "none"});
            tool_of(&command, grants, false)["description"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        };
        let confirms = "applied once a person confirms it";
        // One class to confirm: that one, and no other.
        let one = McpSettings::default()
            .with_grants(&[Effect::Observe], false, &[Effect::Destroy])
            .grants();
        assert!(one.confirms(Effect::Destroy));
        assert!(!one.confirms(Effect::Control));
        assert!(tool(Effect::Destroy, one).contains(confirms));
        assert!(!tool(Effect::Control, one).contains(confirms));
        // No class to confirm: nothing waits for a person.
        let none = McpSettings::default()
            .with_grants(&[Effect::Observe], false, &[])
            .grants();
        for effect in Effect::ALL {
            assert!(!none.confirms(effect), "{effect:?}");
            assert!(!tool(effect, none).contains(confirms), "{effect:?}");
        }
    }
}
