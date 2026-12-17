use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::clipboard::{self, ArboardClipboard};
use crate::generator::{generate, PasswordOptions};
use crate::models::Entry;
use crate::session::Session;
use crate::storage::VaultStore;

const IDLE_TIMEOUT: Duration = Duration::from_secs(300);
const CLIPBOARD_CLEAR: Duration = Duration::from_secs(15);

#[derive(Default)]
struct Draft {
    title: String,
    username: String,
    password: String,
    url: String,
    notes: String,
}

pub struct VaultApp {
    store: VaultStore,
    session: Session,
    master_input: String,
    confirm_input: String,
    error: Option<String>,
    status: Option<String>,
    search: String,
    selected_id: Option<String>,
    reveal: bool,
    draft: Draft,
    change_open: bool,
    change_old: String,
    change_new: String,
    change_confirm: String,
}

impl VaultApp {
    pub fn new() -> Self {
        Self {
            store: VaultStore::new(VaultStore::default_path()),
            session: Session::new(),
            master_input: String::new(),
            confirm_input: String::new(),
            error: None,
            status: None,
            search: String::new(),
            selected_id: None,
            reveal: false,
            draft: Draft::default(),
            change_open: false,
            change_old: String::new(),
            change_new: String::new(),
            change_confirm: String::new(),
        }
    }

    fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    }

    fn touch(&mut self) {
        self.session.touch();
    }

    fn note_activity(&mut self, changed: bool) {
        if changed {
            self.touch();
        }
    }

    fn persist(&mut self) {
        if let Some(data) = self.session.data() {
            if let Err(e) = self.store.save(data) {
                self.error = Some(format!("Could not save vault: {e}"));
            }
        }
    }

    fn filtered_entries(&self) -> Vec<Entry> {
        let needle = self.search.to_lowercase();
        self.session
            .data()
            .map(|d| {
                d.data.entries
                    .iter()
                    .filter(|e| {
                        needle.is_empty()
                            || e.title.to_lowercase().contains(&needle)
                            || e.username.to_lowercase().contains(&needle)
                            || e.url.to_lowercase().contains(&needle)
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    fn select(&mut self, entry: &Entry) {
        self.selected_id = Some(entry.id.clone());
        self.draft.title = entry.title.clone();
        self.draft.username = entry.username.clone();
        self.draft.password = entry.password.clone();
        self.draft.url = entry.url.clone();
        self.draft.notes = entry.notes.clone();
        self.reveal = false;
    }

    fn copy_password(&mut self, value: String) {
        match ArboardClipboard::new() {
            Ok(board) => {
                clipboard::copy_and_clear(board, value, CLIPBOARD_CLEAR);
                self.status = Some("Password copied — clipboard clears shortly".into());
            }
            Err(e) => self.error = Some(format!("Clipboard unavailable: {e}")),
        }
        self.touch();
    }

    fn locked_ui(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(80.0);
                ui.heading("Vault");
                ui.add_space(20.0);

                if !self.store.exists() {
                    ui.label("Create a master password for your new vault.");
                } else {
                    ui.label("Enter your master password to unlock.");
                }
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    ui.label("Master password:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.master_input).password(true),
                    );
                });

                if !self.store.exists() {
                    ui.horizontal(|ui| {
                        ui.label("Confirm:        ");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.confirm_input).password(true),
                        );
                    });
                }

                ui.add_space(10.0);
                let button_label = if self.store.exists() {
                    "Unlock"
                } else {
                    "Create vault"
                };
                if ui.button(button_label).clicked() {
                    if self.master_input.is_empty() {
                        self.error = Some("Master password cannot be empty".into());
                    } else if !self.store.exists() && self.master_input != self.confirm_input {
                        self.error = Some("Master passwords do not match".into());
                    } else {
                        let result = if self.store.exists() {
                            self.store.open(&self.master_input)
                        } else {
                            self.store
                                .create(&self.master_input)
                                .and_then(|_| self.store.open(&self.master_input))
                        };
                        match result {
                            Ok(data) => {
                                self.session.unlock(data);
                                self.master_input.clear();
                                self.confirm_input.clear();
                                self.error = None;
                                self.status = Some("Vault unlocked".into());
                            }
                            Err(e) => {
                                self.error =
                                    Some("Wrong master password or corrupted vault".into());
                                let _ = e;
                            }
                        }
                    }
                }

                if let Some(err) = &self.error {
                    ui.add_space(8.0);
                    ui.colored_label(egui::Color32::RED, err);
                }
                if let Some(status) = &self.status {
                    ui.add_space(8.0);
                    ui.label(status);
                }
            });
        });
    }

    fn unlocked_ui(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if self.session.is_unlocked()
            && self.session.idle_elapsed(now) >= IDLE_TIMEOUT
        {
            self.session.lock();
            self.selected_id = None;
            self.draft = Draft::default();
            self.status = Some("Locked after inactivity".into());
        }

        let remaining = IDLE_TIMEOUT.saturating_sub(self.session.idle_elapsed(now));
        let secs = remaining.as_secs();

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Vault");
                ui.label(format!("Auto-lock in {:02}:{:02}", secs / 60, secs % 60));
                if ui.button("Lock").clicked() {
                    self.session.lock();
                    self.selected_id = None;
                    self.draft = Draft::default();
                    self.error = None;
                }
                if ui.button("Change master password").clicked() {
                    self.change_open = true;
                }
            });
        });

        egui::SidePanel::left("entries").default_width(280.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Search:");
                if ui
                    .add(egui::TextEdit::singleline(&mut self.search).desired_width(160.0))
                    .changed()
                {
                    self.note_activity(true);
                }
            });
            ui.separator();
            if ui.button("+ New entry").clicked() {
                let entry = Entry::new(
                    "Untitled".into(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                );
                self.select(&entry);
                if let Some(data) = self.session.data_mut() {
                    data.data.entries.push(entry);
                }
                self.persist();
                self.touch();
            }
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for entry in self.filtered_entries() {
                    let selected = self.selected_id.as_deref() == Some(entry.id.as_str());
                    if ui
                        .selectable_label(selected, entry.title.as_str())
                        .clicked()
                    {
                        self.select(&entry);
                        self.touch();
                    }
                    ui.label(
                        egui::RichText::new(entry.username.as_str())
                            .small()
                            .color(egui::Color32::GRAY),
                    );
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.selected_id.is_none() {
                ui.centered_and_justified(|ui| {
                    ui.label("Select an entry or create a new one.");
                });
                return;
            }

            ui.horizontal(|ui| {
                ui.label("Title:");
                if ui.text_edit_singleline(&mut self.draft.title).changed() {
                    self.note_activity(true);
                }
            });
            ui.horizontal(|ui| {
                ui.label("Username:");
                if ui.text_edit_singleline(&mut self.draft.username).changed() {
                    self.note_activity(true);
                }
            });
            ui.horizontal(|ui| {
                ui.label("Password:");
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.draft.password)
                            .password(!self.reveal),
                    )
                    .changed()
                {
                    self.note_activity(true);
                }
                if ui.checkbox(&mut self.reveal, "Reveal").changed() {
                    self.touch();
                }
            });
            ui.horizontal(|ui| {
                ui.label("URL:");
                if ui.text_edit_singleline(&mut self.draft.url).changed() {
                    self.note_activity(true);
                }
            });
            ui.label("Notes:");
            if ui
                .add(
                    egui::TextEdit::multiline(&mut self.draft.notes)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                )
                .changed()
            {
                self.note_activity(true);
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Copy").clicked() {
                    self.copy_password(self.draft.password.clone());
                }
                if ui.button("Generate").clicked() {
                    match generate(&PasswordOptions::default()) {
                        Ok(p) => {
                            self.draft.password = p;
                            self.status = Some("Generated a new password (not saved yet)".into());
                        }
                        Err(e) => self.error = Some(e.to_string()),
                    }
                    self.touch();
                }
                if ui.button("Save").clicked() {
                    let id = self.selected_id.clone();
                    if let Some(id) = id {
                        if let Some(data) = self.session.data_mut() {
                            if let Some(entry) = data.data.entries.iter_mut().find(|e| e.id == id) {
                                entry.title = self.draft.title.clone();
                                entry.username = self.draft.username.clone();
                                entry.password = self.draft.password.clone();
                                entry.url = self.draft.url.clone();
                                entry.notes = self.draft.notes.clone();
                                entry.updated_at = Self::now_secs();
                            }
                        }
                        self.persist();
                        self.status = Some("Saved".into());
                        self.touch();
                    }
                }
                if ui.button("Delete").clicked() {
                    if let Some(id) = self.selected_id.clone() {
                        if let Some(data) = self.session.data_mut() {
                            data.data.entries.retain(|e| e.id != id);
                        }
                        self.selected_id = None;
                        self.draft = Draft::default();
                        self.persist();
                        self.touch();
                    }
                }
            });

            if let Some(err) = &self.error {
                ui.add_space(8.0);
                ui.colored_label(egui::Color32::RED, err);
            }
            if let Some(status) = &self.status {
                ui.add_space(8.0);
                ui.label(status);
            }
        });

        let mut change_open = self.change_open;
        egui::Window::new("Change master password")
            .open(&mut change_open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Current:");
                    if ui
                        .add(egui::TextEdit::singleline(&mut self.change_old).password(true))
                        .changed()
                    {
                        self.note_activity(true);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("New:");
                    if ui
                        .add(egui::TextEdit::singleline(&mut self.change_new).password(true))
                        .changed()
                    {
                        self.note_activity(true);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Confirm:");
                    if ui
                        .add(egui::TextEdit::singleline(&mut self.change_confirm).password(true))
                        .changed()
                    {
                        self.note_activity(true);
                    }
                });
                if ui.button("Change").clicked() {
                    if self.change_new != self.change_confirm {
                        self.error = Some("New passwords do not match".into());
                    } else if self.change_new.is_empty() {
                        self.error = Some("New password cannot be empty".into());
                    } else {
                        let old = self.change_old.clone();
                        let new = self.change_new.clone();
                        if let Some(session) = self.session.data_mut() {
                            match self.store.change_master(session, &old, &new) {
                                Ok(()) => {
                                    self.error = None;
                                    self.status = Some("Master password changed".into());
                                    self.change_open = false;
                                }
                                Err(_) => {
                                    self.error =
                                        Some("Current master password is wrong".into());
                                }
                            }
                        }
                        self.change_old.clear();
                        self.change_new.clear();
                        self.change_confirm.clear();
                    }
                    self.touch();
                }
            });
        self.change_open = change_open;
    }
}

impl eframe::App for VaultApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(500));
        if self.session.is_unlocked() {
            self.unlocked_ui(ctx);
        } else {
            self.locked_ui(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_resets_idle_clock() {
        let mut app = VaultApp::new();
        std::thread::sleep(Duration::from_millis(20));
        let before = app.session.idle_elapsed(Instant::now());
        app.note_activity(true);
        assert!(app.session.idle_elapsed(Instant::now()) < before);
    }
}
