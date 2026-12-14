use crate::misc::html_elements::Element;
use crate::misc::project_files::{FileEntries, Project};
use crate::ui::theme;
use eframe::egui::{self, RichText};
use std::path::{Path, PathBuf};

/// Visibility of the three dockable panels around the editor area.
pub struct Panels {
    pub project_files: bool,
    pub elements: bool,
    pub console: bool,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            project_files: true,
            elements: true,
            console: false,
        }
    }
}

/// Something the project file tree asked the app to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileTreeAction {
    OpenFile(PathBuf),
    NewFile { parent: PathBuf },
    NewFolder { parent: PathBuf },
    Reveal { path: PathBuf },
    Copy { path: PathBuf },
    Cut { path: PathBuf },
    Paste { target: PathBuf },
    CopyPath { path: PathBuf, relative: bool },
    CopyFullPath { path: PathBuf },
    Rename { path: PathBuf },
    Delete { path: PathBuf },
}

impl Panels {
    /// Draw the panels. Returns the action the user requested, if any.
    ///
    /// `active` is the file currently shown in the editor; it is highlighted in
    /// the project tree. `cut_path` is the item currently marked as cut, if any.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        project: Option<&Project>,
        active: Option<&Path>,
        cut_path: Option<&PathBuf>,
        terminal: Option<&mut egui_term::TerminalBackend>,
        terminal_font_size: f32,
        elements: Option<&Element>,
    ) -> Option<FileTreeAction> {
        let mut action = None;

        if self.project_files {
            egui::Panel::left("project_files_panel")
                .resizable(true)
                .default_size(220.0)
                .min_size(150.0)
                .show_separator_line(false)
                .frame(panel_frame())
                .show(ui, |ui| {
                    panel_heading(ui, "PROJECT FILES");
                    ui.add_space(8.0);

                    match project {
                        Some(project) => {
                            egui::ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    // Folder headers span the whole panel, like
                                    // the file rows, so they can be clicked
                                    // anywhere on the row.
                                    ui.visuals_mut().collapsing_header_frame = true;
                                    file_entry(
                                        ui,
                                        &project.tree,
                                        true,
                                        &project.root,
                                        active,
                                        cut_path,
                                        &mut action,
                                    );
                                });
                        }
                        None => {
                            empty_state(ui, "No project open");
                            // Keep the panel filled so it stays resized.
                            ui.take_available_space();
                        }
                    }
                });
        }

        if self.elements {
            egui::Panel::right("elements_panel")
                .resizable(true)
                .default_size(220.0)
                .min_size(150.0)
                .show_separator_line(false)
                .frame(panel_frame())
                .show(ui, |ui| {
                    panel_heading(ui, "ELEMENTS");
                    ui.add_space(8.0);
                    match elements {
                        Some(root) => {
                            egui::ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for child in &root.children {
                                        element_node(ui, child);
                                    }
                                });
                        }
                        None => {
                            empty_state(ui, "No elements yet");
                            // Keep the panel filled so it stays resized.
                            ui.take_available_space();
                        }
                    }
                });
        }

        if self.console {
            egui::Panel::bottom("command_prompt_panel")
                .resizable(true)
                .default_size(200.0)
                .min_size(90.0)
                .show_separator_line(false)
                .frame(panel_frame())
                .show(ui, |ui| {
                    if let Some(terminal) = terminal {
                        let size = ui.available_size();
                        let view = egui_term::TerminalView::new(ui, terminal)
                            .set_focus(true)
                            .set_size(size)
                            .set_theme(theme::terminal_theme())
                            .set_font(egui_term::TerminalFont::new(egui_term::FontSettings {
                                font_type: egui::FontId::monospace(terminal_font_size),
                            }));
                        ui.add(view);
                    }
                });
        }

        action
    }
}

fn panel_frame() -> egui::Frame {
    egui::Frame::default()
        .fill(theme::PANEL_BG)
        .inner_margin(egui::Margin::same(10))
        .stroke(egui::Stroke::new(1.0, theme::BORDER))
}

fn panel_heading(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(11.0)
            .strong()
            .color(theme::TEXT_MUTED),
    );
}

/// Recursively draw a file tree. Folders collapse; files and folders respond to
/// context menus; files also open on left click.
fn file_entry(
    ui: &mut egui::Ui,
    entry: &FileEntries,
    default_open: bool,
    root: &Path,
    active: Option<&Path>,
    cut_path: Option<&PathBuf>,
    action: &mut Option<FileTreeAction>,
) {
    let is_root = entry.path == root;
    let is_cut = cut_path.is_some_and(|cut| cut == &entry.path);

    if entry.is_dir {
        let color = if is_cut {
            theme::TEXT_MUTED
        } else {
            theme::TEXT
        };
        let response = egui::CollapsingHeader::new(RichText::new(&entry.name).color(color))
            .id_salt(&entry.path)
            .default_open(default_open)
            .show(ui, |ui| {
                if entry.children.is_empty() {
                    ui.label(
                        RichText::new("Empty folder")
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                } else {
                    for child in &entry.children {
                        file_entry(ui, child, false, root, active, cut_path, action);
                    }
                }
            });

        response.header_response.context_menu(|ui| {
            folder_context_menu(ui, entry, is_root, action);
        });
    } else {
        let is_active = active.is_some_and(|path| entry.path == *path);
        let color = if is_cut {
            theme::TEXT_MUTED
        } else {
            theme::TEXT
        };
        // A full-width row: the whole panel line opens the file, not just the
        // file name.
        let response = ui.add(
            egui::Button::selectable(is_active, RichText::new(&entry.name).color(color)).min_size(
                egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
            ),
        );

        response.context_menu(|ui| {
            file_context_menu(ui, entry, action);
        });

        if response.clicked() {
            *action = Some(FileTreeAction::OpenFile(entry.path.clone()));
        }
    }
}

fn file_context_menu(ui: &mut egui::Ui, entry: &FileEntries, action: &mut Option<FileTreeAction>) {
    let parent = entry
        .path
        .parent()
        .map(|parent| parent.to_path_buf())
        .unwrap_or_default();

    if ui.button("Open").clicked() {
        *action = Some(FileTreeAction::OpenFile(entry.path.clone()));
        ui.close();
    }
    if ui.button("New File").clicked() {
        *action = Some(FileTreeAction::NewFile {
            parent: parent.clone(),
        });
        ui.close();
    }
    if ui.button("New Folder").clicked() {
        *action = Some(FileTreeAction::NewFolder {
            parent: parent.clone(),
        });
        ui.close();
    }

    ui.separator();

    if ui.button("Open in Explorer").clicked() {
        *action = Some(FileTreeAction::Reveal {
            path: entry.path.clone(),
        });
        ui.close();
    }
    if ui.button("Copy Path").clicked() {
        *action = Some(FileTreeAction::CopyPath {
            path: entry.path.clone(),
            relative: true,
        });
        ui.close();
    }
    if ui.button("Copy Full Path").clicked() {
        *action = Some(FileTreeAction::CopyFullPath {
            path: entry.path.clone(),
        });
        ui.close();
    }

    ui.separator();

    if ui.button("Copy").clicked() {
        *action = Some(FileTreeAction::Copy {
            path: entry.path.clone(),
        });
        ui.close();
    }
    if ui.button("Cut").clicked() {
        *action = Some(FileTreeAction::Cut {
            path: entry.path.clone(),
        });
        ui.close();
    }
    if ui.button("Paste").clicked() {
        *action = Some(FileTreeAction::Paste {
            target: parent.clone(),
        });
        ui.close();
    }

    ui.separator();

    if ui.button("Rename").clicked() {
        *action = Some(FileTreeAction::Rename {
            path: entry.path.clone(),
        });
        ui.close();
    }
    if ui.button("Delete").clicked() {
        *action = Some(FileTreeAction::Delete {
            path: entry.path.clone(),
        });
        ui.close();
    }
}

fn folder_context_menu(
    ui: &mut egui::Ui,
    entry: &FileEntries,
    is_root: bool,
    action: &mut Option<FileTreeAction>,
) {
    if ui.button("New File").clicked() {
        *action = Some(FileTreeAction::NewFile {
            parent: entry.path.clone(),
        });
        ui.close();
    }
    if ui.button("New Folder").clicked() {
        *action = Some(FileTreeAction::NewFolder {
            parent: entry.path.clone(),
        });
        ui.close();
    }

    ui.separator();

    if ui.button("Open in Explorer").clicked() {
        *action = Some(FileTreeAction::Reveal {
            path: entry.path.clone(),
        });
        ui.close();
    }
    if ui.button("Copy Path").clicked() {
        *action = Some(FileTreeAction::CopyPath {
            path: entry.path.clone(),
            relative: true,
        });
        ui.close();
    }
    if ui.button("Copy Full Path").clicked() {
        *action = Some(FileTreeAction::CopyFullPath {
            path: entry.path.clone(),
        });
        ui.close();
    }

    ui.separator();

    if !is_root {
        if ui.button("Copy").clicked() {
            *action = Some(FileTreeAction::Copy {
                path: entry.path.clone(),
            });
            ui.close();
        }
        if ui.button("Cut").clicked() {
            *action = Some(FileTreeAction::Cut {
                path: entry.path.clone(),
            });
            ui.close();
        }
        if ui.button("Paste").clicked() {
            *action = Some(FileTreeAction::Paste {
                target: entry.path.clone(),
            });
            ui.close();
        }
        ui.separator();
        if ui.button("Rename").clicked() {
            *action = Some(FileTreeAction::Rename {
                path: entry.path.clone(),
            });
            ui.close();
        }
        if ui.button("Delete").clicked() {
            *action = Some(FileTreeAction::Delete {
                path: entry.path.clone(),
            });
            ui.close();
        }
    } else {
        // The project root can't be copied, cut, renamed, or deleted, but
        // files and folders can still be created into it and pasted into it.
        if ui.button("Paste").clicked() {
            *action = Some(FileTreeAction::Paste {
                target: entry.path.clone(),
            });
            ui.close();
        }
    }
}

fn empty_state(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).color(theme::TEXT));
}

/// Draw one node of the HTML element tree.
fn element_node(ui: &mut egui::Ui, element: &Element) {
    let label = RichText::new(&element.tag).monospace().color(theme::TEXT);
    if element.children.is_empty() {
        ui.label(label);
    } else {
        egui::CollapsingHeader::new(label)
            .default_open(false)
            .show(ui, |ui| {
                for child in &element.children {
                    element_node(ui, child);
                }
            });
    }
}
