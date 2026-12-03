//! Architecture rule 3: `docs/protocol-v1.md` is the contract. For every golden
//! fixture under `tests/fixtures/rpc/`, the method must have a row in the
//! Methods table, and every top-level result field (the keys of `changed` for
//! a mutation result) and every first-level field of objects in result arrays
//! must be named in backticks in that method's section of the doc. Every
//! method the dispatcher serves must have a row too.
//!
//! A method's section is its table row, every paragraph or bullet that names
//! the method in backticks, and the paragraphs or bullets that name a shape
//! (a capitalised backticked word such as `HorizonView`) those mention, one
//! level deep. A field counts as named when it is a whole word inside a
//! backticked span there, so `{from, to, value}` names all three.

use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/rpc");
const DOC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/protocol-v1.md");

/// Paragraphs and list bullets: a bullet ends at the next bullet or blank line.
fn blocks(doc: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for line in doc.lines() {
        let starts = line.starts_with("- ") || line.starts_with('|') || line.starts_with('#');
        if line.trim().is_empty() || (starts && !current.is_empty()) {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            if line.trim().is_empty() {
                continue;
            }
        }
        current.push_str(line);
        current.push('\n');
        if line.starts_with('|') || line.starts_with('#') {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// The text inside backticks.
fn spans(text: &str) -> Vec<&str> {
    text.split('`').skip(1).step_by(2).collect()
}

fn words(span: &str) -> impl Iterator<Item = &str> {
    span.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
}

/// Whether `text` names `name` in backticks, alone or as `name.field`/`name {…}`.
fn names(text: &str, name: &str) -> bool {
    spans(text).iter().any(|span| {
        span.strip_prefix(name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', ' ', '{', '[', '(', '+']))
    })
}

fn methods(blocks: &[String]) -> Vec<String> {
    blocks
        .iter()
        .filter_map(|b| b.strip_prefix("| `"))
        .filter_map(|b| b.split('`').next())
        .filter(|m| {
            m.chars()
                .all(|c| c.is_ascii_lowercase() || c == '.' || c == '_')
        })
        .map(str::to_owned)
        .collect()
}

fn method_of(fixture: &str, methods: &[String]) -> Option<String> {
    let longest = methods
        .iter()
        .filter(|m| {
            let stem = m.replace('.', "_");
            fixture == stem || fixture.starts_with(&format!("{stem}_"))
        })
        .max_by_key(|m| m.len())
        .cloned();
    // `status_running` and `day_tracking` are `status.get` and `day.get`,
    // unless the next word names a served method (`review_save`).
    let mut words = fixture.split('_');
    let first = words.next().unwrap_or(fixture);
    let served = |m: &str| salah_protocol::Dispatcher::methods().any(|s| s == m);
    let named = words.next().map(|w| format!("{first}.{w}"));
    longest.or_else(|| match named {
        Some(named) if served(&named) => Some(named),
        _ => Some(format!("{first}.get")).filter(|m| methods.contains(m)),
    })
}

fn section(blocks: &[String], method: &str) -> String {
    let row = format!("| `{method}` |");
    let mut text: String = blocks
        .iter()
        .filter(|b| b.starts_with(&row) || (!b.starts_with('|') && names(b, method)))
        .map(String::as_str)
        .collect();
    if text.contains("mutation result")
        && let Some(block) = blocks.iter().find(|b| b.contains("A mutation result is"))
    {
        text.push_str(block);
    }
    let shapes: BTreeSet<String> = spans(&text)
        .iter()
        .flat_map(|s| words(s))
        .filter(|w| w.starts_with(|c: char| c.is_ascii_uppercase()))
        .map(str::to_owned)
        .collect();
    for block in blocks.iter().filter(|b| !b.starts_with('|')) {
        if shapes.iter().any(|shape| names(block, shape)) {
            text.push_str(block);
        }
    }
    text
}

fn fields(result: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let objects_of = |array: &Vec<Value>, out: &mut BTreeSet<String>| {
        for value in array {
            if let Value::Object(map) = value {
                out.extend(map.keys().cloned());
            }
        }
    };
    match result {
        Value::Array(array) => objects_of(array, &mut out),
        Value::Object(map) => {
            for (key, value) in map {
                out.insert(key.clone());
                match value {
                    Value::Array(array) => objects_of(array, &mut out),
                    Value::Object(inner) if key == "changed" => {
                        out.extend(inner.keys().map(|k| format!("changed.{k}")));
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    // Placeholder keys (maps keyed by id) are data, not fields.
    out.retain(|f| !f.contains("<id:"));
    out
}

#[test]
fn every_fixture_method_and_field_is_in_the_protocol_doc() {
    let doc = fs::read_to_string(DOC).unwrap();
    let blocks = blocks(&doc);
    let methods = methods(&blocks);
    for served in salah_protocol::Dispatcher::methods() {
        assert!(
            methods.iter().any(|m| m == served),
            "`{served}` is served but has no row in the Methods table"
        );
    }
    let changed_list = blocks
        .iter()
        .find(|b| b.contains("A mutation result is"))
        .expect("the mutation result paragraph")
        .as_str();
    let mut missing = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(FIXTURES)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    entries.sort();
    assert!(!entries.is_empty());
    for path in entries {
        let fixture = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let Some(method) = method_of(&fixture, &methods) else {
            missing.push(format!("{fixture}: no documented method"));
            continue;
        };
        if !methods.contains(&method) {
            missing.push(format!("{fixture}: `{method}` has no row in Methods"));
            continue;
        }
        let response: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let Some(result) = response.get("result") else {
            continue;
        };
        let text = section(&blocks, &method);
        for field in fields(result) {
            // `changed` keys must be in the mutation result's list itself.
            let (text, word) = match field.strip_prefix("changed.") {
                Some(word) => (changed_list, word),
                None => (text.as_str(), field.as_str()),
            };
            if !spans(text).iter().any(|s| words(s).any(|w| w == word)) {
                missing.push(format!("{fixture} ({method}): `{field}`"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "fields in fixtures but not in docs/protocol-v1.md:\n{}",
        missing.join("\n")
    );
}
