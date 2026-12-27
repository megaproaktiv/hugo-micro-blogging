# CLAUDE.md – hmb (Hugo Microblogger)

Everything needed to develop, test and release hmb. Keep this file current with every change.

## What hmb is

A desktop app to write short Markdown articles (microblog entries) for a Hugo site: tag sidebar,
tag search, a list with 10 entries per page (title + abstract of at most 3 lines), editor with
preview, snippets (also via a system-wide right-click service on macOS), a menu bar / tray icon,
folder sync with the Hugo site's `content` folder, a Git window (pull, commit, push), profiles
(one per Hugo site) and an MCP server so AI assistants can write and publish entries.

- Rust 2021, eframe/egui 0.32 (glow backend) on winit 0.30. macOS first (Apple Silicon + Intel),
  Windows x86_64 as a cross-compiled release. Linux compiles but is not released.
- UI texts are **German**. Code comments are **English**. Docs for the person (README, doc/, release
  notes, LIESMICH) are German.
- Repo: `megaproaktiv/hugo-micro-blogging`. The git root is the **parent** of `app/`; the cargo
  project is `app/` itself (`app/Cargo.toml`). `dist/`, `target/`, `Cargo.lock` are git-ignored.
- The version lives in `Cargo.toml` only (`env!("CARGO_PKG_VERSION")` everywhere else; shown in the
  window title and the top bar).

## Build, run, test

```sh
cargo build                       # debug build; only the f32-fallback lint from egui calls may warn
cargo test                        # unit + integration tests (temp folders, local bare git repos)
./target/debug/hmb                # open the window
./target/debug/hmb --screenshot shots/now.png   # draw ~120 frames, save PNG, exit
```

`--screenshot` is required by the Craft Anything checks: it opens the window without focus
(`with_active(false)`; macOS `with_activate_ignoring_other_apps(false)` via `event_loop_builder`;
Windows `AlwaysOnBottom`), keeps repainting while unfocused, saves the frame and exits. In screenshot
mode nothing is written to the settings, no tray icon, no MCP HTTP server. With no articles it
shows demo data (`store::write_demo`).

To take screenshots **without the person's real data**, point `HOME` at a temp folder:
`HOME=$T ./target/debug/hmb --doc-fixture $T` builds a sample blog, then
`HOME=$T ./target/debug/hmb --screenshot x.png --doc-view <main|settings|snippets|editor|sync|mcp|git|new>`
(`new` opens a new entry; `HMB_SECTION=aws/lambda` pre-fills its Bereich).
On macOS `dirs` follows `$HOME`, so settings go to `$T/Library/Application Support/hmb/config.json`.
`HMB_OPEN=<id or folder end>` picks the article shown in a screenshot.

Never run long-lived processes (watchers, dev servers) in automation; the app itself is started only
with `--screenshot` or one-shot CLI flags.

### Command line (`src/main.rs`)

| Flag | Effect |
|---|---|
| (none) | open the window |
| `--screenshot <png>` | see above; combine with `--doc-view <name>` |
| `--mcp` | MCP server on stdin/stdout (no window). **Nothing else may print to stdout.** |
| `--sync` / `--full-sync` | one sync of the open profile, prints the log, exits |
| `--snippet [text…] [--source name]` | store a snippet (no text: read stdin – used by the macOS service) |
| `--export-iconset <dir.iconset>` | write the app icon PNGs (used by the release scripts) |
| `--doc-fixture <dir>` | build the sample blog used for doc screenshots |

Env: `HMB_PROFILE=<title>` picks a profile for CLI/MCP use.

### Opt-in tests (skipped unless the variable is set; never point them at the real blog)

`HMB_FIXTURE=<copy of a data folder>`, `HMB_FIXTURE_CONTENT=<content folder>`,
`HMB_MIGRATE=<copy>`, `HMB_REPAIR_FIXTURE=<copy>`, `HMB_HTTP_TEST=1` (real HTTP round trip, uses a
temp HOME), `HMB_ICON_OUT=<dir>` (writes icon PNGs).

## Source layout

| File | Role |
|---|---|
| `src/main.rs` | CLI flags, viewport/NativeOptions, `eframe::run_native` |
| `src/app.rs` | `HmbApp` state and `update()`: polling of threads (sync, git, file picks), `watch_files`, shortcuts, sync start/finish |
| `src/app/editor.rs` | editor: title, date, draft, ID, section picker (`section_picker`, ≤ `MAX_SECTION_LEVELS` = 4 levels from `store::section_dirs`) + own folder (`folder_field`), **tags**, **categories**, abstract, toolbar, edit/split/preview; Alt/Option+↑/↓ moves lines (`store::move_lines`) |
| `src/app/panels.rs` | top bar (profile picker, tag search, Neu, Snippets, Synchronisieren, Git, ⚙), tag sidebar, list with paging |
| `src/app/windows.rs` | settings, news after sync, tag ontology, snippets, right-click service, duplicate repair windows |
| `src/app/git.rs` | Git window (status, suggested commit message, pull/commit/push in a thread) |
| `src/app/mcp_window.rs` | MCP switches, Claude Code command, Kiro entry / "In Kiro eintragen" |
| `src/app/images.rs` | picture insert, drag & drop, **async file dialogs** (`start_pick`/`poll_pick`) |
| `src/app/profiles.rs` | `persist()`, profile switching, `adopt_outside_sync()` |
| `src/app/widgets.rs` | colours (`ACCENT`, `INK`, `MUTED`, `LINE`, `OK`, `WARN`, `DANGER`, `TAGBG/TAGFG`), style, helpers (`mtime`, `show_path` …) |
| `src/store.rs` | config/profiles, article model, frontmatter parse/write, IDs, images, tags, categories, snippets, ontology, pending list |
| `src/sync.rs` | folder sync (file comparison), layout migration, nested-copy repair |
| `src/gitops.rs` | `git` CLI wrapper: repo detection, scope, status grouped by article, commit message, pull/commit/push |
| `src/mcp.rs` | MCP JSON-RPC handler + tools |
| `src/mcp_http.rs` | same handler over Streamable HTTP on 127.0.0.1 (tiny_http) |
| `src/service.rs` | macOS Quick Action "Als hmb-Snippet speichern" (installs a `.workflow`) |
| `src/tray.rs` | menu bar (macOS) / tray (Windows) icon via `tray-icon`; macOS activation via objc2 |
| `src/icon.rs` | the µ icon drawn in code (window icon, iconset export) |
| `src/docfixture.rs` | sample blog for screenshots |
| `build.rs` | Windows only: embeds `release/windows/hmb.ico` + version info with MinGW `windres` |
| `doc/MCP.md` | German guide: set up MCP for Claude Code, Claude Desktop, Kiro; tool list; safety |
| `release/` | `make-dmg.sh` (macOS), `make-windows.sh` (Windows), `NOTES-x.y.z.md`, `README.md`, `windows/` (icon, LIESMICH.txt) |
| `shots/` | screenshots used for checks (`now.png`, `mcp.png`, `installed.png`) |

## Data on disk

### Settings – `dirs::config_dir()/hmb/config.json`

macOS `~/Library/Application Support/hmb/`, Windows `%APPDATA%\hmb\`. `Profiles`:
`active`, `profiles: [Config]`, `mcp_enabled`, `mcp_write`, `mcp_git`, `mcp_http`, `mcp_port` (7341).
`Config` (per profile): `title` (≤ 32 chars, unique), `data_dir`, `content_subdir`, `layout`
(`dated` | `sections`), `default_section`, `image_style` (`figure` | `markdown`), `image_width`,
`author`, `sync_dir`, `client`, `last_sync`, `git_repo`, `git_blog_only`.
Both structs use `#[serde(default)]`; unknown old fields (e.g. `last_tx`) are ignored. A single
old-style config becomes profile 1 (`parse_profiles`); the old `Microblog/` settings folder is still read.

### Articles

Each article is a Hugo page bundle: `<content root>/<folder>/index.md` + its pictures/attachments.
- `content_root()` = `data_dir/content_subdir`; `meta_dir()` = next to the content folder (or the
  Hugo site root when the content folder is inside a Hugo site, see `meta_of` / `hugo_site_of`).
- Layout **dated**: `YYYY/MM/DD/<slug>/index.md`, abstract in frontmatter (`abstract:`).
- Layout **sections**: `<section>/<sub>/<slug>/index.md`, abstract = text before `<!--more-->`.
- Existing articles (sections layout) are moved with `store::move_article(cfg, a, section, folder)`
  (folder rename, ID re-made from the new path, empty parents pruned); the app logs `deleted` + `created`
  and reopens it (`HmbApp::move_current`, editor fields filled by `open_existing`).
- New articles: `store::new_article_in(cfg, title, section, folder)`; `folder` empty = slug of the title,
  a `-2`, `-3` … suffix keeps it unique. The folder is fixed at the first save (`Editor::section/folder`).
  In the sections layout the first level becomes the category if it is one of `CATEGORIES`.
- ID: `YYYY-MM-DD-<folder path joined by ->` (`make_id`); stored as `id:` in frontmatter.
- Frontmatter (`FrontMatter`): `title`, `date` (RFC 3339 with offset), `id`, `draft`, `tags`
  (lower-case, no `#`), `categories`, `abstract`, plus every other field kept in `extra`
  (author, toc, weight …) and written back unchanged.
- **Categories** are a fixed list: `store::CATEGORIES = aws, development, connect, testing, tools`,
  stored lower-case, shown capitalised (`category_label`). Reading accepts a string or a list in
  any case (`[AWS]`, `"aws"`, `aws`). Categories outside the list (old articles) are kept, shown grey
  and can only be removed. The editor row is "Kategorien" under "Tags"; MCP validates against the list.
- Pictures: `store::add_image` / `add_image_bytes` copy into the bundle (slugified name, same bytes
  reused), content-sniffed with `image::guess_format` (svg: `<svg`), max 25 MB. Markup: Hugo
  `{{< figure src=… width=… alt=… >}}` or Markdown `![alt](file)` (`image_markup`).

### Next to the content folder (`meta_dir`)

- `snippets.json` (`[{created, text, source}]`), `tags.json` (ontology `{parents: {child: parent}}`).
- `.hmb-pending.json`: list of local changes (`store::log_tx` / `load_pending`). Only a local note
  for `sync_status` and for the app's file watcher; the sync does not depend on it.
- `.hmb-sync-state.json` (data side only): the sync state, see below. `.hmb-sync.lock`: sync lock.
- Old versions wrote `transactions/transaction-*.json`; they are no longer read or written.
  `migrate_layout` still moves stray old files out of `content/`.

## Sync (`src/sync.rs`)

Local folders only (data content root ↔ `sync_dir`, usually the Hugo site's `content` or
`content/post`); no network, no git. **No transaction files.** Rules (`run`):

1. Scan all files on both sides (hidden files and nested copies `content/…` skipped).
2. Compare each path with the state after the last sync (`.hmb-sync-state.json`: path →
   FNV-1a-64 hash + size/mtime per side; reset when `sync_dir` changes). Hashes are reused when
   size and mtime are unchanged.
3. Same content → nothing. Changed on one side → copy over. Changed on both → newer mtime wins.
   Only on one side and **not known** → new → copy over (this is how hand-added files such as a PDF
   in the blog are kept and fetched). Only on one side, known and unchanged on the other → it was
   deleted there → delete here (empty folders pruned).
4. Guards: a side empty while the state has files → error, nothing changed; more than 20 deletions
   and more than half of the known files → error, nothing changed.
5. `full_sync` ignores the state: never deletes, copies everything missing, newer wins.
6. Afterwards: state saved, pending list cleared, snippets and tag ontology merged both ways
   (`merge_extras`), news per article folder returned (`SyncResult { log, imported }`).

**Never mirror or replace whole article folders** – that deleted hand-added files before 0.4.0.
`SyncLock` (lock file, waits up to 10 s, stale after 10 min) serialises window, CLI and MCP syncs.
The window runs syncs in a thread (`start_sync` / `poll_sync`); CLI/MCP note the time with
`store::record_sync(title)` and the app adopts it when the config file's mtime changes.

Repair tools in the same file: `nested_copies` / `repair_nested` / `resolve_copy` for article copies
one level too deep (`content/content/…`), left by early versions.

## Git (`src/gitops.rs`, `src/app/git.rs`)

Uses the computer's `git` (SSH keys / keychain), `GIT_TERMINAL_PROMPT=0` and
`ssh -o BatchMode=yes` so it never waits for a password. Repo = `Config::git_repo` or the repo
containing the sync folder (else the data folder). `git_blog_only` limits commits to content,
snippets.json, tags.json (`scope`). Pull = `pull --rebase --autostash`; push sets upstream on first push.
Commit message: first line = last changed entry, then "Neu/Geändert/Gelöscht" lists.

## MCP server (`src/mcp.rs`, `src/mcp_http.rs`)

- `hmb --mcp`: JSON-RPC 2.0, one message per line on stdin/stdout, protocol versions
  2025-06-18 / 2025-03-26 / 2024-11-05. While the app runs and `mcp_http` is on, the same handler
  answers `POST http://127.0.0.1:<mcp_port>/mcp` (JSON, no SSE); it refuses non-loopback `Host` and
  foreign web `Origin` headers. `sync_mcp_server()` in `update()` starts/stops it.
- Three switches, re-read from disk on **every** `tools/call`, all default off:
  `mcp_enabled` (read tools), `mcp_write` (`is_write`), `mcp_git` (`is_git`; `publish` needs write too).
- Read: `list_entries`, `get_entry` (incl. `images`), `list_tags`, `list_snippets`, `list_profiles`,
  `sync_status`, `git_status`. Write: `create_entry`, `update_entry` (incl. `categories`, `date`,
  `add_tags`/`remove_tags`), `add_image` (absolute `path` or `data_base64` + `file_name`, appends
  markup unless `insert:false`), `delete_entry`, `set_tag_parent` (cycle check), `add_snippet`, `sync`.
  Git: `git_pull` (+ sync), `publish` (sync → commit → pull --rebase → push).
- Every tool takes `profile` (title); default = the open profile or `HMB_PROFILE`.
- Writes go through `store::save_article` + `store::log_tx`; the app reloads when the pending file
  or `tags.json` changes (`watch_files`, once per second).
- When adding a tool: add schema in `tools()`, handle it in `call()`, add it to `is_write`/`is_git`,
  list it in `mcp_window.rs` and `doc/MCP.md`.

## Rule: never run a modal dialog inside `update()`

Do not call blocking `rfd::FileDialog` (or anything that runs `NSApp runModal`) from `update()`.
The modal spins the run loop while the winit event handler is still active. A drag inside the
panel runs the loop in default mode, winit's queued `CFRunLoopPerformBlock` closure fires,
re-enters the handler and panics. The panic cannot unwind through an ObjC block, so the app
aborts (`panic_cannot_unwind`, SIGABRT, crash in 0.1.0).

Use `HmbApp::start_pick(ctx, PickKind, dir)` in `src/app/images.rs`. It runs
`rfd::AsyncFileDialog` with `pollster::block_on` in a thread and sends the result over a
channel. `poll_pick()` in `update()` applies it. For a new dialog, add a `PickKind` variant
and handle it in `poll_pick`. Inside `egui::Window` closures, only record the request and
call `start_pick` after the closure (see the settings window in `windows.rs`).

Other long work (sync, git) also runs in threads with a channel polled in `update()`; never block
the UI thread.

## Platform notes

- **macOS**: tray via `tray-icon` + objc2 activation; Quick Action service (`service.rs`) writes
  `~/Library/Services/Als hmb-Snippet speichern.workflow` that runs `hmb --snippet`.
- **Windows**: `windows_subsystem = "windows"` in release builds (no console; CLI flags still work,
  `--mcp` uses inherited pipes). Tray in the notification area. The right-click service returns
  "nur auf macOS". Needs OpenGL 2. Settings in `%APPDATA%\hmb`. Git needs Git for Windows in PATH.
- Mac-only hints in the UI are guarded with `cfg!(target_os = "macos")`.

## Releasing

Tools needed once: `rustup target add aarch64-apple-darwin x86_64-apple-darwin x86_64-pc-windows-gnu`,
`brew install mingw-w64` (gives `x86_64-w64-mingw32-gcc`, `-windres`, `-strip`).

1. Bump `version` in `Cargo.toml`; move `## [Unreleased]` in `changelog.md` (Keep a Changelog,
   German entries) to `## [X.Y.Z] - YYYY-MM-DD`; write `release/NOTES-X.Y.Z.md` (German; heading
   "hmb X.Y.Z – Hugo Microblogger", install hints for macOS and Windows, list of changes).
2. `cargo test`, then `./release/make-dmg.sh` → `dist/hmb-X.Y.Z-macos-universal.dmg` (+ `.sha256`)
   and `./release/make-windows.sh` → `dist/hmb-X.Y.Z-windows-x86_64.zip` (+ `.sha256`).
3. Commit only `app/` (the other files in the git root belong to Craft Anything), then
   `git tag -a vX.Y.Z -m "hmb X.Y.Z"` and `git push origin main vX.Y.Z`.
4. `env -u GITHUB_TOKEN gh release create vX.Y.Z dist/hmb-X.Y.Z-macos-universal.dmg dist/hmb-X.Y.Z-macos-universal.dmg.sha256 dist/hmb-X.Y.Z-windows-x86_64.zip dist/hmb-X.Y.Z-windows-x86_64.zip.sha256 --title "hmb X.Y.Z" --notes-file release/NOTES-X.Y.Z.md --latest`

The `GITHUB_TOKEN` in the shell environment gets HTTP 403 for releases; `env -u GITHUB_TOKEN`
makes `gh` use the keyring login, which has `repo` scope.

### DMG details (`release/make-dmg.sh`)

Signs ad hoc unless `SIGN_ID` is set; universal when both Mac targets are installed.
- Do not use `hdiutil create -srcfolder`. Its temporary volume is mounted visibly, Spotlight or
  XProtect scan the fresh app, and the unmount fails with "Ressource ist belegt" (49168).
  The script creates a blank image, attaches it with `-nobrowse` at `dist/work/mnt`, copies
  with `ditto`, detaches (retry, then `-force`) and converts to UDZO.
- If it still fails, check `hdiutil info` for an old `hmb` DMG still mounted under `/Volumes`
  and detach it.

### Windows details (`release/make-windows.sh`)

Cross-compiles `x86_64-pc-windows-gnu` with MinGW, strips the exe, zips it with
`release/windows/LIESMICH.txt` and `changelog.md`. The exe only links Windows system DLLs (UCRT
`api-ms-win-crt-*`, present on Windows 10+). `build.rs` embeds the icon (`release/windows/hmb.ico`,
made from `--export-iconset` PNGs 16–256 px) and version info. Not code-signed → SmartScreen asks once.
The Windows build cannot be started on the Mac (no Wine); test it on a Windows machine.

## Conventions

- Keep UI German and short; explain in small grey text (`MUTED`) under controls.
- Folder/file names come from `store::slugify`; tags via `normalize_tag(s)`; categories via
  `normalize_categories`.
- Never delete user files implicitly; prefer copying and asking (sync rules, duplicate repair).
- Tests that touch the filesystem use `std::env::temp_dir()` + process id and clean up.
- Update `changelog.md`, `README.md`, `doc/MCP.md` and this file with every user-visible change.
