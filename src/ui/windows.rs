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

/// The app settings window. Empty for now; real settings will live here.
#[derive(Default)]
pub struct Settings {
    pub is_open: bool,
}

impl Settings {
    pub fn show(&mut self, ui: &mut egui::Ui, terminal_font_size: &mut f32) {
        if !self.is_open {
            return;
        }

        let mut is_open = true;
        let viewport = ui.ctx().viewport_rect();
        egui::Window::new("Settings")
            .id(egui::Id::unique("settings_window"))
            .open(&mut is_open)
            .collapsible(false)
            .resizable(false)
            .constrain_to(viewport)
            .default_pos(viewport.center())
            .pivot(egui::Align2::CENTER_CENTER)
            .show(ui.ctx(), |ui| {
                ui.label(
                    egui::RichText::new("Terminal")
                        .strong()
                        .color(crate::ui::theme::TEXT),
                );
                ui.horizontal(|ui| {
                    ui.label("Font size");
                    ui.add(egui::Slider::new(terminal_font_size, 10.0..=20.0).step_by(0.5));
                });
            });

        self.is_open = is_open;
    }
}
