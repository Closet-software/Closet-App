//! The "New Project" dialog.

use std::path::{Path, PathBuf};

use crate::misc::project_files::Project;
use crate::ui::theme;
use eframe::egui::{self, Button, RichText, TextEdit};

/// State for the in-app "New Project" dialog.
#[derive(Default)]
pub struct NewProjectDialog {
    open: bool,
    name: String,
    location: String,
    error: Option<String>,
    /// Set when the dialog opens so the Name field can grab focus once.
    focus_name: bool,
}

impl NewProjectDialog {
    /// Open the dialog with a clean form.
    pub fn open_dialog(&mut self) {
        self.open = true;
        self.name.clear();
        self.error = None;
        self.focus_name = true;
        if self.location.trim().is_empty() {
            self.location = default_location().to_string_lossy().into_owned();
        }
    }

    /// Draw the dialog, returning the project if it was just created.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Project> {
        if !self.open {
            return None;
        }

        let mut open = true;
        let mut close = false;
        let mut created = None;

        let viewport = ctx.viewport_rect();
        egui::Window::new("New Project")
            .id(egui::Id::unique("new_project_dialog"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(440.0)
            .constrain_to(viewport)
            .default_pos(viewport.center())
            .pivot(egui::Align2::CENTER_CENTER)
            .show(ctx, |ui| {
                // Read Escape before the text fields, so it cancels the dialog
                // no matter which field has focus.
                let escape = crate::ui::cancel_with_escape(ui);
                egui::Grid::new("new_project_fields")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .striped(false)
                    .show(ui, |ui| {
                        ui.label("Name");
                        let name_response = ui.add(
                            TextEdit::singleline(&mut self.name)
                                .hint_text("My Website")
                                .desired_width(f32::INFINITY),
                        );
                        if self.focus_name {
                            name_response.request_focus();
                            self.focus_name = false;
                        }
                        ui.end_row();

                        ui.label("Location");
                        ui.horizontal(|ui| {
                            ui.add(
                                TextEdit::singleline(&mut self.location)
                                    .desired_width((ui.available_width() - 86.0).max(160.0)),
                            );
                            if ui.button("Browse…").clicked()
                                && let Some(folder) = pick_folder(&self.location)
                            {
                                self.location = folder.to_string_lossy().into_owned();
                            }
                        });
                        ui.end_row();
                    });

                if let Some(error) = &self.error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(error).color(theme::DANGER));
                }

                let enter = crate::ui::confirm_with_enter(ui);

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let border = egui::Stroke::new(1.0, theme::BORDER);
                    if ui.add(Button::new("Cancel").stroke(border)).clicked() || escape {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(Button::new("Create Project").stroke(border))
                            .clicked()
                            || enter
                        {
                            self.error = None;
                            match self.create() {
                                Ok(project) => {
                                    created = Some(project);
                                    close = true;
                                }
                                Err(message) => self.error = Some(message),
                            }
                        }
                    });
                });
            });

        self.open = open && !close;
        created
    }

    fn create(&mut self) -> Result<Project, String> {
        let location = self.location.trim();
        if location.is_empty() {
            return Err("Choose a location for the project.".to_owned());
        }

        let parent = PathBuf::from(location);
        if !parent.is_dir() {
            return Err("The chosen location is not an existing folder.".to_owned());
        }

        Project::create(&parent, &self.name).map_err(|err| err.to_string())
    }
}

/// Pick a folder with the native dialog, starting from `start` when possible.
fn pick_folder(start: &str) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title("Choose a location");
    if Path::new(start).is_dir() {
        dialog = dialog.set_directory(start);
    }
    dialog.pick_folder()
}

fn default_location() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}
