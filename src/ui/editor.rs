//! The tabbed code editor, backed by `egui_dock`.

use std::path::{Path, PathBuf};

use crate::ui::theme;
use eframe::egui::{self, RichText};
use egui_dock::widgets::tab_viewer::OnCloseResponse;
use egui_dock::{DockArea, DockState, Style, TabViewer};

/// Files larger than this are not loaded into a tab.
const MAX_FILE_SIZE: u64 = 10 * 1024 * 1024;

/// A single open file inside the editor.
struct EditorTab {
    path: PathBuf,
    title: String,
    content: String,
    /// Set when the file could not be read; the tab then shows this instead of
    /// an editor.
    error: Option<String>,
    dirty: bool,
    /// Bumped on every edit, so derived views (like the elements panel) know
    /// when to re-parse.
    revision: u64,
}

/// The central, tabbed editor area.
pub struct Editor {
    dock_state: DockState<EditorTab>,
    active: Option<PathBuf>,
    /// Set when the user tries to close a tab with unsaved changes.
    pending_close: Option<PathBuf>,
    /// When the last edit happened (egui time), for auto save.
    last_edit: Option<f64>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            dock_state: DockState::new(Vec::new()),
            active: None,
            pending_close: None,
            last_edit: None,
        }
    }
}

impl Editor {
    /// Open `path` in a tab, or focus it if it is already open.
    pub fn open(&mut self, path: PathBuf) {
        if let Some(tab_path) = self.dock_state.find_tab_from(|tab| tab.path == path) {
            self.dock_state
                .set_focused_node_and_surface(tab_path.node_path());
            let _ = self.dock_state.set_active_tab(tab_path);
            self.active = Some(path);
            return;
        }

        let title = display_name(&path);
        let (content, error) = load_file(&path);
        let tab = EditorTab {
            path: path.clone(),
            title,
            content,
            error,
            dirty: false,
            revision: 0,
        };

        self.dock_state.push_to_focused_leaf(tab);
        self.active = Some(path);
    }

    /// Rename the open tab that lives under `from` to the equivalent path under
    /// `to` (and update the focused tab accordingly).
    pub fn rename_path(&mut self, from: &Path, to: &Path) {
        for (_, tab) in self.dock_state.iter_all_tabs_mut() {
            if let Ok(rest) = tab.path.strip_prefix(from) {
                tab.path = to.join(rest);
                tab.title = display_name(&tab.path);
            }
        }

        if let Some(active) = &mut self.active
            && let Ok(rest) = active.strip_prefix(from)
        {
            *active = to.join(rest);
        }
    }

    /// Close the tab for `path` (if open).
    pub fn close_path(&mut self, path: &Path) {
        if let Some(tab_path) = self.dock_state.find_tab_from(|tab| tab.path == path) {
            self.dock_state.remove_tab(tab_path);
        }
    }

    /// Close the active tab, asking first when it has unsaved changes.
    pub fn close_active(&mut self) {
        let Some(active) = self.active.clone() else {
            return;
        };
        let Some(tab_path) = self.dock_state.find_tab_from(|tab| tab.path == active) else {
            return;
        };

        let dirty = self
            .dock_state
            .iter_all_tabs()
            .any(|(path, tab)| path == tab_path && tab.dirty && tab.error.is_none());
        if dirty {
            self.pending_close = Some(active);
        } else {
            self.dock_state.remove_tab(tab_path);
            self.active = None;
        }
    }

    /// Close every tab whose path starts with `path`.
    pub fn close_under(&mut self, path: &Path) {
        let tabs: Vec<_> = self
            .dock_state
            .iter_all_tabs()
            .filter(|(_, tab)| tab.path.starts_with(path))
            .map(|(_, tab)| tab.path.clone())
            .collect();
        for tab in tabs {
            self.close_path(&tab);
        }

        if let Some(active) = &mut self.active
            && active.starts_with(path)
        {
            self.active = None;
        }
    }

    /// Returns `true` if any tab under `path` (or equal to it) has unsaved changes.
    pub fn has_dirty_under(&mut self, path: &Path) -> bool {
        self.dock_state
            .iter_all_tabs()
            .any(|(_, tab)| tab.dirty && tab.error.is_none() && tab.path.starts_with(path))
    }

    /// Returns `true` if any open tab has unsaved changes.
    pub fn has_dirty(&mut self) -> bool {
        self.dock_state
            .iter_all_tabs()
            .any(|(_, tab)| tab.dirty && tab.error.is_none())
    }

    /// Remove all tabs (used when switching projects).
    pub fn clear(&mut self) {
        self.dock_state = DockState::new(Vec::new());
        self.active = None;
        self.pending_close = None;
    }

    /// The path of the tab that is currently active, if any.
    pub fn active_path(&self) -> Option<&Path> {
        self.active.as_deref()
    }

    /// Whether there is an active, editable tab worth saving.
    pub fn can_save(&self) -> bool {
        let Some(active) = &self.active else {
            return false;
        };
        self.dock_state
            .iter_all_tabs()
            .any(|(_, tab)| &tab.path == active && tab.error.is_none())
    }

    /// Write the active tab back to disk.
    ///
    /// Returns `None` when there is nothing to save, `Some(Err(_))` when the
    /// write failed.
    pub fn save_active(&mut self) -> Option<Result<(), String>> {
        let active = self.active.clone()?;
        for (_, tab) in self.dock_state.iter_all_tabs_mut() {
            if tab.path == active && tab.error.is_none() {
                return Some(match std::fs::write(&tab.path, &tab.content) {
                    Ok(()) => {
                        tab.dirty = false;
                        Ok(())
                    }
                    Err(err) => Err(format!("Could not save {}: {err}", tab.path.display())),
                });
            }
        }
        None
    }

    /// Write the active tab's content to `path` and retarget the tab there.
    ///
    /// Returns `None` when there is nothing to save, `Some(Err(_))` when the
    /// write failed.
    pub fn save_as(&mut self, path: &Path) -> Option<Result<(), String>> {
        let active = self.active.clone()?;
        let mut saved = None;
        for (_, tab) in self.dock_state.iter_all_tabs_mut() {
            if tab.path == active && tab.error.is_none() {
                saved = Some(match std::fs::write(path, &tab.content) {
                    Ok(()) => {
                        tab.path = path.to_path_buf();
                        tab.title = display_name(&tab.path);
                        tab.dirty = false;
                        Ok(())
                    }
                    Err(err) => Err(format!("Could not save {}: {err}", path.display())),
                });
                break;
            }
        }
        if saved.as_ref().is_some_and(|result| result.is_ok()) {
            self.active = Some(path.to_path_buf());
        }
        saved
    }

    /// The path, text and edit revision of the active tab, if any.
    pub fn active_content(&mut self) -> Option<(&Path, &str, u64)> {
        let active = self.active.clone()?;
        for (_, tab) in self.dock_state.iter_all_tabs_mut() {
            if tab.path == active && tab.error.is_none() {
                return Some((&tab.path, &tab.content, tab.revision));
            }
        }
        None
    }

    /// Draw the dock area, or a placeholder when no tabs are open.
    ///
    /// Returns an error message when auto-saving failed.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        settings: &crate::settings::EditorSettings,
    ) -> Option<String> {
        if self.dock_state.iter_all_tabs().next().is_none() {
            empty_state(ui);
            return None;
        }

        let style = Style::from_egui(ui.style().as_ref());
        {
            let Editor {
                dock_state,
                pending_close,
                last_edit,
                ..
            } = self;
            let mut viewer = EditorTabViewer {
                pending_close,
                last_edit,
                auto_close: settings.auto_close,
                font_size: settings.font_size,
            };
            DockArea::new(dock_state)
                .style(style)
                .show_add_buttons(false)
                .show_inside(ui, &mut viewer);
        }

        let active = self
            .dock_state
            .find_active_focused()
            .map(|(_, tab)| tab.path.clone());
        if let Some(active) = active {
            self.active = Some(active);
        }

        self.show_discard_dialog(ui);

        // Auto save: shortly after the last edit, write every dirty tab.
        if settings.auto_save
            && let Some(changed_at) = self.last_edit
        {
            let now = ui.input(|i| i.time);
            if now - changed_at > 1.0 {
                self.last_edit = None;
                return self.save_all_dirty();
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
        }

        None
    }

    /// Write every dirty tab back to disk. Returns the first error, if any.
    fn save_all_dirty(&mut self) -> Option<String> {
        let mut error = None;
        for (_, tab) in self.dock_state.iter_all_tabs_mut() {
            if !tab.dirty || tab.error.is_some() {
                continue;
            }
            match std::fs::write(&tab.path, &tab.content) {
                Ok(()) => tab.dirty = false,
                Err(err) => {
                    error.get_or_insert(format!("Could not save {}: {err}", tab.path.display()));
                }
            }
        }
        error
    }

    fn show_discard_dialog(&mut self, ui: &mut egui::Ui) {
        let Some(path) = self.pending_close.clone() else {
            return;
        };

        let viewport = ui.ctx().viewport_rect();
        let mut discard = false;
        let mut cancel = false;
        egui::Window::new("Unsaved changes")
            .id(egui::Id::unique("editor_unsaved_changes"))
            .collapsible(false)
            .resizable(false)
            .constrain_to(viewport)
            .default_pos(viewport.center())
            .pivot(egui::Align2::CENTER_CENTER)
            .show(ui.ctx(), |ui| {
                ui.label(format!("\"{}\" has unsaved changes.", display_name(&path)));
                ui.label("Discard them and close the tab?");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Discard").clicked() {
                        discard = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });

        if discard {
            if let Some(tab_path) = self.dock_state.find_tab_from(|tab| tab.path == path) {
                self.dock_state.remove_tab(tab_path);
            }
            self.pending_close = None;
        } else if cancel {
            self.pending_close = None;
        }
    }
}

struct EditorTabViewer<'a> {
    pending_close: &'a mut Option<PathBuf>,
    last_edit: &'a mut Option<f64>,
    auto_close: bool,
    font_size: f32,
}

impl TabViewer for EditorTabViewer<'_> {
    type Tab = EditorTab;

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::unique(&tab.path)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        let text = if tab.dirty {
            format!("• {}", tab.title)
        } else {
            tab.title.clone()
        };
        RichText::new(text).color(theme::TEXT).into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        if let Some(error) = &tab.error {
            ui.add_space(8.0);
            ui.label(RichText::new(error).color(theme::DANGER));
            return;
        }

        let language = language_for(&tab.path);
        let text_id = egui::Id::unique(("editor_text", &tab.path));
        if self.auto_close {
            auto_close(ui, text_id, &mut tab.content, language);
        }

        let code_theme = egui_extras::syntax_highlighting::CodeTheme::dark(self.font_size);
        let syntect_settings = theme::syntect_settings();
        let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, wrap_width: f32| {
            let mut job = egui_extras::syntax_highlighting::highlight_with(
                ui.ctx(),
                ui.style(),
                &code_theme,
                buffer.as_str(),
                language,
                syntect_settings,
            );
            job.wrap.max_width = wrap_width;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let response = ui.add(
                    egui::TextEdit::multiline(&mut tab.content)
                        .id(text_id)
                        .layouter(&mut layouter)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(30)
                        .margin(egui::Margin::same(8)),
                );
                if response.changed() {
                    tab.dirty = true;
                    tab.revision += 1;
                    *self.last_edit = Some(ui.input(|i| i.time));
                }
            });
    }

    fn on_close(&mut self, tab: &mut Self::Tab) -> OnCloseResponse {
        if tab.dirty {
            *self.pending_close = Some(tab.path.clone());
            OnCloseResponse::Ignore
        } else {
            OnCloseResponse::Close
        }
    }
}

fn load_file(path: &Path) -> (String, Option<String>) {
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.len() > MAX_FILE_SIZE => (
            String::new(),
            Some("This file is larger than 10 MB and was not opened.".to_owned()),
        ),
        _ => match std::fs::read_to_string(path) {
            Ok(content) => (content, None),
            Err(err) => (String::new(), Some(format!("Could not open file: {err}"))),
        },
    }
}

fn empty_state(ui: &mut egui::Ui) {
    ui.add_space(ui.available_height() * 0.35);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new("No file open").color(theme::TEXT));
        ui.label(
            RichText::new("Select a file in the project panel to open it here.")
                .small()
                .color(theme::TEXT_MUTED),
        );
    });
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// The syntax-highlighting language for `path`, chosen by extension.
fn language_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "html",
        "css" => "css",
        "js" | "mjs" | "cjs" => "js",
        "ts" | "tsx" | "mts" | "cts" => "ts",
        "json" => "json",
        "md" | "markdown" => "md",
        "rs" => "rs",
        "php" => "php",
        _ => "txt",
    }
}

/// The closing character typed along with `opener`, if any.
fn closing_for(opener: char, language: &str) -> Option<char> {
    match opener {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '\'' => Some('\''),
        // Angle brackets only pair up in markup, not in `a < b` code.
        '<' if matches!(language, "html" | "php") => Some('>'),
        _ => None,
    }
}

/// Auto-close brackets and quotes, and skip over a closing character that is
/// already there.
///
/// Runs before the text edit is drawn: it inspects this frame's typed text
/// events, and either wraps the selection, inserts the matching closer
/// (moving the cursor between the pair), or advances the cursor over an
/// existing closer.
fn auto_close(ui: &mut egui::Ui, id: egui::Id, text: &mut String, language: &str) {
    let ctx = ui.ctx().clone();
    if !ctx.memory(|memory| memory.has_focus(id)) {
        return;
    }
    let Some(mut state) = egui::text_edit::TextEditState::load(&ctx, id) else {
        return;
    };
    let Some(range) = state.cursor.char_range() else {
        return;
    };
    let (start, end): (usize, usize) = {
        let primary: usize = range.primary.index.into();
        let secondary: usize = range.secondary.index.into();
        (primary.min(secondary), primary.max(secondary))
    };

    // Find a single character typed this frame.
    let typed = ctx.input(|input| {
        input.events.iter().find_map(|event| {
            let egui::Event::Text(text) = event else {
                return None;
            };
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(typed), None) => Some(typed),
                _ => None,
            }
        })
    });
    let Some(typed) = typed else {
        return;
    };
    let pair = closing_for(typed, language);

    // With a selection, an opener wraps the selected text.
    if start != end {
        let Some(close) = pair else {
            return;
        };
        swallow_typed(&ctx, typed);
        let start_byte = char_to_byte(text, start);
        let end_byte = char_to_byte(text, end);
        text.insert(end_byte, close);
        text.insert(start_byte, typed);
        state.cursor.set_char_range(Some(egui::text::CCursorRange {
            primary: egui::text::CCursor::new(end + 1),
            secondary: egui::text::CCursor::new(start + 1),
            h_pos: None,
        }));
        state.store(&ctx, id);
        return;
    }

    let cursor = end;
    let next = text.chars().nth(cursor);
    let skip = next == Some(typed) && matches!(typed, ')' | ']' | '}' | '>' | '"' | '\'');
    if !skip && pair.is_none() {
        return;
    }

    // Swallow the typed character; it is inserted below (or skipped over).
    swallow_typed(&ctx, typed);

    let new_cursor = if skip {
        cursor + 1
    } else if let Some(close) = pair {
        let byte = char_to_byte(text, cursor);
        text.insert(byte, typed);
        text.insert(byte + typed.len_utf8(), close);
        cursor + 1
    } else {
        return;
    };
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(new_cursor),
        )));
    state.store(&ctx, id);
}

/// Remove the typed character from this frame's input events.
fn swallow_typed(ctx: &egui::Context, typed: char) {
    ctx.input_mut(|input| {
        for event in &mut input.events {
            if let egui::Event::Text(text) = event
                && text.chars().count() == 1
                && text.starts_with(typed)
            {
                text.clear();
                break;
            }
        }
    });
}

/// The byte offset of the `char_index`th character in `text`.
fn char_to_byte(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(path: &str) -> EditorTab {
        EditorTab {
            path: PathBuf::from(path),
            title: display_name(Path::new(path)),
            content: String::new(),
            error: None,
            dirty: false,
            revision: 0,
        }
    }

    #[test]
    fn rename_path_rewrites_tabs_under_a_folder() {
        let mut editor = Editor::default();
        editor
            .dock_state
            .push_to_focused_leaf(tab(r"C:\proj\src\index.html"));
        editor
            .dock_state
            .push_to_focused_leaf(tab(r"C:\proj\srcx\other.html"));
        editor.active = Some(PathBuf::from(r"C:\proj\src\index.html"));

        editor.rename_path(Path::new(r"C:\proj\src"), Path::new(r"C:\proj\app"));

        let paths: Vec<PathBuf> = editor
            .dock_state
            .iter_all_tabs()
            .map(|(_, tab)| tab.path.clone())
            .collect();
        // The renamed folder is rewritten, its `/`-join keeps the new root…
        assert!(paths.contains(&PathBuf::from(r"C:\proj\app\index.html")));
        // …while a sibling with a matching string prefix is left alone.
        assert!(paths.contains(&PathBuf::from(r"C:\proj\srcx\other.html")));
        assert_eq!(
            editor.active,
            Some(PathBuf::from(r"C:\proj\app\index.html"))
        );
    }

    #[test]
    fn auto_close_inserts_the_matching_pair() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("auto_close_test");
        let mut text = String::from("ab");

        // Frame 1: draw the text edit so it registers state, and focus it.
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.memory_mut(|memory| memory.request_focus(id));
            ui.add(egui::TextEdit::singleline(&mut text).id(id));
        });
        output.textures_delta.clear();

        // Put the cursor between "a" and "b".
        let mut state = egui::text_edit::TextEditState::load(&ctx, id).expect("text edit state");
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(1),
            )));
        state.store(&ctx, id);

        // Frame 2: an opening bracket is typed.
        let input = egui::RawInput {
            events: vec![egui::Event::Text("(".to_owned())],
            ..Default::default()
        };
        let mut edited = text.clone();
        let mut output = ctx.run_ui(input, |ui| {
            auto_close(ui, id, &mut edited, "html");
            ui.add(egui::TextEdit::singleline(&mut edited).id(id));
        });
        output.textures_delta.clear();

        assert_eq!(edited, "a()b");
    }

    #[test]
    fn auto_close_wraps_a_selection() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("auto_close_wrap_test");
        let mut text = String::from("ab");

        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.memory_mut(|memory| memory.request_focus(id));
            ui.add(egui::TextEdit::singleline(&mut text).id(id));
        });
        output.textures_delta.clear();

        // Select "ab".
        let mut state = egui::text_edit::TextEditState::load(&ctx, id).expect("text edit state");
        state.cursor.set_char_range(Some(egui::text::CCursorRange {
            primary: egui::text::CCursor::new(2),
            secondary: egui::text::CCursor::new(0),
            h_pos: None,
        }));
        state.store(&ctx, id);

        let input = egui::RawInput {
            events: vec![egui::Event::Text("(".to_owned())],
            ..Default::default()
        };
        let mut edited = text.clone();
        let mut output = ctx.run_ui(input, |ui| {
            auto_close(ui, id, &mut edited, "html");
            ui.add(egui::TextEdit::singleline(&mut edited).id(id));
        });
        output.textures_delta.clear();

        assert_eq!(edited, "(ab)");
        // The selection stays on the wrapped text.
        let state = egui::text_edit::TextEditState::load(&ctx, id).expect("text edit state");
        let range = state.cursor.char_range().expect("cursor range");
        let (a, b): (usize, usize) = (range.primary.index.into(), range.secondary.index.into());
        assert_eq!((a.min(b), a.max(b)), (1, 3));
    }

    #[test]
    fn html_code_is_syntax_highlighted() {
        let ctx = egui::Context::default();
        let style = egui::Style::default();
        let theme = egui_extras::syntax_highlighting::CodeTheme::dark(13.0);
        let job = egui_extras::syntax_highlighting::highlight_with(
            &ctx,
            &style,
            &theme,
            "<p class=\"x\">hi</p>",
            "html",
            theme::syntect_settings(),
        );

        let colors: std::collections::BTreeSet<_> = job
            .sections
            .iter()
            .map(|section| {
                let color = section.format.color;
                (color.r(), color.g(), color.b())
            })
            .collect();
        assert!(
            colors.len() > 1,
            "expected several token colors, got {colors:?}"
        );
    }
}
