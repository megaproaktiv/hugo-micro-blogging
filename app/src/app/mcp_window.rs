//! Window "MCP-Server": switch the MCP server on and off, allow writing, let it listen on a
//! local address while the app runs (`mcp_http.rs`), and short notes on how to add it to
//! Claude Code and Kiro – by address, or as a program the assistant starts (`hmb --mcp`).

use super::widgets::show_path;
use super::*;
use crate::mcp_http;
use eframe::egui::{CornerRadius, Margin, RichText, Stroke};
use std::path::Path;

/// The program file AI assistants start (`…/hmb.app/Contents/MacOS/hmb`).
pub(super) fn exe_path() -> String {
    std::env::current_exe()
        .ok()
        .map(|p| p.canonicalize().unwrap_or(p))
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "/Applications/hmb.app/Contents/MacOS/hmb".into())
}

/// How an assistant reaches hmb.
#[derive(Clone)]
enum Link {
    Url(String),
    Program(String),
}

fn claude_command(l: &Link) -> String {
    match l {
        Link::Url(u) => format!("claude mcp add --transport http --scope user hmb {u}"),
        Link::Program(exe) => format!("claude mcp add --scope user hmb -- '{exe}' --mcp"),
    }
}

fn kiro_entry(l: &Link) -> serde_json::Value {
    match l {
        Link::Url(u) => serde_json::json!({ "url": u, "disabled": false, "autoApprove": [] }),
        Link::Program(exe) => serde_json::json!({ "command": exe, "args": ["--mcp"], "disabled": false, "autoApprove": [] }),
    }
}

fn kiro_json(l: &Link) -> String {
    let v = serde_json::json!({ "mcpServers": { "hmb": kiro_entry(l) } });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

fn kiro_config() -> std::path::PathBuf {
    dirs::home_dir().unwrap_or_default().join(".kiro").join("settings").join("mcp.json")
}

/// Adds (or updates) the `hmb` entry in Kiro's user MCP settings, keeping every other entry.
fn add_to_kiro(l: &Link) -> Result<std::path::PathBuf, String> {
    let path = kiro_config();
    let mut v: serde_json::Value = match std::fs::read_to_string(&path) {
        Ok(t) if !t.trim().is_empty() => serde_json::from_str(&t)
            .map_err(|e| format!("{} ist kein gültiges JSON ({e}) – bitte von Hand eintragen.", show_path(&path)))?,
        _ => serde_json::json!({}),
    };
    let Some(obj) = v.as_object_mut() else {
        return Err(format!("{} hat ein unerwartetes Format – bitte von Hand eintragen.", show_path(&path)));
    };
    let servers = obj.entry("mcpServers").or_insert_with(|| serde_json::json!({}));
    let Some(servers) = servers.as_object_mut() else {
        return Err("„mcpServers“ hat ein unerwartetes Format – bitte von Hand eintragen.".into());
    };
    servers.insert("hmb".into(), kiro_entry(l));
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    std::fs::write(&path, text + "\n").map_err(|e| e.to_string())?;
    Ok(path)
}

fn in_kiro(l: &Link) -> bool {
    let entry = std::fs::read_to_string(kiro_config())
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("mcpServers")?.get("hmb").cloned());
    let Some(e) = entry else { return false };
    match l {
        Link::Url(u) => e.get("url").and_then(|x| x.as_str()) == Some(u.as_str()),
        Link::Program(exe) => e.get("command").and_then(|x| x.as_str()) == Some(exe.as_str()),
    }
}

fn code_box(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(Color32::from_rgb(243, 244, 246))
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).monospace().size(12.0).color(INK)).wrap());
        });
}

impl HmbApp {
    /// Short state for the settings window.
    pub(super) fn mcp_state(&self) -> (String, Color32) {
        let p = &self.profiles;
        if !p.mcp_enabled {
            return ("aus".into(), MUTED);
        }
        let rights = match (p.mcp_write, p.mcp_git) {
            (true, true) => "lesen, schreiben, veröffentlichen",
            (true, false) => "lesen und schreiben",
            (false, true) => "lesen und git pull",
            (false, false) => "nur lesen",
        };
        match (&self.mcp_server, &self.mcp_server_err) {
            (Some(s), _) => (format!("✔ aktiv ({rights}) – horcht auf {}", mcp_http::url(s.port)), OK),
            (None, Some(e)) if p.mcp_http => (format!("⚠ {e}"), WARN),
            _ => (format!("✔ aktiv ({rights})"), OK),
        }
    }

    /// Starts or stops the local HTTP server to match the switches (called every frame).
    pub(super) fn sync_mcp_server(&mut self) {
        let p = &self.profiles;
        let want = p.mcp_enabled && p.mcp_http && self.screenshot.is_none() && !self.demo;
        let port = p.mcp_port;
        if !want {
            self.mcp_server = None;
            self.mcp_server_err = None;
            self.mcp_tried_port = None;
            return;
        }
        if self.mcp_server.as_ref().map(|s| s.port) == Some(port) || self.mcp_tried_port == Some(port) {
            return;
        }
        self.mcp_server = None; // frees the old port first
        self.mcp_tried_port = Some(port);
        match mcp_http::HttpServer::start(port) {
            Ok(s) => {
                self.mcp_server = Some(s);
                self.mcp_server_err = None;
            }
            Err(e) => self.mcp_server_err = Some(e),
        }
    }

    pub(super) fn mcp_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut changed = false;
        let mut copied: Option<&'static str> = None;
        let mut kiro = false;
        let exe = exe_path();
        let max_h = (ctx.screen_rect().height() - 120.0).max(240.0);
        egui::Window::new("MCP-Server")
            .open(&mut open)
            .default_width(600.0)
            .collapsible(false)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                    ui.label(
                        RichText::new(
                            "Mit dem MCP-Server können KI-Assistenten wie Claude Code oder Kiro deine Einträge lesen, nach Tags suchen und – wenn du es erlaubst – Einträge schreiben, Bilder hochladen, synchronisieren und den Blog veröffentlichen.",
                        )
                        .color(INK),
                    );
                    ui.add_space(8.0);
                    let p = &mut self.profiles;
                    changed |= ui
                        .checkbox(&mut p.mcp_enabled, RichText::new("MCP-Server aktivieren").strong())
                        .changed();
                    ui.add_enabled_ui(p.mcp_enabled, |ui| {
                        changed |= ui
                            .checkbox(&mut p.mcp_write, "Schreiben erlauben (Einträge anlegen, ändern, löschen, Bilder, Tags, Snippets, Synchronisieren)")
                            .changed();
                        changed |= ui
                            .checkbox(&mut p.mcp_git, "Git und Veröffentlichen erlauben (git pull, commit und push mit deiner Git-Anmeldung)")
                            .on_hover_text("Veröffentlichen schickt Einträge über Git ins Repository deines Blogs – sie sind danach öffentlich, sobald die Seite neu gebaut wird.")
                            .changed();
                        ui.horizontal(|ui| {
                            changed |= ui
                                .checkbox(&mut p.mcp_http, "Als Server auf lokaler Adresse horchen, solange hmb läuft – Port")
                                .changed();
                            ui.add_enabled_ui(p.mcp_http, |ui| {
                                changed |= ui
                                    .add(egui::DragValue::new(&mut p.mcp_port).range(1024..=65535).speed(0.0))
                                    .changed();
                            });
                        });
                    });
                    let (state, color) = self.mcp_state();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Status:").small().color(MUTED));
                        ui.label(RichText::new(state).small().color(color));
                        ui.label(
                            RichText::new(format!("· Profil: „{}“ (das gerade geöffnete)", self.cfg.title))
                                .small()
                                .color(MUTED),
                        );
                    });
                    ui.label(
                        RichText::new("Nur dieser Rechner kann sich verbinden (127.0.0.1). Schalter gelten sofort, auch für schon verbundene Assistenten. Jede Änderung landet wie in der App beim nächsten Synchronisieren im Blog.")
                            .small()
                            .color(MUTED),
                    );

                    ui.separator();
                    ui.label(RichText::new("Verbinden über").strong());
                    let url_ok = self.profiles.mcp_http;
                    if !url_ok {
                        self.mcp_via_url = false;
                    }
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(url_ok, |ui| {
                            ui.radio_value(&mut self.mcp_via_url, true, "Adresse (hmb muss laufen, auch in der Menüleiste)");
                        });
                        ui.radio_value(&mut self.mcp_via_url, false, "Programm (der Assistent startet hmb selbst)");
                    });
                    let link = if self.mcp_via_url {
                        Link::Url(mcp_http::url(self.profiles.mcp_port))
                    } else {
                        Link::Program(exe.clone())
                    };

                    ui.add_space(4.0);
                    ui.label(RichText::new("In Claude Code einbinden").strong());
                    ui.label(RichText::new("Einmal im Terminal ausführen, danach in Claude Code mit /mcp prüfen:").small().color(MUTED));
                    code_box(ui, &claude_command(&link));
                    if ui.button("Befehl kopieren").clicked() {
                        ui.ctx().copy_text(claude_command(&link));
                        copied = Some("Befehl für Claude Code kopiert – im Terminal einfügen.");
                    }

                    ui.separator();
                    ui.label(RichText::new("In Kiro einbinden").strong());
                    ui.label(
                        RichText::new(format!(
                            "„In Kiro eintragen“ ergänzt {} – oder in Kiro: Kiro-Seitenleiste › MCP-Server › Konfiguration öffnen und diesen Eintrag einfügen:",
                            show_path(&kiro_config())
                        ))
                        .small()
                        .color(MUTED),
                    );
                    code_box(ui, &kiro_json(&link));
                    ui.horizontal(|ui| {
                        if ui.button("➕  In Kiro eintragen").clicked() {
                            kiro = true;
                        }
                        if ui.button("Eintrag kopieren").clicked() {
                            ui.ctx().copy_text(kiro_json(&link));
                            copied = Some("Eintrag für Kiro kopiert.");
                        }
                        if in_kiro(&link) {
                            ui.label(RichText::new("✔ in Kiro eingetragen").small().color(OK));
                        }
                    });
                    ui.label(
                        RichText::new("Amazon Q Developer CLI: derselbe Eintrag in ~/.aws/amazonq/mcp.json.")
                            .small()
                            .color(MUTED),
                    );

                    ui.separator();
                    ui.label(
                        RichText::new("Werkzeuge: list_entries, get_entry, list_tags, list_snippets, list_profiles, sync_status, git_status · mit Schreibrecht: create_entry, update_entry, add_image, delete_entry, set_tag_parent, add_snippet, sync · mit Git: git_pull, publish (braucht auch Schreibrecht). Anleitung: doc/MCP.md")
                            .small()
                            .color(MUTED),
                    );
                    if cfg!(target_os = "macos") && !self.mcp_via_url && !Path::new(&exe).starts_with("/Applications") {
                        ui.label(
                            RichText::new(format!("⚠ hmb läuft gerade nicht aus „Programme“ ({exe}). Nach dem Installieren hier erneut kopieren bzw. eintragen."))
                                .small()
                                .color(WARN),
                        );
                    }
                    if kiro {
                        match add_to_kiro(&link) {
                            Ok(p) => self.set_status(format!("In Kiro eingetragen ({}) – Kiro lädt den Server neu.", show_path(&p)), true),
                            Err(e) => self.set_status(format!("Nicht eingetragen: {e}"), false),
                        }
                    }
                });
            });
        if changed {
            if !self.profiles.mcp_enabled {
                self.profiles.mcp_write = false;
                self.profiles.mcp_git = false;
            }
            if self.profiles.mcp_http {
                self.mcp_via_url = true;
            }
            self.mcp_tried_port = None; // try again with the new settings
            self.sync_mcp_server();
            if !self.demo && self.screenshot.is_none() {
                match self.persist() {
                    Ok(()) => {
                        let (s, _) = self.mcp_state();
                        self.set_status(format!("MCP-Server: {s}"), true);
                    }
                    Err(e) => self.set_status(format!("Einstellung nicht gespeichert: {e}"), false),
                }
            }
        }
        if let Some(msg) = copied {
            self.set_status(msg, true);
        }
        if !open {
            self.show_mcp = false;
        }
    }
}
