//! `hmb --mcp`: a Model Context Protocol server on stdin/stdout (JSON-RPC, one message per line).
//!
//! AI assistants such as Claude Code or Kiro start it as a child process. It reads the same
//! settings and folders as the app. Nothing is answered unless "MCP-Server aktivieren" is on in
//! the app, and entries or snippets are only written when "Schreiben erlauben" is on as well.
//! Both switches are read again on every call, so changing them in the app applies at once.
//! Every write reaches the Hugo site with the next sync, exactly like a save in the app.

use crate::gitops;
use crate::store::{self, Article, Config, Ontology};
use crate::sync;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const SUPPORTED: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

pub const OFF_MSG: &str = "Der MCP-Server ist in hmb ausgeschaltet. In hmb: Einstellungen (⚙) › „MCP-Server …“ › „MCP-Server aktivieren“ einschalten.";
pub const READONLY_MSG: &str = "Schreiben ist für den MCP-Server nicht erlaubt. In hmb: Einstellungen (⚙) › „MCP-Server …“ › „Schreiben erlauben“ einschalten.";
pub const NOGIT_MSG: &str = "Git und Veröffentlichen sind für den MCP-Server nicht erlaubt. In hmb: Einstellungen (⚙) › „MCP-Server …“ › „Git und Veröffentlichen erlauben“ einschalten.";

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
                "instructions": "Microblog entries of hmb (Hugo Microblogger): Markdown articles with title, date, tags, abstract (max. 3 lines in the list) and body. Use list_entries to search by tags or text, get_entry to read one, create_entry/update_entry/add_image to write (only if the person allowed writing in hmb). Typical publishing flow: git_pull (fetch the blog repository and sync new entries in), create_entry, add_image, then publish (sync into the Hugo content folder, git commit and push; needs 'Git und Veröffentlichen erlauben'). Tags are lower-case, without '#'. Categories: only aws, development, connect, testing, tools. Texts are usually German."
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
                "categories": {"type": "array", "items": {"type": "string", "enum": ["aws", "development", "connect", "testing", "tools"]}, "description": "Hugo categories; only these five exist."},
                "draft": {"type": "boolean", "default": false},
                "section": {"type": "string", "description": "Only for the sections layout, e.g. aws/lambda (at most 4 levels)."},
                "folder": {"type": "string", "description": "The entry's own folder name; default: made from the title."},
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
                "categories": {"type": "array", "items": {"type": "string", "enum": ["aws", "development", "connect", "testing", "tools"]}, "description": "Hugo categories; replaces all categories; only these five exist."},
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
        json!({
            "name": "add_image",
            "title": "Bild hochladen",
            "description": "Add a picture (png, jpg, gif, webp, svg) to an entry: it is stored in the entry's folder (Hugo page bundle) and, unless insert is false, the image markup (Hugo figure shortcode or Markdown, as set in hmb) is appended to the body. Give either path (a file on this computer) or data_base64 with file_name. Needs 'Schreiben erlauben' in hmb.",
            "inputSchema": {"type": "object", "properties": {
                "id": {"type": "string", "description": "Entry id."},
                "path": {"type": "string", "description": "Absolute path of a picture file on this computer."},
                "data_base64": {"type": "string", "description": "The picture itself, base64 encoded (max. 25 MB)."},
                "file_name": {"type": "string", "description": "File name for data_base64, e.g. diagram.png."},
                "insert": {"type": "boolean", "default": true, "description": "Append the image markup to the body."},
                "profile": profile_prop()
            }, "required": ["id"]},
            "annotations": rw
        }),
        json!({
            "name": "delete_entry",
            "title": "Eintrag löschen",
            "description": "Delete an entry with its folder and pictures. The deletion reaches the Hugo site with the next sync/publish. Needs 'Schreiben erlauben' in hmb.",
            "inputSchema": {"type": "object", "properties": {
                "id": {"type": "string"},
                "profile": profile_prop()
            }, "required": ["id"]},
            "annotations": {"readOnlyHint": false, "destructiveHint": true, "idempotentHint": true, "openWorldHint": false}
        }),
        json!({
            "name": "set_tag_parent",
            "title": "Tag einordnen",
            "description": "Edit the tag ontology: make parent the parent tag of tag (an entry with tag then also matches a search for parent). An empty or missing parent makes tag a main tag again. Needs 'Schreiben erlauben' in hmb.",
            "inputSchema": {"type": "object", "properties": {
                "tag": {"type": "string"},
                "parent": {"type": "string"},
                "profile": profile_prop()
            }, "required": ["tag"]},
            "annotations": rw
        }),
        json!({
            "name": "sync_status",
            "title": "Sync-Stand",
            "description": "Local changes waiting for the next sync, the last sync, and the sync folder (the content folder of the Hugo site).",
            "inputSchema": {"type": "object", "properties": {"profile": profile_prop()}},
            "annotations": ro
        }),
        json!({
            "name": "sync",
            "title": "Synchronisieren",
            "description": "Sync the local entries with the sync folder (the Hugo site's content folder) by comparing the files: new and changed files are copied in both directions (newer wins if both changed); a file is only deleted if it existed on both sides at the last sync and was deleted on one side since, so files added by hand are never deleted. full=true ignores the last state and never deletes. Local folders only, no network. Needs 'Schreiben erlauben' in hmb.",
            "inputSchema": {"type": "object", "properties": {
                "full": {"type": "boolean", "default": false},
                "profile": profile_prop()
            }},
            "annotations": rw
        }),
        json!({
            "name": "git_status",
            "title": "Git-Stand",
            "description": "Branch, commits ahead/behind, and which blog entries are new, changed or deleted since the last commit in the blog's Git repository, plus the suggested commit message. Local only, no network.",
            "inputSchema": {"type": "object", "properties": {"profile": profile_prop()}},
            "annotations": ro
        }),
        json!({
            "name": "git_pull",
            "title": "Git Pull",
            "description": "git pull --rebase --autostash in the blog's repository (uses this computer's Git login), then sync so new entries from the repository show up in hmb (sync needs 'Schreiben erlauben'). Needs 'Git und Veröffentlichen erlauben' in hmb.",
            "inputSchema": {"type": "object", "properties": {
                "sync_after": {"type": "boolean", "default": true},
                "profile": profile_prop()
            }},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "openWorldHint": true}
        }),
        json!({
            "name": "publish",
            "title": "Veröffentlichen",
            "description": "Publish: sync the local entries into the Hugo content folder, git commit the blog content (message given or suggested from the changed entries), git pull --rebase, git push. The site is rebuilt by whatever builds it from the repository (e.g. GitHub Actions). Needs 'Schreiben erlauben' and 'Git und Veröffentlichen erlauben' in hmb.",
            "inputSchema": {"type": "object", "properties": {
                "message": {"type": "string", "description": "Commit message; default: suggested from the changes."},
                "sync_first": {"type": "boolean", "default": true},
                "profile": profile_prop()
            }},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "openWorldHint": true}
        }),
    ]
}

fn is_write(name: &str) -> bool {
    matches!(name, "create_entry" | "update_entry" | "add_snippet" | "add_image" | "delete_entry" | "set_tag_parent" | "sync" | "publish")
}

fn is_git(name: &str) -> bool {
    matches!(name, "git_pull" | "publish")
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    let profiles = store::load_profiles();
    if !profiles.mcp_enabled {
        return Err(OFF_MSG.into());
    }
    if is_write(name) && !profiles.mcp_write {
        return Err(READONLY_MSG.into());
    }
    if is_git(name) && !profiles.mcp_git {
        return Err(NOGIT_MSG.into());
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
            let mut v = full(&cfg, a);
            v["images"] = json!(store::article_images(&cfg, a));
            Ok(v)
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
            let mut a = store::new_article_in(&cfg, &title, &section, str_arg(args, "folder").unwrap_or_default());
            a.abstract_ = str_arg(args, "abstract").unwrap_or_default().trim().to_string();
            a.body = str_arg(args, "body").unwrap_or_default().to_string();
            a.tags = store::normalize_tags(&strings(args, "tags"));
            if args.get("categories").is_some() {
                a.categories = categories(args)?;
            }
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
            if args.get("categories").is_some() {
                a.categories = categories(args)?;
            }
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
        "add_image" => add_image(&cfg, args),
        "delete_entry" => {
            let arts = store::load_articles(&cfg);
            let a = find(&arts, str_arg(args, "id").unwrap_or_default())?.clone();
            store::delete_article(&cfg, &a)?;
            store::log_tx(&cfg, &a, "deleted")?;
            Ok(json!({"deleted": summary(&a)}))
        }
        "set_tag_parent" => {
            let tag = store::normalize_tag(str_arg(args, "tag").unwrap_or_default());
            if tag.is_empty() {
                return Err("tag fehlt.".into());
            }
            let parent = store::normalize_tag(str_arg(args, "parent").unwrap_or_default());
            let meta = cfg.meta_dir();
            let mut onto = Ontology::load(&meta);
            if parent.is_empty() {
                onto.parents.remove(&tag);
            } else {
                if parent == tag || onto.would_cycle(&tag, &parent) {
                    return Err(format!("„{parent}“ liegt schon unter „{tag}“ – das ergäbe einen Kreis."));
                }
                onto.parents.insert(tag.clone(), parent.clone());
            }
            onto.save(&meta)?;
            Ok(json!({"tag": tag, "parent": onto.parent(&tag)}))
        }
        "sync_status" => {
            let pending: Vec<Value> = store::load_pending(&cfg.meta_dir())
                .iter()
                .map(|e| json!({"action": e.action, "id": e.id, "title": e.title, "path": e.path, "time": e.time}))
                .collect();
            Ok(json!({
                "pending": pending,
                "last_sync": cfg.last_sync,
                "data_folder": cfg.content_root(),
                "sync_folder": (!cfg.sync_dir.as_os_str().is_empty()).then(|| cfg.sync_dir.clone()),
                "problem": sync::folder_problem(&cfg),
            }))
        }
        "sync" => run_sync(&cfg, args.get("full").and_then(|v| v.as_bool()).unwrap_or(false)),
        "git_status" => {
            let repo = gitops::repo_for(&cfg)?;
            let scope = gitops::scope(&cfg, &repo);
            let st = gitops::status(&repo, &scope)?;
            Ok(git_status_json(&repo, &st))
        }
        "git_pull" => {
            let repo = gitops::repo_for(&cfg)?;
            let out = gitops::pull(&repo)?;
            let mut v = json!({"repository": repo, "git_pull": out});
            if args.get("sync_after").and_then(|v| v.as_bool()).unwrap_or(true) {
                v["sync"] = if !profiles.mcp_write {
                    json!({"skipped": READONLY_MSG})
                } else if cfg.sync_dir.as_os_str().is_empty() {
                    json!({"skipped": "Kein Sync-Ordner eingestellt."})
                } else {
                    run_sync(&cfg, false)?
                };
            }
            Ok(v)
        }
        "publish" => publish(&cfg, args),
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

/// The `categories` argument; only the fixed list is accepted.
fn categories(args: &Value) -> Result<Vec<String>, String> {
    let list = store::normalize_categories(&strings(args, "categories"));
    if let Some(bad) = list.iter().find(|c| !store::CATEGORIES.contains(&c.as_str())) {
        return Err(format!("Kategorie „{bad}“ gibt es nicht. Erlaubt: {}", store::CATEGORIES.join(", ")));
    }
    Ok(list)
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
        "categories": a.categories,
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

/// Sync with the sync folder and store the new sync state in the profile (the app reloads it).
fn run_sync(cfg: &Config, full_sync: bool) -> Result<Value, String> {
    let r = if full_sync { sync::full_sync(cfg) } else { sync::sync(cfg) }?;
    store::record_sync(&cfg.title)?;
    let imported: Vec<Value> = r
        .imported
        .iter()
        .take(100)
        .map(|e| json!({"action": e.action, "id": e.id, "title": e.title, "client": e.client}))
        .collect();
    Ok(json!({"log": r.log, "imported": imported, "imported_total": r.imported.len()}))
}

fn git_status_json(repo: &std::path::Path, st: &gitops::Status) -> Value {
    let changes: Vec<Value> = st
        .changes
        .iter()
        .map(|c| json!({"kind": c.kind.label(), "title": c.title, "folder": c.dir}))
        .collect();
    json!({
        "repository": repo,
        "branch": st.branch,
        "ahead": st.ahead,
        "behind": st.behind,
        "changes": changes,
        "other_files": st.other,
        "suggested_message": gitops::commit_message(st),
    })
}

fn publish(cfg: &Config, args: &Value) -> Result<Value, String> {
    let mut steps: Vec<Value> = Vec::new();
    let has_sync = !cfg.sync_dir.as_os_str().is_empty();
    if args.get("sync_first").and_then(|v| v.as_bool()).unwrap_or(true) && has_sync {
        let r = run_sync(cfg, false).map_err(|e| format!("Synchronisieren fehlgeschlagen: {e}"))?;
        steps.push(json!({"step": "sync", "result": r}));
    }
    let repo = gitops::repo_for(cfg)?;
    let scope = gitops::scope(cfg, &repo);
    let st = gitops::status(&repo, &scope)?;
    if st.is_clean() {
        steps.push(json!({"step": "commit", "result": "Nichts Neues zu committen."}));
    } else {
        let msg = str_arg(args, "message")
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| gitops::commit_message(&st));
        let out = gitops::commit(&repo, &scope, &msg).map_err(|e| format!("git commit fehlgeschlagen: {e}"))?;
        steps.push(json!({"step": "commit", "message": msg, "result": out}));
    }
    let out = gitops::pull(&repo).map_err(|e| format!("git pull fehlgeschlagen (nichts gepusht): {e}"))?;
    steps.push(json!({"step": "pull", "result": out}));
    let out = gitops::push(&repo).map_err(|e| format!("git push fehlgeschlagen: {e}"))?;
    steps.push(json!({"step": "push", "result": out}));
    let after = gitops::status(&repo, &scope).ok();
    Ok(json!({
        "published": true,
        "repository": repo,
        "steps": steps,
        "after": after.map(|s| git_status_json(&repo, &s)),
    }))
}

fn add_image(cfg: &Config, args: &Value) -> Result<Value, String> {
    let arts = store::load_articles(cfg);
    let mut a = find(&arts, str_arg(args, "id").unwrap_or_default())?.clone();
    let file = match (str_arg(args, "path"), str_arg(args, "data_base64")) {
        (Some(p), _) if !p.trim().is_empty() => {
            let p = std::path::Path::new(p.trim());
            if !p.is_absolute() {
                return Err("path muss ein absoluter Pfad sein.".into());
            }
            store::add_image(cfg, &a, p)?
        }
        (_, Some(data)) if !data.trim().is_empty() => {
            let name = str_arg(args, "file_name").unwrap_or("bild.png");
            let name = std::path::Path::new(name)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "bild.png".into());
            // also accept a data URL ("data:image/png;base64,…")
            let data = data.rsplit_once("base64,").map(|(_, d)| d).unwrap_or(data);
            let bytes = decode_base64(data)?;
            store::add_image_bytes(cfg, &a, &name, &bytes)?
        }
        _ => return Err("path oder data_base64 fehlt.".into()),
    };
    let markup = store::image_markup(cfg, &file);
    let insert = args.get("insert").and_then(|v| v.as_bool()).unwrap_or(true);
    let mut inserted = false;
    if insert && !a.body.contains(&format!("\"{file}\"")) && !a.body.contains(&format!("({file})")) {
        if !a.body.is_empty() && !a.body.ends_with('\n') {
            a.body.push('\n');
        }
        if !a.body.is_empty() {
            a.body.push('\n');
        }
        a.body.push_str(&markup);
        a.body.push('\n');
        store::save_article(cfg, &a)?;
        inserted = true;
    }
    store::log_tx(cfg, &a, "updated")?;
    Ok(json!({"file": file, "markup": markup, "inserted": inserted, "entry": summary(&a)}))
}

/// Standard or URL-safe base64; whitespace is ignored.
fn decode_base64(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut buf, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return Err("data_base64 ist kein gültiges Base64.".into()),
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
        if out.len() > store::MAX_IMAGE_BYTES {
            return Err(format!("Das Bild ist größer als {} MB.", store::MAX_IMAGE_BYTES / 1024 / 1024));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        assert_eq!(decode_base64("aGVsbG8gd29ybGQ=").unwrap(), b"hello world");
        assert_eq!(decode_base64("aGVs\nbG8").unwrap(), b"hello");
        assert!(decode_base64("a*b").is_err());
    }

    #[test]
    fn every_tool_has_a_schema_and_rights() {
        for t in tools() {
            let n = t["name"].as_str().unwrap();
            assert!(t["inputSchema"]["type"] == "object", "{n}");
            if is_git(n) {
                assert!(n == "git_pull" || is_write(n), "{n}");
            }
        }
    }
}
