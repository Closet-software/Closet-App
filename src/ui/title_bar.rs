//! The window title bar: app menus, project title, and window controls.
//!
//! Closet uses a frameless window on Windows/Linux, so this bar also acts as
//! the OS title bar (drag to move, double-click to maximize).

use crate::ui::panels::Panels;
use crate::ui::shortcuts::{AppCommand, Shortcuts, format_shortcut};
use crate::ui::theme;
use crate::ui::windows::About;
use eframe::egui::{
    self, Align, Align2, Button, Color32, CornerRadius, FontId, Layout, Margin, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, ViewportCommand, pos2, vec2,
};
use std::path::PathBuf;

const BAR_HEIGHT: f32 = 34.0;
const CONTROL_WIDTH: f32 = 46.0;
const CONTROL_HEIGHT: f32 = BAR_HEIGHT;

/// The top bar of the main window.
#[derive(Default)]
pub struct TitleBar {
    /// The top-bar menu currently open (by label), if any.
    open_menu: Option<&'static str>,
    /// A menu that was just clicked shut; hovering won't reopen it until the
    /// pointer leaves it.
    hover_suppressed: Option<&'static str>,
}

impl TitleBar {
    /// Draw the title bar.
    ///
    /// `project_name` is shown centered; pass `None` to display the muted
    /// "Untitled" placeholder. `can_save` enables `File → Save`.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        about: &mut About,
        panels: &mut Panels,
        shortcuts: &Shortcuts,
        recent_projects: &[PathBuf],
        project_name: Option<&str>,
        can_save: bool,
    ) -> Option<AppCommand> {
        let mut action = None;
        egui::Panel::top("title_bar")
            .exact_size(BAR_HEIGHT)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::default()
                    .fill(theme::TITLE_BAR_BG)
                    .inner_margin(Margin::ZERO),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                ui.spacing_mut().button_padding = vec2(8.0, 4.0);
                flat_bar_style(ui);

                let bar_rect = ui.max_rect();
                self.drag_region(ui, bar_rect);
                self.paint_project_name(ui, bar_rect, project_name);

                ui.horizontal_centered(|ui| {
                    self.left(
                        ui,
                        about,
                        panels,
                        shortcuts,
                        recent_projects,
                        project_name.is_some(),
                        can_save,
                        &mut action,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.right(ui, panels, &mut action);
                    });
                });

                // Separator between the title bar and the rest of the window.
                ui.painter().line_segment(
                    [
                        pos2(bar_rect.left(), bar_rect.bottom()),
                        pos2(bar_rect.right(), bar_rect.bottom()),
                    ],
                    Stroke::new(1.0, theme::BORDER),
                );
            });

        action
    }

    /// Empty bar space moves the window on drag and toggles maximize on double-click.
    fn drag_region(&self, ui: &mut Ui, bar_rect: egui::Rect) {
        // Leave the outer few pixels to the resize border so dragging the very
        // edge of the window resizes instead of moving it.
        let drag_rect = bar_rect.shrink(6.0);
        let response = ui.interact(
            drag_rect,
            ui.scope_id().with("title_bar_drag"),
            Sense::click_and_drag(),
        );

        if response.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }

        if response.double_clicked() {
            let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
    }

    fn paint_project_name(&self, ui: &Ui, bar_rect: egui::Rect, project_name: Option<&str>) {
        let font = FontId::proportional(12.5);
        let (text, color) = match project_name {
            Some(name) => (name, theme::TEXT),
            None => ("Untitled", theme::TEXT_MUTED),
        };
        ui.painter()
            .text(bar_rect.center(), Align2::CENTER_CENTER, text, font, color);
    }

    #[allow(clippy::too_many_arguments)]
    fn left(
        &mut self,
        ui: &mut Ui,
        about: &mut About,
        panels: &mut Panels,
        shortcuts: &Shortcuts,
        recent_projects: &[PathBuf],
        has_project: bool,
        can_save: bool,
        action: &mut Option<AppCommand>,
    ) {
        ui.add_space(6.0);
        ui.add(
            egui::Image::new(egui::include_image!("../../assets/imgs/closet-logo.svg"))
                .fit_to_exact_size(vec2(17.0, 17.0))
                .tint(theme::TEXT),
        );
        ui.add_space(6.0);

        self.hover_menu(ui, "Closet", |ui| {
            if menu_button(ui, shortcuts, "About Closet", AppCommand::About) {
                about.is_open = true;
                ui.close();
            }
            if menu_button(ui, shortcuts, "Settings", AppCommand::Settings) {
                *action = Some(AppCommand::Settings);
                ui.close();
            }

            ui.add_enabled(false, Button::new("Check for updates"))
                .on_disabled_hover_text("Not implemented yet");

            ui.separator();

            if ui.button("Quit").clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
        });

        self.hover_menu(ui, "File", |ui| {
            if ui
                .add_enabled(
                    has_project,
                    Button::new("New File").shortcut_text(shortcut_text(
                        ui,
                        shortcuts,
                        AppCommand::NewFile,
                    )),
                )
                .on_disabled_hover_text("Open a project first")
                .clicked()
            {
                *action = Some(AppCommand::NewFile);
                ui.close();
            }
            if menu_button(ui, shortcuts, "New Project…", AppCommand::NewProject) {
                *action = Some(AppCommand::NewProject);
                ui.close();
            }
            if menu_button(ui, shortcuts, "Open Project…", AppCommand::OpenProject) {
                *action = Some(AppCommand::OpenProject);
                ui.close();
            }
            ui.menu_button("Open Recent", |ui| {
                if recent_projects.is_empty() {
                    ui.add_enabled(false, Button::new("No recent projects"));
                } else {
                    for path in recent_projects {
                        let name = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string());
                        if ui
                            .button(name)
                            .on_hover_text(path.display().to_string())
                            .clicked()
                        {
                            *action = Some(AppCommand::OpenRecent(path.clone()));
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Clear Recent").clicked() {
                        *action = Some(AppCommand::ClearRecent);
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui
                .add_enabled(
                    can_save,
                    Button::new("Save").shortcut_text(shortcut_text(
                        ui,
                        shortcuts,
                        AppCommand::Save,
                    )),
                )
                .on_disabled_hover_text("Open a file to save it")
                .clicked()
            {
                *action = Some(AppCommand::Save);
                ui.close();
            }
            if menu_button(ui, shortcuts, "Close Tab", AppCommand::CloseTab) {
                *action = Some(AppCommand::CloseTab);
                ui.close();
            }
            if ui
                .add_enabled(
                    can_save,
                    Button::new("Save As…").shortcut_text(shortcut_text(
                        ui,
                        shortcuts,
                        AppCommand::SaveAs,
                    )),
                )
                .on_disabled_hover_text("Open a file to save it")
                .clicked()
            {
                *action = Some(AppCommand::SaveAs);
                ui.close();
            }
        });

        self.hover_menu(ui, "Edit", |ui| {
            let mut item = |ui: &mut Ui, label: &str, command: AppCommand, key: egui::Key| {
                let shortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, key);
                let text = format_shortcut(ui.ctx(), &shortcut);
                if ui
                    .add_enabled(can_save, Button::new(label).shortcut_text(text))
                    .clicked()
                {
                    *action = Some(command);
                    ui.close();
                }
            };
            item(ui, "Undo", AppCommand::Undo, egui::Key::Z);
            item(ui, "Redo", AppCommand::Redo, egui::Key::Y);
            ui.separator();
            item(ui, "Cut", AppCommand::Cut, egui::Key::X);
            item(ui, "Copy", AppCommand::Copy, egui::Key::C);
            item(ui, "Paste", AppCommand::Paste, egui::Key::V);
        });

        self.hover_menu(ui, "View", |ui| {
            toggle_row(
                ui,
                shortcuts,
                &mut panels.project_files,
                "Project Files",
                AppCommand::ToggleProjectFiles,
            );
            toggle_row(
                ui,
                shortcuts,
                &mut panels.elements,
                "Elements",
                AppCommand::ToggleElements,
            );
            toggle_row(
                ui,
                shortcuts,
                &mut panels.console,
                "Command Prompt",
                AppCommand::ToggleConsole,
            );
            //ui.separator();
            // if menu_button(ui, shortcuts, "Fullscreen", AppCommand::ToggleFullscreen) {
            //     *action = Some(AppCommand::ToggleFullscreen);
            //     ui.close();
            // }
        });

        // The Help menu is intentionally empty for now; About lives under
        // the Closet menu.
        self.hover_menu(ui, "Help", |_ui| {});
    }

    /// A menu-bar button whose menu opens on hover (switching to another menu
    /// when one is hovered) instead of waiting for a click.
    fn hover_menu(&mut self, ui: &mut Ui, label: &'static str, contents: impl FnOnce(&mut Ui)) {
        let response = ui.add(Button::new(label));

        // Hovering opens the menu (or switches to it), like a native menu bar.
        // Don't reopen the menu the user just clicked shut, and don't open
        // menus while the pointer is busy dragging the window.
        let pointer_down = ui.input(|i| i.pointer.any_down());
        if !response.hovered() {
            if self.hover_suppressed == Some(label) {
                self.hover_suppressed = None;
            }
        } else if !pointer_down && self.hover_suppressed != Some(label) {
            self.open_menu = Some(label);
        }

        if response.clicked() {
            if self.open_menu == Some(label) {
                self.open_menu = None;
                self.hover_suppressed = Some(label);
            } else {
                self.open_menu = Some(label);
                self.hover_suppressed = None;
            }
        }

        let mut open = self.open_menu == Some(label);
        egui::containers::Popup::menu(&response)
            .open_bool(&mut open)
            // Stay open when clicking inside (e.g. toggling several View
            // checkboxes); menu items close their menu explicitly.
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| contents(ui));
        if !open && self.open_menu == Some(label) {
            self.open_menu = None;
        }
    }

    fn right(&mut self, ui: &mut Ui, panels: &mut Panels, action: &mut Option<AppCommand>) {
        let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));

        // Window controls, laid out right-to-left (close is right-most).
        // macOS keeps its native traffic lights, so we only draw these on the
        // frameless platforms.
        ui.spacing_mut().item_spacing.x = 0.0;

        if cfg!(not(target_os = "macos")) {
            if window_control(ui, WindowIcon::Close, true).clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            let icon = if maximized {
                WindowIcon::Restore
            } else {
                WindowIcon::Maximize
            };
            if window_control(ui, icon, false).clicked() {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            }
            if window_control(ui, WindowIcon::Minimize, false).clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
            }
        }

        ui.spacing_mut().item_spacing.x = 2.0;
        ui.add_space(4.0);
        v_separator(ui);
        ui.add_space(4.0);

        let color = if panels.console {
            theme::ACCENT
        } else {
            theme::TEXT_MUTED
        };
        let prompt_button = ui
            .add(Button::new(
                RichText::new(">_").monospace().size(12.0).color(color),
            ))
            .on_hover_text("Toggle command prompt");
        if prompt_button.clicked() {
            panels.console = !panels.console;
        }

        // Restart the shell in the command panel.
        if panels.console {
            let restart = ui
                .add(Button::new(
                    RichText::new("↻")
                        .monospace()
                        .size(12.0)
                        .color(theme::TEXT_MUTED),
                ))
                .on_hover_text("Restart the terminal");
            if restart.clicked() {
                *action = Some(AppCommand::RestartTerminal);
            }
        }
    }
}

/// Make menu buttons blend into the bar (background only on hover/open).
fn flat_bar_style(ui: &mut Ui) {
    let widgets = &mut ui.style_mut().visuals.widgets;
    for widget in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.bg_stroke = Stroke::NONE;
    }
    widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    widgets.hovered.weak_bg_fill = theme::RAISED;
    widgets.active.weak_bg_fill = theme::RAISED;
    widgets.open.weak_bg_fill = theme::RAISED;
}

/// A menu button that shows the shortcut bound to `command` on the right.
fn menu_button(ui: &mut Ui, shortcuts: &Shortcuts, text: &str, command: AppCommand) -> bool {
    ui.add(Button::new(text).shortcut_text(shortcut_text(ui, shortcuts, command)))
        .clicked()
}

/// A toggle row that looks like the other menu items: the shortcut for
/// `command` is right-aligned via `shortcut_text`, and a check mark shows
/// whether the panel is currently on.
fn toggle_row(
    ui: &mut Ui,
    shortcuts: &Shortcuts,
    checked: &mut bool,
    text: &str,
    command: AppCommand,
) {
    let mark = if *checked { "✓" } else { "  " };
    let response = ui.add(
        Button::new(format!("{mark}  {text}")).shortcut_text(shortcut_text(ui, shortcuts, command)),
    );
    if response.clicked() {
        *checked = !*checked;
    }
}

/// The shortcut bound to `command`, formatted for display (empty when unbound).
fn shortcut_text(ui: &Ui, shortcuts: &Shortcuts, command: AppCommand) -> String {
    shortcuts.label(ui.ctx(), command).unwrap_or_default()
}

fn v_separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 16.0), Sense::hover());
    let x = rect.center().x;
    ui.painter().line_segment(
        [pos2(x, rect.top() + 1.0), pos2(x, rect.bottom() - 1.0)],
        Stroke::new(1.0, theme::BORDER),
    );
}

#[derive(Clone, Copy)]
enum WindowIcon {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// A flat caption button, Zed/VSCode style.
fn window_control(ui: &mut Ui, icon: WindowIcon, danger: bool) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(CONTROL_WIDTH, CONTROL_HEIGHT), Sense::click());

    let hovered = response.hovered();
    let background = if hovered {
        if danger { theme::DANGER } else { theme::RAISED }
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 0.0, background);

    let color = if hovered && danger {
        Color32::WHITE
    } else if hovered {
        theme::TEXT
    } else {
        theme::TEXT_MUTED
    };
    let stroke = Stroke::new(1.0, color);
    let painter = ui.painter();
    let center = rect.center();
    let half = 5.0;

    match icon {
        WindowIcon::Minimize => {
            painter.line_segment(
                [
                    pos2(center.x - half, center.y + 0.5),
                    pos2(center.x + half, center.y + 0.5),
                ],
                stroke,
            );
        }
        WindowIcon::Maximize => {
            painter.rect_stroke(
                egui::Rect::from_center_size(center, vec2(10.0, 10.0)),
                CornerRadius::same(1),
                stroke,
                StrokeKind::Inside,
            );
        }
        WindowIcon::Restore => {
            let front = egui::Rect::from_center_size(center + vec2(1.5, 1.5), vec2(8.0, 8.0));
            let back = egui::Rect::from_min_size(front.min - vec2(3.0, 3.0), vec2(8.0, 8.0));
            painter.rect_stroke(front, CornerRadius::same(1), stroke, StrokeKind::Inside);
            painter.line_segment([back.left_top() + vec2(1.5, 0.0), back.right_top()], stroke);
            painter.line_segment(
                [back.left_top(), back.left_bottom() - vec2(0.0, 1.5)],
                stroke,
            );
        }
        WindowIcon::Close => {
            painter.line_segment(
                [center + vec2(-half, -half), center + vec2(half, half)],
                stroke,
            );
            painter.line_segment(
                [center + vec2(-half, half), center + vec2(half, -half)],
                stroke,
            );
        }
    }

    response
}
