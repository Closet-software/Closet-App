//! Closet's global look and feel.
//!
//! The app uses a single, Zed-inspired dark palette. All colors live here so
//! widgets scattered across the UI stay consistent.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, TextStyle, Theme, ThemePreference, vec2,
};

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

/// Background of the central editor/workspace area.
pub const EDITOR_BG: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x20);
/// Background of side and bottom panels.
pub const PANEL_BG: Color32 = Color32::from_rgb(0x21, 0x21, 0x24);
/// Background of the window title bar.
pub const TITLE_BAR_BG: Color32 = Color32::from_rgb(0x25, 0x25, 0x29);
/// Slightly raised surfaces (buttons, hovered rows, ...).
pub const SURFACE: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2e);
/// Surface color for hovered/active widgets.
pub const RAISED: Color32 = Color32::from_rgb(0x31, 0x31, 0x36);
/// Borders and separators.
pub const BORDER: Color32 = Color32::from_rgb(0x38, 0x38, 0x3d);

pub const TEXT: Color32 = Color32::from_rgb(0xd6, 0xd6, 0xd9);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x8b, 0x8b, 0x93);

pub const ACCENT: Color32 = Color32::from_rgb(0x4d, 0x8f, 0xea);
pub const DANGER: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);

/// Syntax highlighting: strings, literals (numbers/constants) and functions.
pub const SYN_STRING: Color32 = Color32::from_rgb(0x98, 0xc3, 0x79);
pub const SYN_LITERAL: Color32 = Color32::from_rgb(0xd1, 0x9a, 0x66);
pub const SYN_FUNCTION: Color32 = Color32::from_rgb(0xe5, 0xc0, 0x7b);

// ---------------------------------------------------------------------------
// Setup
// ---------------------------------------------------------------------------

/// Apply Closet's dark theme to the whole application.
///
/// Called once at startup, after the image loaders have been installed.
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(ThemePreference::Dark);
    install_fonts(ctx);

    ctx.style_mut_of(Theme::Dark, |style| {
        style.visuals = egui::Visuals::dark();

        let visuals = &mut style.visuals;
        visuals.panel_fill = PANEL_BG;
        visuals.window_fill = TITLE_BAR_BG;
        visuals.window_stroke = Stroke::new(1.0, BORDER);
        visuals.window_shadow = Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(160),
        };
        visuals.popup_shadow = visuals.window_shadow;
        visuals.extreme_bg_color = EDITOR_BG;
        visuals.faint_bg_color = SURFACE;
        visuals.text_edit_bg_color = Some(EDITOR_BG);
        visuals.hyperlink_color = ACCENT;

        visuals.selection.bg_fill = ACCENT.gamma_multiply(0.4);
        visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);

        visuals.window_corner_radius = CornerRadius::same(8);
        visuals.menu_corner_radius = CornerRadius::same(6);

        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_fill = PANEL_BG;
        widgets.noninteractive.weak_bg_fill = PANEL_BG;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);

        widgets.inactive.bg_fill = SURFACE;
        widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        widgets.inactive.bg_stroke = Stroke::NONE;
        widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);

        widgets.hovered.bg_fill = RAISED;
        widgets.hovered.weak_bg_fill = RAISED;
        widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);

        widgets.active.bg_fill = RAISED;
        widgets.active.weak_bg_fill = RAISED;
        widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
        widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);

        widgets.open.bg_fill = RAISED;
        widgets.open.weak_bg_fill = RAISED;
        widgets.open.bg_stroke = Stroke::NONE;
        widgets.open.fg_stroke = Stroke::new(1.0, Color32::WHITE);

        // A little denser than egui's defaults, closer to an editor.
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(8.0, 4.0);
        style.spacing.menu_margin = Margin::same(4);
        style.spacing.interact_size.y = 22.0;

        style.text_styles = [
            (TextStyle::Heading, FontId::proportional(19.0)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Small, FontId::proportional(11.5)),
        ]
        .into();
    });
}

/// Register the bundled fonts and make JetBrains Mono the default monospace face.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "jetbrains_mono".to_owned(),
        FontData::from_static(include_bytes!(
            "../../assets/fonts/JetBrainsMono-Regular.ttf"
        ))
        .into(),
    );

    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "jetbrains_mono".to_owned());

    ctx.set_fonts(fonts);
}

/// The terminal's colors, matched to the app palette so the command panel
/// blends into the rest of the UI.
pub fn terminal_theme() -> egui_term::TerminalTheme {
    let mut palette = egui_term::ColorPalette::default();
    palette.background = hex(PANEL_BG);
    palette.foreground = hex(TEXT);
    egui_term::TerminalTheme::new(Box::new(palette))
}

/// Syntax highlighting settings for the editor.
///
/// `egui_extras` uses the `base16-mocha.dark` entry of the theme set for its
/// dark code theme, so that entry is replaced by a Closet-colored theme.
pub fn syntect_settings() -> &'static egui_extras::syntax_highlighting::SyntectSettings {
    use std::sync::OnceLock;

    static SETTINGS: OnceLock<egui_extras::syntax_highlighting::SyntectSettings> = OnceLock::new();

    SETTINGS.get_or_init(|| {
        let mut themes = syntect::highlighting::ThemeSet::load_defaults();
        themes
            .themes
            .insert("base16-mocha.dark".to_owned(), closet_syntect_theme());
        egui_extras::syntax_highlighting::SyntectSettings {
            ps: syntect::parsing::SyntaxSet::load_defaults_newlines(),
            ts: themes,
        }
    })
}

/// A syntect theme using the Closet palette.
fn closet_syntect_theme() -> syntect::highlighting::Theme {
    use syntect::highlighting::{
        Color, FontStyle, ScopeSelectors, StyleModifier, Theme, ThemeItem, ThemeSettings,
    };

    fn color_of(color: Color32) -> Color {
        Color {
            r: color.r(),
            g: color.g(),
            b: color.b(),
            a: 255,
        }
    }

    let scope = |selector: &str, color: Color32, font_style: FontStyle| ThemeItem {
        scope: selector
            .parse::<ScopeSelectors>()
            .expect("valid scope selector"),
        style: StyleModifier {
            foreground: Some(color_of(color)),
            background: None,
            font_style: Some(font_style),
        },
    };

    Theme {
        name: Some("Closet".to_owned()),
        author: None,
        settings: ThemeSettings {
            foreground: Some(color_of(TEXT)),
            background: Some(color_of(EDITOR_BG)),
            ..ThemeSettings::default()
        },
        scopes: vec![
            scope("comment", TEXT_MUTED, FontStyle::ITALIC),
            scope(
                "keyword, storage, storage.type, keyword.control",
                ACCENT,
                FontStyle::BOLD,
            ),
            scope(
                "string, string.quoted, markup.string",
                SYN_STRING,
                FontStyle::empty(),
            ),
            scope(
                "constant.numeric, constant.language, constant.character, constant.other",
                SYN_LITERAL,
                FontStyle::empty(),
            ),
            scope(
                "entity.name.function, support.function, meta.function-call",
                SYN_FUNCTION,
                FontStyle::empty(),
            ),
            scope(
                "entity.name.tag, entity.name.type, support.type, support.class, entity.name.class",
                ACCENT,
                FontStyle::empty(),
            ),
            scope(
                "variable, variable.parameter, entity.name",
                TEXT,
                FontStyle::empty(),
            ),
            scope(
                "keyword.operator, punctuation",
                TEXT_MUTED,
                FontStyle::empty(),
            ),
        ],
    }
}

fn hex(color: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}
