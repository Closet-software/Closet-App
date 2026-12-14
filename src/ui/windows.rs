use eframe::egui;
#[derive(Default)]
pub struct About {
    pub is_open: bool,
}

impl About {
    fn name(&self) -> &'static str {
        "About Closet"
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let mut is_open = self.is_open;

        let viewport = ui.ctx().viewport_rect();
        let center = viewport.center();
        egui::Window::new(self.name())
            .default_width(220.0)
            .default_height(480.0)
            .open(&mut is_open)
            .resizable([false, false])
            .collapsible(false)
            .scroll(false)
            .constrain_to(viewport)
            .default_pos(center)
            .pivot(egui::Align2::CENTER_CENTER)
            .show(ui.ctx(), |ui| {
                self.ui(ui);
            });

        self.is_open = is_open;
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(5.0);
            ui.add(
                egui::Image::new(egui::include_image!("../../assets/imgs/closet-logo.svg"))
                    .max_height(100.0)
                    .tint(ui.visuals().strong_text_color()),
            );
            ui.add_space(5.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Closet is a website editor written in rust using");
                ui.hyperlink_to("egui", "https://github.com/emilk/egui");
            });
        });
    }
}

/// A page of the Settings window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SettingsPage {
    #[default]
    TerminalFont,
    EditorFont,
    EditorAutoSave,
    EditorAutoClose,
    Appearance,
}

/// The app settings window: a category tree on the left, the selected page
/// on the right.
#[derive(Default)]
pub struct Settings {
    pub is_open: bool,
    page: SettingsPage,
}

impl Settings {
    /// Draw the window; returns `true` when a setting changed.
    pub fn show(&mut self, ui: &mut egui::Ui, settings: &mut crate::settings::Settings) -> bool {
        if !self.is_open {
            return false;
        }

        let mut is_open = true;
        let mut changed = false;
        let viewport = ui.ctx().viewport_rect();
        let page = &mut self.page;
        egui::Window::new("Settings")
            .id(egui::Id::unique("settings_window"))
            .open(&mut is_open)
            .default_size([720.0, 480.0])
            .min_width(520.0)
            .min_height(320.0)
            .constrain_to(viewport)
            .default_pos(viewport.center())
            .pivot(egui::Align2::CENTER_CENTER)
            .show(ui.ctx(), |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(170.0);
                        egui::ScrollArea::vertical()
                            .id_salt("settings_categories")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                // Category headers span the pane so they can be
                                // clicked anywhere, like the page rows below.
                                ui.visuals_mut().collapsing_header_frame = true;
                                settings_categories(ui, page);
                            });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("settings_page")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                changed = settings_page(ui, *page, settings);
                            });
                    });
                });
            });

        self.is_open = is_open;
        changed
    }
}

/// The category tree on the left of the Settings window.
fn settings_categories(ui: &mut egui::Ui, page: &mut SettingsPage) {
    /// One category: a collapsing header with its pages below it.
    fn category(
        ui: &mut egui::Ui,
        page: &mut SettingsPage,
        title: &str,
        open: bool,
        pages: &[(&str, SettingsPage)],
    ) {
        let header = egui::CollapsingHeader::new(egui::RichText::new(title).strong())
            .default_open(open)
            .show(ui, |ui| {
                for (label, target) in pages {
                    // Full-width page rows: clickable anywhere in the pane.
                    let response =
                        ui.add(egui::Button::selectable(*page == *target, *label).min_size(
                            egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
                        ));
                    if response.clicked() {
                        *page = *target;
                    }
                }
            });
        // Clicking the category itself shows its first page.
        if header.header_response.clicked()
            && let Some((_, first)) = pages.first()
        {
            *page = *first;
        }
    }

    category(
        ui,
        page,
        "Terminal",
        true,
        &[("Font", SettingsPage::TerminalFont)],
    );
    category(
        ui,
        page,
        "Editor",
        true,
        &[
            ("Font", SettingsPage::EditorFont),
            ("Auto Save", SettingsPage::EditorAutoSave),
            ("Auto Close", SettingsPage::EditorAutoClose),
        ],
    );
    category(
        ui,
        page,
        "Appearance",
        false,
        &[("General", SettingsPage::Appearance)],
    );
}

/// The settings of the selected page; returns `true` when one changed.
fn settings_page(
    ui: &mut egui::Ui,
    page: SettingsPage,
    settings: &mut crate::settings::Settings,
) -> bool {
    let mut changed = false;
    match page {
        SettingsPage::TerminalFont => {
            ui.heading("Terminal");
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Font").strong());
            ui.horizontal(|ui| {
                ui.label("Size");
                changed |= ui
                    .add(
                        egui::Slider::new(&mut settings.terminal.font_size, 9.0..=24.0)
                            .step_by(0.5),
                    )
                    .changed();
            });
        }
        SettingsPage::EditorFont => {
            ui.heading("Editor");
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Font").strong());
            ui.horizontal(|ui| {
                ui.label("Size");
                changed |= ui
                    .add(egui::Slider::new(&mut settings.editor.font_size, 9.0..=24.0).step_by(0.5))
                    .changed();
            });
        }
        SettingsPage::EditorAutoSave => {
            ui.heading("Editor");
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Auto Save").strong());
            changed |= checkbox_row(
                ui,
                &mut settings.editor.auto_save,
                "Save changes automatically",
            );
            ui.label(
                egui::RichText::new("Files are saved a moment after you stop typing.")
                    .small()
                    .color(crate::ui::theme::TEXT_MUTED),
            );
        }
        SettingsPage::EditorAutoClose => {
            ui.heading("Editor");
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Auto Close").strong());
            changed |= checkbox_row(
                ui,
                &mut settings.editor.auto_close,
                "Close brackets and quotes automatically",
            );
            ui.label(
                egui::RichText::new("Typing ( inserts () and puts the cursor between them.")
                    .small()
                    .color(crate::ui::theme::TEXT_MUTED),
            );
        }
        SettingsPage::Appearance => {
            ui.heading("Appearance");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("UI scale");
                changed |= ui
                    .add(
                        egui::Slider::new(&mut settings.appearance.ui_scale, 0.75..=2.0)
                            .step_by(0.05),
                    )
                    .changed();
            });
        }
    }
    changed
}

/// A checkbox whose whole row is clickable; returns `true` when toggled.
fn checkbox_row(ui: &mut egui::Ui, checked: &mut bool, text: &str) -> bool {
    let checkbox = ui.checkbox(checked, text);
    // Extend the clickable area from the end of the label to the edge of the
    // page, so the checkbox doesn't have to be hit exactly.
    let row_rect = egui::Rect::from_min_max(
        egui::pos2(checkbox.rect.right(), checkbox.rect.top()),
        egui::pos2(ui.max_rect().right(), checkbox.rect.bottom()),
    );
    let row = ui.interact(row_rect, checkbox.id.with("row"), egui::Sense::click());
    if row.clicked() {
        *checked = !*checked;
        true
    } else {
        checkbox.changed()
    }
}
