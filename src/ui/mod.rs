pub mod command_palette;
pub mod editor;
pub mod file_dialog;
pub mod new_project;
pub mod panels;
pub mod shortcuts;
pub mod theme;
pub mod title_bar;
pub mod windows;

/// Whether the user pressed plain Enter this frame, consuming it so the same
/// key press cannot confirm another prompt.
pub(crate) fn confirm_with_enter(ui: &eframe::egui::Ui) -> bool {
    ui.input_mut(|input| input.consume_key(eframe::egui::Modifiers::NONE, eframe::egui::Key::Enter))
}

/// Whether the user pressed Escape this frame, consuming it so the same key
/// press cannot cancel another prompt.
pub(crate) fn cancel_with_escape(ui: &eframe::egui::Ui) -> bool {
    ui.input_mut(|input| {
        input.consume_key(eframe::egui::Modifiers::NONE, eframe::egui::Key::Escape)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Event, Key, Modifiers, RawInput};

    #[test]
    fn enter_is_consumed_once() {
        let ctx = egui::Context::default();
        let mut first = false;
        let mut second = false;

        let mut output = ctx.run_ui(
            RawInput {
                events: vec![Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| {
                first = confirm_with_enter(ui);
                second = confirm_with_enter(ui);
            },
        );
        output.textures_delta.clear();

        assert!(first);
        assert!(!second);
    }

    #[test]
    fn escape_is_consumed_once() {
        let ctx = egui::Context::default();
        let mut first = false;
        let mut second = false;

        let mut output = ctx.run_ui(
            RawInput {
                events: vec![Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| {
                first = cancel_with_escape(ui);
                second = cancel_with_escape(ui);
            },
        );
        output.textures_delta.clear();

        assert!(first);
        assert!(!second);
    }
}
