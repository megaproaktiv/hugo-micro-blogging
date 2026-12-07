//! `hmb --mcp`: a Model Context Protocol server on stdin/stdout (JSON-RPC, one message per line).
//!
//! AI assistants such as Claude Code or Kiro start it as a child process. It reads the same
//! settings and folders as the app. Nothing is answered unless "MCP-Server aktivieren" is on in
//! the app, and entries or snippets are only written when "Schreiben erlauben" is on as well.
//! Both switches are read again on every call, so changing them in the app applies at once.
//! Every write is noted as a transaction, exactly like a save in the app.

use crate::store::{self, Article, Config, Ontology};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const SUPPORTED: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

pub const OFF_MSG: &str = "Der MCP-Server ist in hmb ausgeschaltet. In hmb: Einstellungen (⚙) › „MCP-Server …“ › „MCP-Server aktivieren“ einschalten.";
pub const READONLY_MSG: &str = "Schreiben ist für den MCP-Server nicht erlaubt. In hmb: Einstellungen (⚙) › „MCP-Server …“ › „Schreiben erlauben“ einschalten.";

pub fn run() -> i32 {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                let r = json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":format!("Parse error: {e}")}});
                let _ = writeln!(out, "{r}");
                let _ = out.flush();
                continue;
            }
        };
        if let Some(r) = handle_value(msg) {
            let _ = writeln!(out, "{r}");
        }
        let _ = out.flush();
    }
    0
}

/// A message or a batch; `None` when nothing needs an answer (only notifications).
pub fn handle_value(msg: Value) -> Option<Value> {
    match msg {
        Value::Array(batch) => {
            let r: Vec<Value> = batch.iter().filter_map(handle).collect();
            (!r.is_empty()).then_some(Value::Array(r))
        }
        m => handle(&m),
    }
}

/// One JSON-RPC message; `None` for notifications.
fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let id = id?; // notifications (initialized, cancelled …) get no answer
    let result: Result<Value, (i64, String)> = match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or("");
            let version = if SUPPORTED.contains(&asked) { asked } else { SUPPORTED[0] };
            Ok(json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "hmb", "title": "hmb – Hugo Microblogger", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Microblog entries of hmb (Hugo Microblogger): Markdown articles with title, date, tags, abstract (max. 3 lines in the list) and body. Use list_entries to search by tags or text, get_entry to read one, create_entry/update_entry to write (only if the person allowed writing in hmb). Tags are lower-case, without '#'. Texts are usually German."
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools()})),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            if !tools().iter().any(|t| t["name"] == name) {
                Err((-32602, format!("Unknown tool: {name}")))
            } else {
                Ok(match call(name, &args) {
                    Ok(v) => json!({
                        "content": [{"type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default()}],
                        "structuredContent": v,
                        "isError": false
                    }),
                    Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
                })
            }
        }
        "resources/list" => Ok(json!({"resources": []})),
        "prompts/list" => Ok(json!({"prompts": []})),
        _ => Err((-32601, format!("Method not found: {method}"))),
    };
    Some(match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err((code, m)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": m}}),
    })
}

fn profile_prop() -> Value {
    json!({"type": "string", "description": "Profile (Hugo site) title; default: the profile open in hmb."})
}

fn tools() -> Vec<Value> {
    let ro = json!({"readOnlyHint": true, "openWorldHint": false});
    let rw = json!({"readOnlyHint": false, "destructiveHint": false, "openWorldHint": false});
    vec![
        json!({
            "name": "list_entries",
            "title": "Einträge auflisten / suchen",
            "description": "List microblog entries, newest first. Filter by tags (an entry matches a tag if it has the tag or one of its sub-tags) and/or free text in title, abstract and body. Returns id, title, date, tags, abstract and draft flag.",
            "inputSchema": {"type": "object", "properties": {
                "tags": {"type": "array", "items": {"type": "string"}, "description": "All of these tags must match."},
                "text": {"type": "string", "description": "Case-insensitive text search."},
                "limit": {"type": "integer", "minimum": 1, "maximum": 100, "default": 10},
                "offset": {"type": "integer", "minimum": 0, "default": 0},
                "include_drafts": {"type": "boolean", "default": true},
                "profile": profile_prop()
            }},
            "annotations": ro
        }),
        json!({
            "name": "get_entry",
            "title": "Eintrag lesen",
            "description": "Read one entry completely: metadata, abstract, Markdown body and the file path.",
            "inputSchema": {"type": "object", "properties": {
                "id": {"type": "string", "description": "Entry id (e.g. 2026-11-23-post-my-title) or the end of its folder path."},
                "profile": profile_prop()
            }, "required": ["id"]},
            "annotations": ro
        }),
        json!({
            "name": "list_tags",
            "title": "Tags auflisten",
            "description": "All tags with the number of entries and their parent tag in the tag ontology.",
            "inputSchema": {"type": "object", "properties": {"profile": profile_prop()}},
            "annotations": ro
        }),
        json!({
            "name": "list_snippets",
            "title": "Snippets auflisten",
            "description": "Text snippets collected with the right-click service, newest first.",
            "inputSchema": {"type": "object", "properties": {
                "limit": {"type": "integer", "minimum": 1, "maximum": 200, "default": 20},
                "profile": profile_prop()
            }},
            "annotations": ro
        }),
        json!({
            "name": "list_profiles",
            "title": "Profile auflisten",
            "description": "The profiles (one per Hugo site) and which one is open in hmb.",
            "inputSchema": {"type": "object", "properties": {}},
            "annotations": ro
        }),
        json!({
            "name": "create_entry",
            "title": "Neuen Eintrag anlegen",
            "description": "Create a new microblog entry (folder by date and title). Needs 'Schreiben erlauben' in hmb.",
            "inputSchema": {"type": "object", "properties": {
                "title": {"type": "string"},
                "abstract": {"type": "string", "description": "Short summary, at most 3 lines."},
                "body": {"type": "string", "description": "Article in Markdown."},
                "tags": {"type": "array", "items": {"type": "string"}},
                "draft": {"type": "boolean", "default": false},
                "section": {"type": "string", "description": "Only for the sections layout, e.g. aws/lambda."},
                "profile": profile_prop()
            }, "required": ["title"]},
            "annotations": rw
        }),
        json!({
            "name": "update_entry",
            "title": "Eintrag ändern",
            "description": "Change an existing entry; only the given fields change. The folder and id stay the same. Needs 'Schreiben erlauben' in hmb.",
            "inputSchema": {"type": "object", "properties": {
                "id": {"type": "string"},
                "title": {"type": "string"},
                "abstract": {"type": "string"},
                "body": {"type": "string"},
                "tags": {"type": "array", "items": {"type": "string"}, "description": "Replaces all tags."},
                "add_tags": {"type": "array", "items": {"type": "string"}},
                "remove_tags": {"type": "array", "items": {"type": "string"}},
                "draft": {"type": "boolean"},
                "date": {"type": "string", "description": "e.g. 2026-12-07 09:30"},
                "profile": profile_prop()
            }, "required": ["id"]},
            "annotations": rw
        }),
        json!({
            "name": "add_snippet",
            "title": "Snippet speichern",
            "description": "Store a text snippet in hmb (shown in the Snippets window). Needs 'Schreiben erlauben' in hmb.",
            "inputSchema": {"type": "object", "properties": {
                "text": {"type": "string"},
                "profile": profile_prop()
            }, "required": ["text"]},
            "annotations": rw
        }),
    ]
}

fn is_write(name: &str) -> bool {
    matches!(name, "create_entry" | "update_entry" | "add_snippet")
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    let profiles = store::load_profiles();
    if !profiles.mcp_enabled {
        return Err(OFF_MSG.into());
    }
    if is_write(name) && !profiles.mcp_write {
        return Err(READONLY_MSG.into());
    }
    if name == "list_profiles" {
        let list: Vec<Value> = profiles
            .profiles
            .iter()
            .enumerate()
            .map(|(i, c)| json!({"title": c.title, "open": i == profiles.active, "content_folder": c.content_root()}))
            .collect();
        return Ok(json!({"profiles": list}));
    }
    let cfg = pick_profile(&profiles, args)?;
    match name {
        "list_entries" => list_entries(&cfg, args),
        "get_entry" => {
            let arts = store::load_articles(&cfg);
            let a = find(&arts, str_arg(args, "id").unwrap_or_default())?;
            Ok(full(&cfg, a))
        }
        "list_tags" => {
            let arts = store::load_articles(&cfg);
            let onto = Ontology::load(&cfg.meta_dir());
            let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
            for a in &arts {
                for t in &a.tags {
                    *counts.entry(t.clone()).or_default() += 1;
                }
            }
            for (c, p) in &onto.parents {
                counts.entry(c.clone()).or_default();
                counts.entry(p.clone()).or_default();
            }
            let tags: Vec<Value> = counts
                .iter()
                .map(|(t, n)| json!({"tag": t, "entries": n, "parent": onto.parent(t)}))
                .collect();
            Ok(json!({"tags": tags}))
        }
        "list_snippets" => {
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20).clamp(1, 200) as usize;
            let mut s = store::load_snippets(&cfg.meta_dir());
            s.sort_by(|a, b| b.created.cmp(&a.created));
            let v: Vec<Value> = s
                .iter()
                .take(limit)
                .map(|s| json!({"created": s.created, "text": s.text, "source": s.source}))
                .collect();
            Ok(json!({"snippets": v}))
        }
        "add_snippet" => {
            let text = str_arg(args, "text").unwrap_or_default();
            if text.trim().is_empty() {
                return Err("text ist leer.".into());
            }
            store::add_snippet(&cfg.meta_dir(), text, "MCP")?;
            Ok(json!({"stored": true}))
        }
        "create_entry" => {
            let title = str_arg(args, "title").unwrap_or_default().trim().to_string();
            if title.is_empty() {
                return Err("title fehlt.".into());
            }
            let section = str_arg(args, "section").map(String::from).unwrap_or_else(|| cfg.default_section.clone());
            let mut a = store::new_article(&cfg, &title, &section);
            a.abstract_ = str_arg(args, "abstract").unwrap_or_default().trim().to_string();
            a.body = str_arg(args, "body").unwrap_or_default().to_string();
            a.tags = store::normalize_tags(&strings(args, "tags"));
            a.draft = args.get("draft").and_then(|v| v.as_bool()).unwrap_or(false);
            store::save_article(&cfg, &a)?;
            store::log_tx(&cfg, &a, "created")?;
            Ok(json!({"created": summary(&a), "file": a.file(&cfg.data_dir)}))
        }
        "update_entry" => {
            let arts = store::load_articles(&cfg);
            let mut a = find(&arts, str_arg(args, "id").unwrap_or_default())?.clone();
            if let Some(t) = str_arg(args, "title") {
                a.title = t.trim().to_string();
            }
            if let Some(t) = str_arg(args, "abstract") {
                a.abstract_ = t.trim().to_string();
            }
            if let Some(t) = str_arg(args, "body") {
                a.body = t.to_string();
            }
            if args.get("tags").is_some() {
                a.tags = strings(args, "tags");
            }
            a.tags.extend(strings(args, "add_tags"));
            let remove: Vec<String> = strings(args, "remove_tags").iter().map(|t| store::normalize_tag(t)).collect();
            a.tags = store::normalize_tags(&a.tags);
            a.tags.retain(|t| !remove.contains(t));
            if let Some(d) = args.get("draft").and_then(|v| v.as_bool()) {
                a.draft = d;
            }
            if let Some(d) = str_arg(args, "date") {
                a.date = store::parse_date(d).ok_or_else(|| format!("Datum nicht lesbar: {d}"))?;
            }
            store::save_article(&cfg, &a)?;
            store::log_tx(&cfg, &a, "updated")?;
            Ok(json!({"updated": summary(&a)}))
        }
        _ => Err(format!("Unknown tool: {name}")),
    }
}

fn pick_profile(p: &store::Profiles, args: &Value) -> Result<Config, String> {
    let want = str_arg(args, "profile")
        .map(String::from)
        .or_else(|| std::env::var("HMB_PROFILE").ok())
        .filter(|s| !s.trim().is_empty());
    match want {
        None => Ok(p.active().clone()),
        Some(w) => p
            .profiles
            .iter()
            .find(|c| c.title.eq_ignore_ascii_case(w.trim()))
            .cloned()
            .ok_or_else(|| format!("Profil „{w}“ gibt es nicht. Vorhanden: {}", p.titles().join(", "))),
    }
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str())
}

fn strings(args: &Value, key: &str) -> Vec<String> {
    match args.get(key) {
        Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
        Some(Value::String(s)) => s.split([',', ' ']).filter(|t| !t.is_empty()).map(String::from).collect(),
        _ => vec![],
    }
}

fn find<'a>(arts: &'a [Article], id: &str) -> Result<&'a Article, String> {
    let id = id.trim().trim_matches('/');
    if id.is_empty() {
        return Err("id fehlt.".into());
    }
    arts.iter()
        .find(|a| a.id == id)
        .or_else(|| arts.iter().find(|a| a.rel_dir == id || a.rel_dir.ends_with(&format!("/{id}"))))
        .ok_or_else(|| format!("Kein Eintrag mit der ID „{id}“."))
}

fn summary(a: &Article) -> Value {
    json!({
        "id": a.id,
        "title": a.title,
        "date": a.date.format("%Y-%m-%d %H:%M").to_string(),
        "tags": a.tags,
        "abstract": a.abstract_,
        "draft": a.draft,
        "folder": a.rel_dir,
    })
}

fn full(cfg: &Config, a: &Article) -> Value {
    let mut v = summary(a);
    v["body"] = json!(a.body);
    v["file"] = json!(a.file(&cfg.data_dir));
    v
}

fn list_entries(cfg: &Config, args: &Value) -> Result<Value, String> {
    let arts = store::load_articles(cfg);
    let onto = Ontology::load(&cfg.meta_dir());
    let want: Vec<_> = strings(args, "tags")
        .iter()
        .map(|t| onto.descendants(&store::normalize_tag(t)))
        .collect();
    let text = str_arg(args, "text").unwrap_or_default().to_lowercase();
    let drafts = args.get("include_drafts").and_then(|v| v.as_bool()).unwrap_or(true);
    let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10).clamp(1, 100) as usize;
    let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let hits: Vec<&Article> = arts
        .iter()
        .filter(|a| drafts || !a.draft)
        .filter(|a| want.iter().all(|set| a.tags.iter().any(|t| set.contains(t))))
        .filter(|a| {
            text.is_empty()
                || a.title.to_lowercase().contains(&text)
                || a.abstract_.to_lowercase().contains(&text)
                || a.body.to_lowercase().contains(&text)
        })
        .collect();
    let page: Vec<Value> = hits.iter().skip(offset).take(limit).map(|a| summary(a)).collect();
    Ok(json!({"total": hits.len(), "offset": offset, "entries": page}))
}
