use crate::misc::html_elements::Element;
use crate::misc::project_files::{FileEntries, Project};
use crate::ui::theme;
use eframe::egui::{self, RichText};
use std::path::{Path, PathBuf};

const MIN_PANEL_WIDTH: f32 = 150.0;
const DEFAULT_PANEL_WIDTH: f32 = 220.0;
const MAX_PANEL_WIDTH: f32 = 400.0;
/// Space the side panels must leave for the editor.
const MIN_EDITOR_WIDTH: f32 = 320.0;

/// Visibility of the dockable panels around the editor area.
pub struct Panels {
    pub project_files: bool,
    pub elements: bool,
    /// The element span selected last frame, so the tree only expands and
    /// scrolls when the selection moves.
    last_selected: Option<std::ops::Range<usize>>,
    /// Tag-name filter of the elements tree.
    elements_filter: String,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            project_files: true,
            elements: true,
            last_selected: None,
            elements_filter: String::new(),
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

/// Something a panel asked the app to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PanelAction {
    File(FileTreeAction),
    /// Move the editor cursor to the element starting at this byte offset.
    JumpToElement(usize),
}

impl Panels {
    /// Draw the panels. Returns the action the user requested, if any.
    ///
    /// `active` is the file currently shown in the editor; it is highlighted in
    /// the project tree. `cut_path` is the item currently marked as cut, if any.
    /// `selected_element` is the span of the element containing the editor
    /// cursor, highlighted in the elements tree.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        project: Option<&Project>,
        active: Option<&Path>,
        cut_path: Option<&PathBuf>,
        elements: Option<&Element>,
        selected_element: Option<&std::ops::Range<usize>>,
    ) -> Option<PanelAction> {
        let mut action = None;
        let mut jump = None;
        let selection_changed = self.last_selected.as_ref() != selected_element;
        self.last_selected = selected_element.cloned();
        let max_panel_width =
            panel_max_width(ui.available_width(), self.project_files && self.elements);

        if self.project_files {
            egui::Panel::left("project_files_panel")
                .resizable(true)
                .default_size(DEFAULT_PANEL_WIDTH)
                .min_size(MIN_PANEL_WIDTH)
                .max_size(max_panel_width)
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
                .default_size(DEFAULT_PANEL_WIDTH)
                .min_size(MIN_PANEL_WIDTH)
                .max_size(max_panel_width)
                .show_separator_line(false)
                .frame(panel_frame())
                .show(ui, |ui| {
                    panel_heading(ui, "ELEMENTS");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        // Leave room for the clear button when it is shown.
                        let clear_width = if self.elements_filter.is_empty() {
                            0.0
                        } else {
                            ui.spacing().item_spacing.x + 22.0
                        };
                        ui.add(
                            egui::TextEdit::singleline(&mut self.elements_filter)
                                .hint_text("Filter tags…")
                                .desired_width((ui.available_width() - clear_width).max(60.0)),
                        );
                        if !self.elements_filter.is_empty() && ui.small_button("✕").clicked() {
                            self.elements_filter.clear();
                        }
                    });
                    ui.add_space(4.0);
                    let filter = self.elements_filter.trim().to_lowercase();
                    match elements {
                        Some(root) => {
                            egui::ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let any = root
                                        .children
                                        .iter()
                                        .any(|child| element_matches(child, &filter));
                                    if filter.is_empty() || any {
                                        for child in &root.children {
                                            element_node(
                                                ui,
                                                child,
                                                selected_element,
                                                selection_changed,
                                                &filter,
                                                &mut jump,
                                            );
                                        }
                                    } else {
                                        empty_state(ui, "No matching elements");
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

        if let Some(byte) = jump {
            return Some(PanelAction::JumpToElement(byte));
        }
        action.map(PanelAction::File)
    }
}

/// The widest either sidebar may get while leaving room for the editor.
///
/// With both sidebars visible, the space left after reserving the editor is
/// split between them. With only one visible, it may use the whole budget.
fn panel_max_width(available_width: f32, both_visible: bool) -> f32 {
    let budget = (available_width - MIN_EDITOR_WIDTH).max(0.0);
    let allowed = if both_visible { budget / 2.0 } else { budget };
    allowed.clamp(MIN_PANEL_WIDTH, MAX_PANEL_WIDTH)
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

        if entry.children.is_empty() {
            // Nothing to expand: draw a plain row (context menu included) so
            // no empty body can be opened below it. Once the folder has
            // contents the refreshed tree turns it back into a header.
            ui.horizontal(|ui| {
                // Line the name up with the text of sibling headers.
                ui.add_space(ui.spacing().indent);
                let response = ui.add(
                    egui::Label::new(RichText::new(&entry.name).color(color))
                        .truncate()
                        .sense(egui::Sense::click()),
                );
                response.context_menu(|ui| {
                    folder_context_menu(ui, entry, is_root, action);
                });
            });
            return;
        }

        let response = egui::CollapsingHeader::new(RichText::new(&entry.name).color(color))
            .id_salt(&entry.path)
            .default_open(default_open)
            .wrap_mode(egui::TextWrapMode::Truncate)
            .show(ui, |ui| {
                for child in &entry.children {
                    file_entry(ui, child, false, root, active, cut_path, action);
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
        // file name. Long names are clipped instead of wrapping to a new line.
        let response = ui.add(
            egui::Button::selectable(is_active, RichText::new(&entry.name).color(color))
                .wrap_mode(egui::TextWrapMode::Truncate)
                .min_size(egui::vec2(
                    ui.available_width(),
                    ui.spacing().interact_size.y,
                )),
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

/// Whether `element` or one of its descendants has a tag containing
/// `needle` (lowercase; parser tags are already lowercase).
fn element_matches(element: &Element, needle: &str) -> bool {
    element.tag.contains(needle)
        || element
            .children
            .iter()
            .any(|child| element_matches(child, needle))
}

/// Draw one node of the HTML element tree.
///
/// The element under the editor cursor is highlighted; clicking a node asks
/// the app to move the cursor there. `force_open` expands and scrolls to the
/// selection only when it just moved, so the user can still collapse or
/// scroll the tree freely. `filter` hides nodes whose tag (and descendants)
/// don't match it.
fn element_node(
    ui: &mut egui::Ui,
    element: &Element,
    selected: Option<&std::ops::Range<usize>>,
    force_open: bool,
    filter: &str,
    jump: &mut Option<usize>,
) {
    if !filter.is_empty() && !element_matches(element, filter) {
        return;
    }

    let is_selected = selected.is_some_and(|span| span == &element.span);
    let contains_selected = selected
        .is_some_and(|span| element.span.start <= span.start && span.end <= element.span.end);
    let color = if is_selected {
        theme::ACCENT
    } else {
        theme::TEXT
    };
    let label = RichText::new(&element.tag).monospace().color(color);

    if element.children.is_empty() {
        let response = ui.add(
            egui::Label::new(label)
                .truncate()
                .sense(egui::Sense::click()),
        );
        if response.clicked() {
            *jump = Some(element.span.start);
        }
        if is_selected && force_open {
            response.scroll_to_me(Some(egui::Align::Center));
        }
    } else {
        let mut header = egui::CollapsingHeader::new(label)
            .default_open(false)
            .wrap_mode(egui::TextWrapMode::Truncate);
        let has_matching_child = !filter.is_empty()
            && element
                .children
                .iter()
                .any(|child| element_matches(child, filter));
        if (force_open && contains_selected) || has_matching_child {
            header = header.open(Some(true));
        }
        let response = header.show(ui, |ui| {
            for child in &element.children {
                element_node(ui, child, selected, force_open, filter, jump);
            }
        });
        if response.header_response.clicked() {
            *jump = Some(element.span.start);
        }
        if is_selected && force_open {
            response
                .header_response
                .scroll_to_me(Some(egui::Align::Center));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn element_filter_keeps_matches_and_their_ancestors() {
        let tree = crate::misc::html_elements::parse(
            "<html><body><div><p>x</p></div><span>y</span></body></html>",
        );
        let html = &tree.children[0];

        // A matching tag keeps itself.
        assert!(element_matches(html, "htm"));
        // A matching descendant keeps its ancestors.
        assert!(element_matches(html, "p"));
        // Unrelated branches are pruned.
        assert!(!element_matches(&html.children[0].children[0], "span"));
        assert!(!element_matches(html, "table"));
        // An empty filter matches everything.
        assert!(element_matches(html, ""));
    }

    #[test]
    fn panel_width_cap_leaves_room_for_the_editor() {
        // Minimum window width: both panels share the spare width equally.
        assert_eq!(panel_max_width(760.0, true), 220.0);
        // Wide window: each panel stops at the fixed cap.
        assert_eq!(panel_max_width(1280.0, true), MAX_PANEL_WIDTH);
        // Only one panel visible: it may use the whole spare width.
        assert_eq!(panel_max_width(1280.0, false), MAX_PANEL_WIDTH);
        // Never shrink below the minimum panel size.
        assert_eq!(panel_max_width(400.0, true), MIN_PANEL_WIDTH);
    }
}
