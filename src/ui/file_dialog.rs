//! Small dialogs for creating, renaming, and deleting files and folders.

use std::path::{Path, PathBuf};

use crate::ui::theme;
use eframe::egui;

/// The result of a file dialog the user confirmed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileDialogResult {
    CreateFile { parent: PathBuf, name: String },
    CreateFolder { parent: PathBuf, name: String },
    Rename { from: PathBuf, to: PathBuf },
    Delete { path: PathBuf },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum FileDialogKind {
    #[default]
    NewFile,
    NewFolder,
    Rename,
    Delete,
}

/// State for the file operation dialogs (new / rename / delete).
#[derive(Default)]
pub struct FileDialog {
    open: bool,
    kind: FileDialogKind,
    parent: PathBuf,
    from: PathBuf,
    name: String,
    error: Option<String>,
    dirty: bool,
}

impl FileDialog {
    pub fn open_new_file(&mut self, parent: &Path) {
        self.open = true;
        self.kind = FileDialogKind::NewFile;
        self.parent = parent.to_path_buf();
        self.from = parent.to_path_buf();
        self.name.clear();
        self.error = None;
    }

    pub fn open_new_folder(&mut self, parent: &Path) {
        self.open = true;
        self.kind = FileDialogKind::NewFolder;
        self.parent = parent.to_path_buf();
        self.from = parent.to_path_buf();
        self.name.clear();
        self.error = None;
    }

    pub fn open_rename(&mut self, path: &Path) {
        self.open = true;
        self.kind = FileDialogKind::Rename;
        self.from = path.to_path_buf();
        self.parent = path.parent().unwrap_or(Path::new(".")).to_path_buf();
        self.name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.error = None;
    }

    pub fn open_delete(&mut self, path: &Path, dirty: bool) {
        self.open = true;
        self.kind = FileDialogKind::Delete;
        self.from = path.to_path_buf();
        self.parent = path.to_path_buf();
        self.name.clear();
        self.error = None;
        self.dirty = dirty;
    }

    /// Draw the dialog; returns the confirmed operation, if any.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<FileDialogResult> {
        if !self.open {
            return None;
        }

        let mut close = false;
        let mut result = None;

        let title = match self.kind {
            FileDialogKind::NewFile => "New File",
            FileDialogKind::NewFolder => "New Folder",
            FileDialogKind::Rename => "Rename",
            FileDialogKind::Delete => "Delete",
        };

        let viewport = ctx.viewport_rect();
        egui::Window::new(title)
            .id(egui::Id::unique("file_dialog"))
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .constrain_to(viewport)
            .default_pos(viewport.center())
            .pivot(egui::Align2::CENTER_CENTER)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(match self.kind {
                        FileDialogKind::NewFile => format!(
                            "Create a new file inside \"{}\"?",
                            self.parent.display()
                        ),
                        FileDialogKind::NewFolder => format!(
                            "Create a new folder inside \"{}\"?",
                            self.parent.display()
                        ),
                        FileDialogKind::Rename => format!("Rename \"{}\"?", self.from.display()),
                        FileDialogKind::Delete => {
                            if self.dirty {
                                format!(
                                    "Delete \"{}\"? It has unsaved changes; they will be lost.",
                                    self.from.display()
                                )
                            } else {
                                format!("Delete \"{}\"?", self.from.display())
                            }
                        }
                    })
                    .strong(),
                );

                if self.kind == FileDialogKind::Delete {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "This cannot be undone. Open tabs for the file or one of its\nchildren may be closed.",
                        )
                        .small(),
                    );
                    ui.add_space(10.0);
                    let enter = crate::ui::confirm_with_enter(ui);
                    let escape = crate::ui::cancel_with_escape(ui);
                    ui.horizontal(|ui| {
                        if ui.button("Delete").clicked() || enter {
                            result = Some(FileDialogResult::Delete {
                                path: self.from.clone(),
                            });
                            close = true;
                        }
                        if ui.button("Cancel").clicked() || escape {
                            close = true;
                        }
                    });
                } else {
                    let hint: String = if self.kind == FileDialogKind::Rename {
                        self.from.to_string_lossy().into_owned()
                    } else if self.kind == FileDialogKind::NewFile {
                        "index.html".to_owned()
                    } else {
                        "about".to_owned()
                    };
                    // Read Escape before drawing the text field, so it cancels
                    // the prompt no matter which widget has focus.
                    let escape = crate::ui::cancel_with_escape(ui);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.name)
                            .hint_text(hint)
                            .desired_width(340.0),
                    );
                    let enter = crate::ui::confirm_with_enter(ui);

                    if let Some(error) = &self.error {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(error).color(theme::DANGER));
                    }

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let create = ui.button("Create").clicked() || enter;
                        if create {
                            if self.kind == FileDialogKind::Rename {
                                let new_name = self.name.trim().to_string();
                                match validate_name(&new_name) {
                                    Ok(valid) => {
                                        let from_parent = self
                                            .from
                                            .parent()
                                            .unwrap_or(std::path::Path::new("."))
                                            .to_path_buf();
                                        let to = from_parent.join(&valid);
                                        if to == self.from {
                                            close = true;
                                        } else if to.exists() {
                                            self.error =
                                                Some(format!("\"{}\" already exists.", to.display()));
                                        } else {
                                            result = Some(FileDialogResult::Rename {
                                                from: self.from.clone(),
                                                to,
                                            });
                                        }
                                    }
                                    Err(message) => self.error = Some(message),
                                }
                            } else {
                                let name = self.name.trim().to_string();
                                match validate_name(&name) {
                                    Err(message) => self.error = Some(message),
                                    Ok(_) => {
                                        let path = self.parent.join(&name);
                                        if path.exists() {
                                            self.error = Some(format!(
                                                "\"{}\" already exists.",
                                                path.display()
                                            ));
                                        } else if self.kind == FileDialogKind::NewFile {
                                            result = Some(FileDialogResult::CreateFile {
                                                parent: self.parent.clone(),
                                                name: name.clone(),
                                            });
                                        } else {
                                            result = Some(FileDialogResult::CreateFolder {
                                                parent: self.parent.clone(),
                                                name,
                                            });
                                        }
                                    }
                                }
                            }
                            if result.is_some() {
                                close = true;
                            }
                        }
                        if ui.button("Cancel").clicked() || escape {
                            close = true;
                        }
                    });
                }
            });

        self.open = !close;
        result
    }
}

fn validate_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    const INVALID: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
    if name.is_empty() {
        return Err("Enter a name.".to_owned());
    }
    if name == "." || name == ".." {
        return Err("Choose a different name.".to_owned());
    }
    if name.chars().any(|c| c.is_control() || INVALID.contains(&c)) {
        return Err("Names can't contain \\ / : * ? \" < > |".to_owned());
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err("Names can't end with a dot or a space.".to_owned());
    }
    Ok(name.to_owned())
}
