//! The Ctrl+P command palette: jump to a file or run a command.

use std::path::{Path, PathBuf};

use crate::ui::shortcuts::{AppCommand, Shortcuts};
use eframe::egui;

/// How many entries are listed at most.
const MAX_ENTRIES: usize = 200;

/// What the user picked in the palette.
#[derive(Clone, Debug)]
pub enum PaletteAction {
    OpenFile(PathBuf),
    Run(AppCommand),
}

/// One selectable entry.
struct Entry {
    label: String,
    /// Shown on the right: the shortcut for commands.
    detail: String,
    action: PaletteAction,
}

/// State of the command palette.
#[derive(Default)]
pub struct CommandPalette {
    open: bool,
    query: String,
    selected: usize,
    /// Focus the search field on the first frame after opening.
    focus: bool,
}

/// The app commands the palette can run.
const COMMANDS: &[(&str, AppCommand)] = &[
    ("New File", AppCommand::NewFile),
    ("New Project", AppCommand::NewProject),
    ("Open Project", AppCommand::OpenProject),
    ("Save", AppCommand::Save),
    ("Save As", AppCommand::SaveAs),
    ("Close Tab", AppCommand::CloseTab),
    ("Toggle Project Files", AppCommand::ToggleProjectFiles),
    ("Toggle Elements", AppCommand::ToggleElements),
    ("Toggle Command Prompt", AppCommand::ToggleConsole),
    ("Toggle Fullscreen", AppCommand::ToggleFullscreen),
    ("Settings", AppCommand::Settings),
    ("About Closet", AppCommand::About),
];

impl CommandPalette {
    /// Open, or close if it is already open.
    pub fn toggle(&mut self) {
        if self.open {
            self.open = false;
        } else {
            self.open();
        }
    }

    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.focus = true;
    }

    /// Draw the palette; returns the chosen action, if any.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        files: &[PathBuf],
        project_root: Option<&Path>,
        shortcuts: &Shortcuts,
    ) -> Option<PaletteAction> {
        if !self.open {
            return None;
        }

        let entries = self.entries(files, project_root, ctx, shortcuts);
        self.selected = self.selected.min(entries.len().saturating_sub(1));

        let mut action = None;
        let mut close = false;

        let viewport = ctx.viewport_rect();
        egui::Window::new("Command Palette")
            .id(egui::Id::unique("command_palette"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .constrain_to(viewport)
            .default_pos(viewport.center())
            .pivot(egui::Align2::CENTER_CENTER)
            .show(ctx, |ui| {
                ui.set_width(460.0);

                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Search files and commands…")
                        .desired_width(f32::INFINITY),
                );
                if self.focus {
                    response.request_focus();
                    self.focus = false;
                }

                let (up, down, enter, escape) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::ArrowUp),
                        i.key_pressed(egui::Key::ArrowDown),
                        i.key_pressed(egui::Key::Enter),
                        i.key_pressed(egui::Key::Escape),
                    )
                });
                if escape {
                    close = true;
                }
                if down && !entries.is_empty() {
                    self.selected = (self.selected + 1).min(entries.len() - 1);
                }
                if up {
                    self.selected = self.selected.saturating_sub(1);
                }

                ui.separator();

                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                            for (index, entry) in entries.iter().enumerate() {
                                let response = ui.add(
                                    egui::Button::new(&entry.label)
                                        .shortcut_text(&entry.detail)
                                        .selected(index == self.selected),
                                );
                                if response.hovered() {
                                    self.selected = index;
                                }
                                if response.clicked() {
                                    action = Some(entry.action.clone());
                                    close = true;
                                }
                            }
                        });
                    });

                if enter && let Some(entry) = entries.get(self.selected) {
                    action = Some(entry.action.clone());
                    close = true;
                }
            });

        if close {
            self.open = false;
        }
        action
    }

    /// The entries matching the current query, commands first.
    fn entries(
        &self,
        files: &[PathBuf],
        project_root: Option<&Path>,
        ctx: &egui::Context,
        shortcuts: &Shortcuts,
    ) -> Vec<Entry> {
        let query = self.query.trim().to_lowercase();
        let matches = |text: &str| {
            query.is_empty()
                || query
                    .split_whitespace()
                    .all(|word| text.to_lowercase().contains(word))
        };

        let mut entries = Vec::new();

        for (name, command) in COMMANDS {
            if matches(name) {
                entries.push(Entry {
                    label: (*name).to_owned(),
                    detail: shortcuts.label(ctx, command.clone()).unwrap_or_default(),
                    action: PaletteAction::Run(command.clone()),
                });
            }
        }

        for file in files {
            let relative = project_root
                .and_then(|root| file.strip_prefix(root).ok())
                .unwrap_or(file);
            let label = relative.display().to_string();
            if matches(&label) {
                entries.push(Entry {
                    label,
                    detail: String::new(),
                    action: PaletteAction::OpenFile(file.clone()),
                });
            }
            if entries.len() >= MAX_ENTRIES {
                break;
            }
        }

        entries
    }
}
