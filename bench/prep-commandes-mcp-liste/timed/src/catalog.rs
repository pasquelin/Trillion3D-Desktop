//! The synthetic catalogue: `count` tools with realistic schemas, input and output (about
//! 1.5 KiB a tool once serialized: nested objects, enumerations, bounds), drawn from a seed;
//! plus the echo tool that `tools/call` calls. The same catalogue for `rmcp` and for the
//! witnesses; its pages serialized once for `bytes`, at each request for `serialize`, from the
//! same types `rmcp` serializes.

use crate::fields;
use bench_runner::SplitMix64;
use rmcp::model::{CacheScope, ListToolsResult, Tool};
use serde_json::{Map, Value, json};
use std::sync::Arc;

/// The name of the echo tool.
pub const ECHO: &str = "bench.echo";

/// The version of the protocol the client asks for and our servers check, without session
/// (the demand).
pub const PROTOCOL: &str = "2026-07-28";

/// One of `words` (never empty: the lists below), drawn on the generator every bench shares, the
/// same sequence from the same seed.
fn pick<'a>(draw: &mut SplitMix64, words: &[&'a str]) -> &'a str {
    words[draw.below(words.len() as u64) as usize]
}

/// The domains a tool's name starts with (`<domain>.<verb>_<index>`).
const DOMAINS: [&str; 12] = [
    "scene", "entity", "asset", "render", "physics", "audio", "frame", "settings", "module",
    "project", "job", "event",
];
/// The verbs of a tool's name and of its description.
const VERBS: [&str; 10] = [
    "list", "get", "set", "create", "destroy", "move", "inspect", "rename", "import", "export",
];
/// The nouns of the string arguments of a tool's input schema.
const NOUNS: [&str; 12] = [
    "target", "layer", "source", "name", "path", "group", "filter", "anchor", "parent", "variant",
    "profile", "channel",
];
/// The values of the `mode` enumeration of an input schema: a tool offers the first ones.
const MODES: [&str; 6] = ["fast", "exact", "preview", "deferred", "strict", "lenient"];
/// The values of the `code` enumeration of an output schema: a tool answers with the first
/// ones.
const CODES: [&str; 8] = [
    "ok",
    "invalid_argument",
    "not_found",
    "busy",
    "module_absent",
    "denied",
    "conflict",
    "internal",
];
/// The fewest modes a tool offers, and the spread drawn above it (2 to 5 of the six).
const MODES_FEWEST: usize = 2;
const MODES_SPREAD: u64 = 4;
/// The fewest codes a tool answers with, and the spread drawn above it (3 to 7 of the eight).
const CODES_FEWEST: usize = 3;
const CODES_SPREAD: u64 = 5;
/// Fixed (math): what the index of a tool is multiplied by before it is mixed (exclusive or)
/// with the seed: it sets the draws of each tool apart from those of the others. Any odd number
/// would do (an odd multiplier keeps two indices apart); part of what the catalogue is, not a
/// setting.
const TOOL_MIX: u64 = 0x2545_F491_4F6C_DD1D;

fn string_property(draw: &mut SplitMix64, noun: &str) -> Value {
    json!({
        "type": "string",
        "description": format!("The {noun} the command acts on, by its stable name."),
        "pattern": "^[a-z0-9_.:/-]+$",
        "minLength": 1,
        "maxLength": 64 + draw.below(192),
    })
}

fn input_schema(draw: &mut SplitMix64) -> Map<String, Value> {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for k in 0..1 + draw.below(2) {
        let noun = pick(draw, &NOUNS);
        let key = format!("{noun}{k}");
        properties.insert(key.clone(), string_property(draw, noun));
        if k == 0 {
            required.push(json!(key));
        }
    }
    let modes = &MODES[..MODES_FEWEST + draw.below(MODES_SPREAD) as usize];
    properties.insert(
        "mode".into(),
        json!({ "type": "string", "enum": modes, "default": modes[0],
                "description": "How the command runs: each mode trades speed for exactness." }),
    );
    properties.insert(
        "count".into(),
        json!({ "type": "integer", "minimum": 0, "maximum": 1 + draw.below(100_000) }),
    );
    properties.insert(
        "options".into(),
        json!({
            "type": "object",
            "properties": {
                "dry_run": { "type": "boolean", "default": false,
                             "description": "Say what would change, change nothing." },
                "tags": { "type": "array", "maxItems": 16,
                          "items": { "type": "string", "maxLength": 32 } },
                "range": {
                    "type": "object",
                    "properties": {
                        "from": { "type": "number", "minimum": -1e6, "maximum": 1e6 },
                        "to": { "type": "number", "minimum": -1e6, "maximum": 1e6 },
                    },
                    "required": ["from", "to"],
                    "additionalProperties": false,
                },
            },
            "additionalProperties": false,
        }),
    );
    let mut schema = Map::new();
    schema.insert("type".into(), json!("object"));
    schema.insert("properties".into(), Value::Object(properties));
    schema.insert("required".into(), Value::Array(required));
    schema.insert("additionalProperties".into(), json!(false));
    schema
}

fn output_schema(draw: &mut SplitMix64) -> Map<String, Value> {
    let codes = &CODES[..CODES_FEWEST + draw.below(CODES_SPREAD) as usize];
    let mut schema = Map::new();
    schema.insert("type".into(), json!("object"));
    schema.insert(
        "properties".into(),
        json!({
            "ok": { "type": "boolean" },
            "code": { "type": "string", "enum": codes },
            "step": { "type": "integer", "minimum": 0 },
            "value": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "maxLength": 64 },
                    "changed": { "type": "integer", "minimum": 0 },
                },
                "additionalProperties": true,
            },
        }),
    );
    schema.insert("required".into(), json!(["ok", "code"]));
    schema
}

/// The tool `index` of the catalogue drawn from `seed`.
fn tool(index: u64, seed: u64) -> Tool {
    let mut draw = SplitMix64::new(seed ^ index.wrapping_mul(TOOL_MIX));
    let domain = pick(&mut draw, &DOMAINS);
    let verb = pick(&mut draw, &VERBS);
    let name = format!("{domain}.{verb}_{index:04}");
    let description = format!(
        "{verb} in {domain}: acts on the objects the arguments name, at the next boundary of \
         the frame; read-only when `dry_run` is set."
    );
    let mut tool = Tool::new(name, description, Arc::new(input_schema(&mut draw)));
    tool.title = Some(format!("{verb} ({domain}, {index})"));
    tool.output_schema = Some(Arc::new(output_schema(&mut draw)));
    tool
}

/// The echo tool: its arguments come back as its result.
fn echo_tool() -> Tool {
    let mut schema = Map::new();
    schema.insert("type".into(), json!("object"));
    schema.insert("additionalProperties".into(), json!(true));
    Tool::new(ECHO, "Returns its arguments.", Arc::new(schema))
}

/// The catalogue: the echo tool, then `count` drawn tools, in the order of their names.
pub fn catalogue(count: u64, seed: u64) -> Vec<Tool> {
    let mut tools: Vec<Tool> = (0..count).map(|k| tool(k, seed)).collect();
    tools.push(echo_tool());
    tools.sort_by(|a, b| a.name.cmp(&b.name));
    tools
}

/// The cursor of the page that starts at `start`.
pub fn cursor(start: usize) -> String {
    start.to_string()
}

/// The page of `tools` that starts at the cursor (`None`: the first), `page` tools at most;
/// with the cursor of the next page when there is one, and the caching hints of the design's
/// `all` exposure (a long `ttlMs`, `cacheScope: private`), so that `rmcp` adds none of its own.
pub fn page(
    tools: &[Tool],
    cursor_text: Option<&str>,
    page: usize,
    ttl_ms: u64,
) -> Result<ListToolsResult, String> {
    let start = match cursor_text {
        None => 0,
        Some(text) => text
            .parse::<usize>()
            .ok()
            .filter(|s| *s <= tools.len())
            .ok_or_else(|| bench_runner::unknown(fields::CURSOR, text))?,
    };
    let end = start.saturating_add(page.max(1)).min(tools.len());
    Ok(ListToolsResult {
        tools: tools[start..end].to_vec(),
        next_cursor: (end < tools.len()).then(|| cursor(end)),
        ttl_ms: Some(ttl_ms),
        cache_scope: Some(CacheScope::Private),
        ..ListToolsResult::default()
    })
}

/// A page serialized, by its cursor (`None`: the first).
pub type SerializedPage = (Option<String>, Vec<u8>);

/// Every page of the catalogue, serialized as `rmcp` serializes a result, by its cursor:
/// the answers of `bytes`, made once.
pub fn serialized_pages(
    tools: &[Tool],
    page_size: usize,
    ttl_ms: u64,
) -> Result<Vec<SerializedPage>, String> {
    let mut pages = Vec::new();
    let mut at: Option<String> = None;
    loop {
        let result = page(tools, at.as_deref(), page_size, ttl_ms)?;
        let text = serde_json::to_vec(&result).map_err(|e| e.to_string())?;
        pages.push((at, text));
        match result.next_cursor {
            Some(c) => at = Some(c),
            None => return Ok(pages),
        }
    }
}

/// The mean size of a drawn tool once serialized, in bytes.
pub fn mean_tool_bytes(tools: &[Tool]) -> f64 {
    let drawn: Vec<&Tool> = tools.iter().filter(|t| t.name != ECHO).collect();
    let total: usize = drawn
        .iter()
        .map(|t| serde_json::to_vec(t).map_or(0, |v| v.len()))
        .sum();
    total as f64 / drawn.len().max(1) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_is_about_one_and_a_half_kibibyte() {
        let tools = catalogue(500, 20_261_117);
        let mean = mean_tool_bytes(&tools);
        assert!((1400.0..=1700.0).contains(&mean), "{mean}");
    }

    #[test]
    fn the_catalogue_is_drawn_again_the_same() {
        let a = serde_json::to_string(&catalogue(50, 7)).unwrap_or_default();
        let b = serde_json::to_string(&catalogue(50, 7)).unwrap_or_default();
        assert_eq!(a, b);
        assert_ne!(
            a,
            serde_json::to_string(&catalogue(50, 8)).unwrap_or_default()
        );
    }

    #[test]
    fn pages_cover_the_catalogue_once() {
        let tools = catalogue(250, 1);
        let pages = serialized_pages(&tools, 100, 1).unwrap_or_default();
        assert_eq!(pages.len(), 3);
        assert_eq!(pages[0].0, None);
        assert_eq!(pages[1].0.as_deref(), Some("100"));
        let whole = page(&tools, None, usize::MAX, 1);
        assert!(whole.is_ok_and(|p| p.tools.len() == 251 && p.next_cursor.is_none()));
        assert!(page(&tools, Some("999"), 10, 1).is_err());
    }
}
