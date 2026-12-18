use crate::settings::{AppearanceSettings, EditorSettings, Settings as AppSettings};
use crate::ui::theme;
use crate::ui::title_bar::{BAR_HEIGHT, CONTROL_WIDTH, WindowIcon, flat_bar_style, window_control};
use eframe::egui::{
    self, Align, Align2, FontId, Frame, Layout, Margin, Pos2, Sense, Stroke, Ui, ViewportBuilder,
    ViewportClass, ViewportCommand, ViewportId, pos2, vec2,
};

const FLOATING_TITLE: &str = "Settings";
const FLOATING_DEFAULT_SIZE: [f32; 2] = [720.0, 480.0];
const FLOATING_MIN_SIZE: [f32; 2] = [520.0, 320.0];
/// Stable id of the native window used while Settings is floating.
const FLOATING_VIEWPORT_KEY: &str = "closet_settings_window";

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
    EditorFont,
    EditorAutoSave,
    // EditorAutoClose,
    Appearance,
}

impl SettingsPage {
    /// Stable id used to store the page between runs.
    fn id(self) -> &'static str {
        match self {
            Self::EditorFont => "editor-font",
            Self::EditorAutoSave => "editor-auto-save",
            Self::Appearance => "appearance",
        }
    }

    /// Parse a page id stored between runs.
    fn from_id(id: &str) -> Option<Self> {
        match id {
            "editor-font" => Some(Self::EditorFont),
            "editor-auto-save" => Some(Self::EditorAutoSave),
            "appearance" => Some(Self::Appearance),
            _ => None,
        }
    }
}

/// What drawing the Settings window reported to the app this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SettingsResponse {
    /// A setting changed and should be saved.
    pub changed: bool,
    /// A pointer button is down in the window showing Settings, so UI zoom
    /// should wait until the slider drag ends before being applied.
    pub pointer_down: bool,
    /// The user asked to zoom while the Settings window had the input.
    pub zoom_requested: Option<f32>,
}

/// The app settings window: a category tree on the left, the selected page
/// on the right. It is shown in its own frameless native window with a
/// custom title bar.
#[derive(Default)]
pub struct Settings {
    is_open: bool,
    page: SettingsPage,
    /// Outer position of the window in physical pixels, so it survives zoom
    /// and DPI changes between runs. Converted to points only when the
    /// viewport is (re)created.
    floating_position: Option<Pos2>,
    /// The position still has to be handed to the viewport builder once.
    /// Repeating it every frame would fight the window while it moves or
    /// rescales.
    position_pending: bool,
    /// Focus the window on its next frame.
    focus_requested: bool,
}

impl Settings {
    /// Open Settings, or bring it to the front if it is already open.
    pub(crate) fn open(&mut self, ctx: &egui::Context) {
        if !self.is_open {
            self.is_open = true;
            self.position_pending = true;
            if self.floating_position.is_none() {
                self.floating_position = floating_position(ctx);
            }
        }
        self.focus_requested = true;
        ctx.request_repaint();
    }

    /// Draw the window; returns what the app needs to react to.
    pub(crate) fn show(&mut self, ui: &mut Ui, settings: &mut AppSettings) -> SettingsResponse {
        if !self.is_open {
            return SettingsResponse::default();
        }
        self.show_floating(ui.ctx(), settings)
    }

    fn show_floating(
        &mut self,
        ctx: &egui::Context,
        settings: &mut AppSettings,
    ) -> SettingsResponse {
        // Hand the position to the viewport only when it is (re)created.
        let builder_position = if self.position_pending {
            self.position_pending = false;
            self.floating_position
                .map(|position| to_points(position, ctx.pixels_per_point()))
        } else {
            None
        };
        let builder = floating_viewport_builder(builder_position);
        let page = &mut self.page;
        let focus_requested = &mut self.focus_requested;
        let position = &mut self.floating_position;

        let mut changed = false;
        let mut pointer_down = false;
        let mut zoom_requested = None;
        let mut close = false;

        ctx.show_viewport_immediate(settings_viewport_id(), builder, |ui, class| {
            let native = class != ViewportClass::EmbeddedWindow;

            if *focus_requested {
                *focus_requested = false;
                if native {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Focus);
                }
            }

            if native && ui.input(|i| i.viewport().close_requested()) {
                close = true;
                return;
            }

            // Escape closes the window, like the title-bar X.
            if crate::ui::cancel_with_escape(ui) {
                close = true;
            }

            if native {
                let viewport = ui.ctx().viewport_rect();
                let controls = egui::Rect::from_min_max(
                    pos2(viewport.right() - CONTROL_WIDTH, viewport.top()),
                    pos2(viewport.right(), viewport.top() + BAR_HEIGHT),
                );
                crate::app::handle_window_resize(ui.ctx(), true, controls);
            }

            // Wheel and keyboard zoom land in whichever window has the
            // input; report it so the app applies it once, outside this pass.
            // In the embedded fallback Settings shares the main input, which
            // is already handled by the main pass.
            if native {
                zoom_requested = crate::app::requested_zoom(ui.ctx(), settings.appearance.ui_scale);
            }

            let mut close_clicked = false;
            floating_title_bar(ui, native, &mut close_clicked);

            let body = egui::CentralPanel::default()
                .frame(
                    Frame::default()
                        .fill(theme::TITLE_BAR_BG)
                        .inner_margin(Margin::same(8)),
                )
                .show(ui, |ui| settings_body(ui, page, settings))
                .inner;

            changed = body;
            pointer_down = ui.input(|i| i.pointer.any_down());
            close |= close_clicked;

            // Remember where the user moved the window, but never mid-drag:
            // reading the position back while dragging fights it. Stored in
            // physical pixels so a later zoom doesn't move the saved spot.
            if !pointer_down && let Some(outer) = ui.input(|i| i.viewport().outer_rect) {
                *position = Some(to_physical(outer.min, ui.ctx().pixels_per_point()));
            }
        });

        if close {
            self.close(ctx);
        }

        SettingsResponse {
            changed,
            pointer_down,
            zoom_requested,
        }
    }

    fn close(&mut self, ctx: &egui::Context) {
        self.is_open = false;
        self.focus_requested = false;
        ctx.request_repaint_of(ViewportId::ROOT);
    }

    /// The selected page, as stored between runs.
    pub(crate) fn page_id(&self) -> &'static str {
        self.page.id()
    }

    /// Restore the selected page from its stored id.
    pub(crate) fn set_page_id(&mut self, id: &str) {
        if let Some(page) = SettingsPage::from_id(id) {
            self.page = page;
        }
    }

    /// The last known outer position of the window, in physical pixels.
    pub(crate) fn position(&self) -> Option<Pos2> {
        self.floating_position
    }

    /// Restore a position saved from an earlier run (physical pixels).
    pub(crate) fn set_position(&mut self, position: Option<Pos2>) {
        self.floating_position = position;
    }
}

fn settings_viewport_id() -> ViewportId {
    ViewportId::from_hash_of(FLOATING_VIEWPORT_KEY)
}

fn floating_viewport_builder(position: Option<Pos2>) -> ViewportBuilder {
    let mut builder = ViewportBuilder::default()
        .with_title(FLOATING_TITLE)
        .with_inner_size(FLOATING_DEFAULT_SIZE)
        .with_min_inner_size(FLOATING_MIN_SIZE)
        .with_resizable(true)
        .with_decorations(false)
        .with_active(true);
    if let Some(position) = position {
        builder = builder.with_position(position);
    }
    builder
}

/// Center a new floating Settings window over the main window.
///
/// Returned in physical pixels, the zoom-independent unit positions are
/// stored in.
fn floating_position(ctx: &egui::Context) -> Option<Pos2> {
    let parent = ctx.input(|i| {
        let viewport = i.viewport();
        viewport.outer_rect.or(viewport.inner_rect)
    })?;
    let center = parent.center();
    let points = pos2(
        center.x - FLOATING_DEFAULT_SIZE[0] / 2.0,
        center.y - FLOATING_DEFAULT_SIZE[1] / 2.0,
    );
    Some(to_physical(points, ctx.pixels_per_point()))
}

/// Points to physical pixels.
fn to_physical(position: Pos2, pixels_per_point: f32) -> Pos2 {
    (position.to_vec2() * pixels_per_point).to_pos2()
}

/// Physical pixels back to points at the current scale.
fn to_points(position: Pos2, pixels_per_point: f32) -> Pos2 {
    (position.to_vec2() / pixels_per_point).to_pos2()
}

/// Custom title bar for the floating Settings viewport: drag to move, plus a
/// Close control. The OS title bar is disabled for this window.
fn floating_title_bar(ui: &mut Ui, native: bool, close: &mut bool) {
    egui::Panel::top("settings_floating_title_bar")
        .exact_size(BAR_HEIGHT)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::default()
                .fill(theme::TITLE_BAR_BG)
                .inner_margin(Margin::ZERO),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            flat_bar_style(ui);

            let bar_rect = ui.max_rect();
            let drag = ui.interact(
                bar_rect.shrink(6.0),
                ui.scope_id().with("settings_title_drag"),
                Sense::click_and_drag(),
            );
            if native && drag.drag_started() {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }

            ui.painter().text(
                pos2(bar_rect.left() + 12.0, bar_rect.center().y),
                Align2::LEFT_CENTER,
                FLOATING_TITLE,
                FontId::proportional(13.0),
                theme::TEXT,
            );

            ui.horizontal_centered(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if window_control(ui, WindowIcon::Close, true).clicked() {
                        *close = true;
                    }
                });
            });

            ui.painter().line_segment(
                [
                    pos2(bar_rect.left(), bar_rect.bottom()),
                    pos2(bar_rect.right(), bar_rect.bottom()),
                ],
                Stroke::new(1.0, theme::BORDER),
            );
        });
}

/// The category tree and selected page of the Settings window; returns
/// `true` when a setting changed.
fn settings_body(ui: &mut Ui, page: &mut SettingsPage, settings: &mut AppSettings) -> bool {
    let mut changed = false;

    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(170.0);
            egui::ScrollArea::vertical()
                .id_salt("settings_categories")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Category headers span the pane so they can be clicked
                    // anywhere, like the page rows below.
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
                    ui.add_space(18.0);
                    ui.separator();
                    ui.add_space(6.0);
                    if ui.button("Reset This Page to Defaults").clicked()
                        && reset_page(*page, settings)
                    {
                        changed = true;
                    }
                });
        });
    });

    changed
}

/// Reset the settings shown on `page` to their defaults, leaving the other
/// pages alone. Returns whether anything changed.
fn reset_page(page: SettingsPage, settings: &mut AppSettings) -> bool {
    let defaults = AppSettings::default();
    match page {
        SettingsPage::EditorFont => {
            let changed = settings.editor.font_size != defaults.editor.font_size;
            settings.editor.font_size = defaults.editor.font_size;
            changed
        }
        SettingsPage::EditorAutoSave => {
            let changed = settings.editor.auto_save != defaults.editor.auto_save;
            settings.editor.auto_save = defaults.editor.auto_save;
            changed
        }
        SettingsPage::Appearance => {
            let changed = settings.appearance.ui_scale != defaults.appearance.ui_scale;
            settings.appearance = defaults.appearance;
            changed
        }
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
        "Editor",
        true,
        &[
            ("Font", SettingsPage::EditorFont),
            ("Auto Save", SettingsPage::EditorAutoSave),
            //("Auto Close", SettingsPage::EditorAutoClose),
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
        SettingsPage::EditorFont => {
            ui.heading("Editor");
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Font").strong());
            ui.horizontal(|ui| {
                ui.label("Size");
                changed |= ui
                    .add(
                        egui::Slider::new(
                            &mut settings.editor.font_size,
                            EditorSettings::MIN_FONT_SIZE..=EditorSettings::MAX_FONT_SIZE,
                        )
                        .step_by(0.5),
                    )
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
        }
        // SettingsPage::EditorAutoClose => {
        //     ui.heading("Editor");
        //     ui.add_space(6.0);
        //     ui.label(egui::RichText::new("Auto Close").strong());
        //     changed |= checkbox_row(
        //         ui,
        //         &mut settings.editor.auto_close,
        //         "Close brackets and quotes automatically",
        //     );
        //     ui.label(
        //         egui::RichText::new("Typing ( inserts () and puts the cursor between them.")
        //             .small()
        //             .color(crate::ui::theme::TEXT_MUTED),
        //     );
        // }
        SettingsPage::Appearance => {
            ui.heading("Appearance");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("UI scale");
                changed |= ui
                    .add(
                        egui::Slider::new(
                            &mut settings.appearance.ui_scale,
                            AppearanceSettings::MIN_UI_SCALE..=AppearanceSettings::MAX_UI_SCALE,
                        )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_window_is_frameless() {
        let position = pos2(120.0, 80.0);
        let builder = floating_viewport_builder(Some(position));
        assert_eq!(builder.title.as_deref(), Some("Settings"));
        assert_eq!(builder.decorations, Some(false));
        assert_eq!(builder.resizable, Some(true));
        assert_eq!(builder.inner_size, Some(vec2(720.0, 480.0)));
        assert_eq!(builder.min_inner_size, Some(vec2(520.0, 320.0)));
        assert_eq!(builder.position, Some(position));
    }

    #[test]
    fn position_is_stored_in_physical_pixels() {
        let points = pos2(120.0, 80.0);
        let physical = to_physical(points, 2.0);
        assert_eq!(physical, pos2(240.0, 160.0));
        assert_eq!(to_points(physical, 2.0), points);
        // The same physical spot is a larger point offset at 100% zoom.
        assert_eq!(to_points(physical, 1.0), pos2(240.0, 160.0));
    }

    #[test]
    fn settings_opens_floating_and_closes() {
        let ctx = egui::Context::default();
        let mut settings = Settings::default();
        assert!(!settings.is_open);

        settings.open(&ctx);
        assert!(settings.is_open);
        assert!(settings.focus_requested);

        // Opening again keeps the window open and brings it to the front.
        settings.focus_requested = false;
        settings.open(&ctx);
        assert!(settings.is_open);
        assert!(settings.focus_requested);

        // The position survives closing, so reopening (and the next run)
        // keeps the window where the user left it.
        settings.set_position(Some(pos2(10.0, 20.0)));
        settings.close(&ctx);
        assert!(!settings.is_open);
        assert!(!settings.focus_requested);
        assert_eq!(settings.position(), Some(pos2(10.0, 20.0)));
    }

    #[test]
    fn settings_page_ids_round_trip() {
        for page in [
            SettingsPage::EditorFont,
            SettingsPage::EditorAutoSave,
            SettingsPage::Appearance,
        ] {
            assert_eq!(SettingsPage::from_id(page.id()), Some(page));
        }
        assert_eq!(SettingsPage::from_id("unknown"), None);
    }

    #[test]
    fn resetting_a_page_leaves_the_others_alone() {
        let mut settings = AppSettings::default();
        settings.editor.font_size = 20.0;
        settings.editor.auto_save = true;
        settings.appearance.ui_scale = 1.5;

        assert!(reset_page(SettingsPage::EditorFont, &mut settings));
        assert_eq!(settings.editor.font_size, 13.0);
        assert!(settings.editor.auto_save);
        assert_eq!(settings.appearance.ui_scale, 1.5);

        assert!(reset_page(SettingsPage::Appearance, &mut settings));
        assert_eq!(settings.appearance.ui_scale, 1.0);
        assert!(settings.editor.auto_save);

        // Already at its defaults: nothing changed.
        assert!(!reset_page(SettingsPage::Appearance, &mut settings));
    }
}
