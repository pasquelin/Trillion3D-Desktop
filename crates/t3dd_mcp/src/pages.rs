//! The tools of the catalogue and the pages of `tools/list`, serialized once per generation
//! of the catalogue, mode of exposure and scopes (docs/design/commandes.md §3.12.2; retained
//! by `prep-commandes-mcp-liste`): a `tools/list` hands bytes already made, under `rmcp` as
//! under the plan B. The topics of events, the resources of `resources/list` (amendment 32
//! point 18), are paged so too.

use std::sync::Arc;

use serde_json::{Map, Value, json};
use t3dd_command::grammar::domain_of;
use t3dd_command::{
    CatalogCommand, CatalogSchema, Effect, Grants, envelope_schema, take_catalog_commands,
    take_catalog_hints,
};

use crate::settings::{Exposure, META_TOOLS, McpSettings, PagesInSession};
use crate::subscriptions::{EVENTS_MIME_TYPE, uri_of};

/// One command of the catalogue, as the surface needs it after the list: its name, and the
/// schema of its result (where the texts that come from data are marked).
pub(crate) struct CommandView {
    pub(crate) name: String,
    pub(crate) result_schema: Value,
}

/// The two lists a server pages: each has its pages and its cursors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListKind {
    /// `tools/list`.
    Tools,
    /// `resources/list`: the topics of events.
    Resources,
}

impl ListKind {
    /// What a cursor of this list writes between the number of its list and the rank of its
    /// page: a cursor of one list is never one of the other.
    const fn separator(self) -> char {
        match self {
            Self::Tools => '-',
            Self::Resources => '~',
        }
    }

    /// The member of a page that holds its items.
    const fn items(self) -> &'static str {
        match self {
            Self::Tools => "tools",
            Self::Resources => "resources",
        }
    }
}

/// One page of a list, serialized once: its items and its cursor, then its hints of cache
/// (`ttlMs`, `cacheScope`), which a request of `2025-11-25` goes without (amendment 32 point 18
/// (e)): the answer of either revision is a slice of the same bytes, never a copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Page {
    bytes: Arc<[u8]>,
    /// Where its hints of cache start: `,"ttlMs":`, to its last brace.
    hints: usize,
}

impl Page {
    /// What the answer of a request of the revision `latest` writes of it after the head of the
    /// answer: at `2026-07-28`, all of it but its first brace (the head opened the result); at
    /// `2025-11-25`, all of it up to its hints of cache, the tail closing the result.
    pub(crate) fn body(&self, latest: bool) -> &[u8] {
        let body = if latest {
            self.bytes.get(1..)
        } else {
            self.bytes.get(..self.hints)
        };
        body.unwrap_or_default()
    }
}

/// The catalogue of one generation, read once: its commands in the order of names, the pages
/// of `tools/list` of the settings of the server, and those of `resources/list` once the topics
/// of events were listed.
pub(crate) struct Catalogue {
    pub(crate) generation: u64,
    /// The number of the list these pages make, which their cursors carry: another generation,
    /// or another value of the settings that make the list, makes another number (amendment 33
    /// point 12 (b)); the same list made again under another freshness keeps its number.
    pub(crate) listing: u64,
    /// What the pages hold of the settings that change while a session stays open.
    pub(crate) held: PagesInSession,
    pub(crate) commands: Vec<CommandView>,
    pages: Vec<Page>,
    /// The number of the list of resources, which the cursors of `resources/list` carry: its
    /// own, since its topics change with the generation alone, and its cut with the size of a
    /// page alone; another list of tools keeps it.
    resource_listing: u64,
    /// The pages of `resources/list`, once the host listed the topics of this generation: the
    /// catalogue of the host does not hold them, and reading it never calls the host.
    resource_pages: Option<Vec<Page>>,
}

/// A cursor this server did not give, or of another list.
pub(crate) struct UnknownCursor;

impl Catalogue {
    /// Reads the catalogue `full` of `generation` and serializes the pages of `tools/list` of
    /// `settings`, their cursors of the list `listing`.
    pub(crate) fn build(
        listing: u64,
        generation: u64,
        full: &[u8],
        settings: &McpSettings,
    ) -> Result<Self, serde_json::Error> {
        let mut catalogue: Value = serde_json::from_slice(full)?;
        let commands = take_catalog_commands(&mut catalogue).unwrap_or_default();
        // The pinned tools of the mode `search` carry no `outputSchema` (amendment 26 of
        // docs/design/commandes.md): the initial call stays under 8 KiB; `command.describe`
        // gives the schema of a tool found by the search.
        let output = settings.exposure() != Exposure::Search;
        let grants = settings.grants();
        let mut tools = Vec::new();
        let mut views = Vec::with_capacity(commands.len());
        for mut command in commands {
            // Both schemas moved out of the entry: the result one copied once, for a listed tool
            // that gives it, the view keeping it.
            let input = CatalogSchema::Input.take(&mut command).unwrap_or_default();
            let result_schema = CatalogSchema::Result.take(&mut command).unwrap_or_default();
            let hints = take_catalog_hints(&mut command);
            let name = CatalogCommand::name_of(&command)
                .unwrap_or_default()
                .to_owned();
            if exposed(&name, settings) {
                let output = output.then(|| envelope_schema(result_schema.clone()));
                tools.push(tool_of(
                    &CatalogCommand::read(&command),
                    input,
                    output,
                    hints,
                    grants,
                ));
            }
            views.push(CommandView {
                name,
                result_schema,
            });
        }
        // Sorted here for the lookup by name, whatever order the catalogue has; the pages keep
        // the order of the catalogue, that of the names (§3.12.2).
        views.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Self {
            generation,
            listing,
            held: settings.pages_in_session(),
            pages: pages_of(ListKind::Tools, listing, tools, settings)?,
            resource_listing: listing,
            resource_pages: None,
            commands: views,
        })
    }

    /// Takes from `former`, the catalogue served before, its list of resources when this one
    /// makes the same (the same generation, so the same topics, and the same size of a page):
    /// its number, and its pages when they hold the same freshness, so that the host is not
    /// asked its topics again. Another list takes the number `fresh`. Whether the list of
    /// resources is another one.
    pub(crate) fn follow(&mut self, former: Option<&mut Self>, fresh: u64) -> bool {
        match former {
            Some(former) if former.generation == self.generation => {
                let (same_list, same_pages) = self.held.resources_as(&former.held);
                if !same_list {
                    self.resource_listing = fresh;
                    return true;
                }
                self.resource_listing = former.resource_listing;
                if same_pages {
                    self.resource_pages = former.resource_pages.take();
                }
                false
            }
            _ => {
                self.resource_listing = fresh;
                true
            }
        }
    }

    /// The number of its list of resources.
    pub(crate) fn resource_listing(&self) -> u64 {
        self.resource_listing
    }

    /// Serializes the pages of `resources/list` of the topics of events the host listed
    /// (`listed`, the envelope of `event.list_topics`; no topic when it is not one), under the
    /// settings its tools were paged with. Serialized from values made here, it cannot fail;
    /// should it ever, no page is kept, and the next `resources/list` lists the topics again.
    pub(crate) fn list_topics(&mut self, listed: &Value, settings: &McpSettings) {
        let resources = resources_of(listed);
        self.resource_pages = pages_of(
            ListKind::Resources,
            self.resource_listing,
            resources,
            settings,
        )
        .ok();
    }

    /// The rank of the page of the list `kind` at `cursor`: the first one without.
    fn rank_of(&self, kind: ListKind, cursor: Option<&str>) -> Result<usize, UnknownCursor> {
        let Some(cursor) = cursor else {
            return Ok(0);
        };
        let (listing, rank) = cursor.split_once(kind.separator()).ok_or(UnknownCursor)?;
        let listing = u64::from_str_radix(listing, 16).map_err(|_| UnknownCursor)?;
        let rank: usize = rank.parse().map_err(|_| UnknownCursor)?;
        let current = match kind {
            ListKind::Tools => self.listing,
            ListKind::Resources => self.resource_listing,
        };
        if listing != current || rank == 0 {
            return Err(UnknownCursor);
        }
        Ok(rank)
    }

    /// The bytes of the page of `tools/list` at `cursor` (the first one without), its result.
    pub(crate) fn tools_page(&self, cursor: Option<&str>) -> Result<Page, UnknownCursor> {
        let rank = self.rank_of(ListKind::Tools, cursor)?;
        self.pages.get(rank).cloned().ok_or(UnknownCursor)
    }

    /// The bytes of the page of `resources/list` at `cursor` (the first one without), its
    /// result; `None` while the topics are not listed.
    pub(crate) fn resources_page(
        &self,
        cursor: Option<&str>,
    ) -> Result<Option<Page>, UnknownCursor> {
        let rank = self.rank_of(ListKind::Resources, cursor)?;
        match &self.resource_pages {
            None => Ok(None),
            Some(pages) => pages.get(rank).cloned().map(Some).ok_or(UnknownCursor),
        }
    }

    /// The command named `name`.
    pub(crate) fn command(&self, name: &str) -> Option<&CommandView> {
        self.commands
            .binary_search_by(|view| view.name.as_str().cmp(name))
            .ok()
            .map(|index| &self.commands[index])
    }
}

/// The resource of each topic of events the envelope of `event.list_topics` (`listed`) names,
/// in the order of their names: none when it is not that of a list of topics.
fn resources_of(envelope: &Value) -> Vec<Value> {
    let mut entries: Vec<(&str, &str)> = envelope["result"]["topics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|topic| {
            Some((
                topic["name"].as_str()?,
                topic["summary"].as_str().unwrap_or_default(),
            ))
        })
        .collect();
    entries.sort_unstable_by(|a, b| a.0.cmp(b.0));
    entries.dedup_by(|a, b| a.0 == b.0);
    entries
        .iter()
        .map(|(name, summary)| {
            json!({"uri": uri_of(name), "name": name, "title": name, "description": summary,
                   "mimeType": EVENTS_MIME_TYPE})
        })
        .collect()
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

/// The tool of `command`: its name, title and description, the schema of its arguments
/// `input`, the schema of the whole envelope `output` when it gives it (so that
/// `structuredContent` conforms to it, even on failure), and the hints of its class `hints`,
/// moved into its annotations, every one set.
pub(crate) fn tool_of(
    command: &CatalogCommand<'_>,
    input: Value,
    output: Option<Value>,
    hints: Map<String, Value>,
    grants: Grants,
) -> Value {
    let effect_name = command.effect.unwrap_or_default();
    let effect = Effect::parse(effect_name);
    let mut description = String::new();
    command.write_description_head(&mut description);
    description.push_str(&format!(
        "Class of effect: {effect_name}. Undo: {}. For this connection: {}.",
        command.undo.unwrap_or_default(),
        access(effect, command.admin, grants),
    ));
    let mut annotations = hints;
    let title = command.title.map_or(Value::Null, Value::from);
    annotations.insert("title".to_owned(), title.clone());
    let mut tool = json!({
        "name": command.name,
        "title": title,
        "description": description,
        "inputSchema": input,
        "annotations": annotations,
    });
    if let Some(output) = output {
        tool["outputSchema"] = output;
    }
    tool
}

/// The pages of `items` of the list `kind`: `mcp.list_page_size` items each, in their order, the
/// last without cursor, each other with the cursor of the next page of the list `listing`; one
/// empty page when there is no item.
fn pages_of(
    kind: ListKind,
    listing: u64,
    items: Vec<Value>,
    settings: &McpSettings,
) -> Result<Vec<Page>, serde_json::Error> {
    let size = usize::try_from(settings.list_page_size()).unwrap_or(usize::MAX);
    let count = items.len().div_ceil(size).max(1);
    let mut items = items.into_iter();
    let mut pages = Vec::with_capacity(count);
    for index in 0..count {
        // Written member by member, in this order: the hints of cache last, so that the page
        // without them is a slice of it.
        let mut bytes = format!("{{\"{}\":", kind.items()).into_bytes();
        let page: Vec<Value> = items.by_ref().take(size).collect();
        serde_json::to_writer(&mut bytes, &page)?;
        if index + 1 < count {
            bytes.extend_from_slice(b",\"nextCursor\":");
            let cursor = format!("{listing:x}{}{}", kind.separator(), index + 1);
            serde_json::to_writer(&mut bytes, &cursor)?;
        }
        let hints = bytes.len();
        bytes.extend_from_slice(b",\"ttlMs\":");
        bytes.extend_from_slice(settings.list_ttl_ms().to_string().as_bytes());
        // The pages depend on the scopes of the connection: never shared with another.
        bytes.extend_from_slice(b",\"cacheScope\":\"private\"}");
        pages.push(Page {
            bytes: Arc::from(bytes),
            hints,
        });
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
            tool_of(
                &CatalogCommand::read(&command),
                Value::Null,
                None,
                Map::new(),
                grants,
            )["description"]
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

    #[test]
    fn a_deprecated_command_says_what_replaces_it() {
        let command = json!({"name": "demo.total.get", "title": "demo.total.get",
                             "summary": "Add two numbers.", "effect": "observe", "undo": "none",
                             "deprecated": {"replaced_by": "demo.sum.get", "until": "P3"}});
        let grants = McpSettings::default()
            .with_grants(&[Effect::Observe], false, &[])
            .grants();
        assert_eq!(
            tool_of(
                &CatalogCommand::read(&command),
                Value::Null,
                None,
                Map::new(),
                grants,
            )["description"],
            "Add two numbers.\n\nDeprecated: call demo.sum.get instead; this name goes at the end \
             of P3.\n\nClass of effect: observe. Undo: none. For this connection: granted."
        );
        // OpenAPI opens its description with the same head, and marks the operation.
        let full = json!({"commands": [command]}).to_string();
        let openapi: Value = serde_json::from_slice(
            &t3dd_command::catalog_to_openapi(full.as_bytes()).unwrap_or_default(),
        )
        .unwrap_or_default();
        let operation = &openapi["paths"]["/v1/commands/demo.total.get"]["post"];
        assert_eq!(
            operation["description"],
            "Add two numbers.\n\nDeprecated: call demo.sum.get instead; this name goes at the \
             end of P3."
        );
        assert_eq!(operation["deprecated"], true);
    }

    #[test]
    fn a_cursor_names_its_list_and_its_kind() -> Result<(), serde_json::Error> {
        let settings = McpSettings::default()
            .with_exposure(Exposure::All)
            .with_list_page_size(1)
            .unwrap_or_else(|error| panic!("{error}"));
        let full = br#"{"commands": [{"name": "a.b.list"}, {"name": "a.c.list"}]}"#;
        let listed = json!({"result": {"topics": [{"name": "job.progress"},
                                                  {"name": "job.finished"}]}});
        let listing = 3;
        let mut catalogue = Catalogue::build(listing, 1, full, &settings)?;
        // No page of resources before the topics are listed.
        assert!(matches!(catalogue.resources_page(None), Ok(None)));
        catalogue.list_topics(&listed, &settings);
        let page = |kind: ListKind, cursor: Option<&str>| match kind {
            ListKind::Tools => catalogue.tools_page(cursor).ok(),
            ListKind::Resources => catalogue.resources_page(cursor).ok().flatten(),
        };
        let first = |kind: ListKind| -> Result<Value, serde_json::Error> {
            let first = page(kind, None).unwrap_or_else(|| panic!("{kind:?}: a first page"));
            serde_json::from_slice(&first.bytes)
        };
        // The topics in the order of their names.
        assert_eq!(
            first(ListKind::Resources)?["resources"][0]["uri"],
            "t3dd://events/job.finished"
        );
        let next = |kind: ListKind| -> Result<String, serde_json::Error> {
            Ok(first(kind)?["nextCursor"]
                .as_str()
                .unwrap_or_default()
                .to_owned())
        };
        for kind in [ListKind::Tools, ListKind::Resources] {
            assert!(page(kind, Some(&next(kind)?)).is_some(), "{kind:?}");
        }
        // A cursor of one list is never one of the other.
        let tools = next(ListKind::Tools)?;
        assert!(catalogue.resources_page(Some(&tools)).is_err());
        // A cursor of the list before is refused.
        let other = Catalogue::build(listing + 1, 1, full, &settings)?;
        assert!(other.tools_page(Some(&tools)).is_err());
        Ok(())
    }
}
