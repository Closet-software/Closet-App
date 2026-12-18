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
    /// Stable id of this tab's text edit (and its saved state), kept across
    /// renames so cursor, scroll and undo history survive them.
    text_id: egui::Id,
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
    /// A cursor jump waiting to be scrolled into view: the tab and the
    /// character index to center on.
    pending_scroll: Option<(PathBuf, usize)>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            dock_state: DockState::new(Vec::new()),
            active: None,
            pending_close: None,
            last_edit: None,
            pending_scroll: None,
        }
    }
}

impl Editor {
    /// Open `path` in a tab, or focus it if it is already open.
    pub fn open(&mut self, path: PathBuf) {
        if let Some(tab_path) = self.dock_state.find_tab_from(|tab| tab.path == path) {
            self.dock_state
                .set_focused_node_and_surface(tab_path.node_path());
            if let Err(err) = self.dock_state.set_active_tab(tab_path) {
                eprintln!("Could not focus the open tab: {err}");
            }
            self.active = Some(path);
            return;
        }

        let title = display_name(&path);
        let (content, error) = load_file(&path);
        let tab = EditorTab {
            text_id: egui::Id::unique(("editor_text", &path)),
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
    pub fn has_dirty_under(&self, path: &Path) -> bool {
        self.dock_state
            .iter_all_tabs()
            .any(|(_, tab)| tab.dirty && tab.error.is_none() && tab.path.starts_with(path))
    }

    /// Returns `true` if any open tab has unsaved changes.
    pub fn has_dirty(&self) -> bool {
        self.dock_state
            .iter_all_tabs()
            .any(|(_, tab)| tab.dirty && tab.error.is_none())
    }

    /// Remove all tabs (used when switching projects).
    pub fn clear(&mut self) {
        self.dock_state = DockState::new(Vec::new());
        self.active = None;
        self.pending_close = None;
        self.pending_scroll = None;
    }

    /// The path of the tab that is currently active, if any.
    pub fn active_path(&self) -> Option<&Path> {
        self.active.as_deref()
    }

    /// The paths of all open tabs, in dock order.
    pub fn tab_paths(&self) -> Vec<PathBuf> {
        self.dock_state
            .iter_all_tabs()
            .map(|(_, tab)| tab.path.clone())
            .collect()
    }

    /// The text edit id and content of the active tab.
    fn active_text(&self) -> Option<(egui::Id, &str)> {
        let active = self.active.as_deref()?;
        self.dock_state
            .iter_all_tabs()
            .find(|(_, tab)| tab.path == active && tab.error.is_none())
            .map(|(_, tab)| (tab.text_id, tab.content.as_str()))
    }

    /// The byte offset of the active tab's text cursor, if any.
    pub fn active_cursor_byte(&self, ctx: &egui::Context) -> Option<usize> {
        let (text_id, text) = self.active_text()?;
        let state = egui::text_edit::TextEditState::load(ctx, text_id)?;
        let range = state.cursor.char_range()?;
        let char_index: usize = range.primary.index.into();
        Some(
            text.char_indices()
                .nth(char_index)
                .map(|(byte, _)| byte)
                .unwrap_or(text.len()),
        )
    }

    /// Move the active tab's cursor to the element starting at `byte`, and
    /// scroll that line into view.
    pub fn jump_to_byte(&mut self, ctx: &egui::Context, byte: usize) {
        let char_index = self.active_text().map(|(_, text)| {
            text.get(..byte)
                .map(|prefix| prefix.chars().count())
                .unwrap_or_else(|| text.chars().count())
        });
        if let Some(char_index) = char_index {
            self.jump_to_char(ctx, char_index);
        }
    }

    /// Move the active tab's cursor to `char_index`, focusing the editor and
    /// scrolling the line into view.
    fn jump_to_char(&mut self, ctx: &egui::Context, char_index: usize) {
        let Some(path) = self.active.clone() else {
            return;
        };
        let Some(text_id) = self
            .dock_state
            .iter_all_tabs()
            .find(|(_, tab)| tab.path == path)
            .map(|(_, tab)| tab.text_id)
        else {
            return;
        };
        let Some(mut state) = egui::text_edit::TextEditState::load(ctx, text_id) else {
            return;
        };
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(char_index),
            )));
        state.store(ctx, text_id);
        ctx.memory_mut(|memory| memory.request_focus(text_id));
        self.pending_scroll = Some((path, char_index));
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
    pub fn active_content(&self) -> Option<(&Path, &str, u64)> {
        let active = self.active.as_deref()?;
        self.dock_state
            .iter_all_tabs()
            .find(|(_, tab)| tab.path == active && tab.error.is_none())
            .map(|(_, tab)| (tab.path.as_path(), tab.content.as_str(), tab.revision))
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
            // The last tab may have been closed by the dock itself (its X),
            // not through `close_active`.
            self.active = None;
            empty_state(ui);
            return None;
        }

        let mut style = Style::from_egui(ui.style().as_ref());
        // The editor should fill the central area edge to edge.
        style.dock_area_padding = None;
        style.tab.tab_body.inner_margin = egui::Margin::ZERO;
        {
            let Editor {
                dock_state,
                pending_close,
                last_edit,
                pending_scroll,
                ..
            } = self;
            let mut viewer = EditorTabViewer {
                pending_close,
                last_edit,
                pending_scroll,
                auto_close: settings.auto_close,
                font_size: settings.font_size,
            };
            DockArea::new(dock_state)
                .style(style)
                .show_add_buttons(false)
                .show_leaf_close_all_buttons(false)
                .show_inside(ui, &mut viewer);
        }

        self.active = self
            .dock_state
            .find_active_focused()
            .map(|(_, tab)| tab.path.clone());

        // Forget a scroll target whose tab was closed before it was drawn.
        if let Some((pending, _)) = &self.pending_scroll
            && !self
                .dock_state
                .iter_all_tabs()
                .any(|(_, tab)| &tab.path == pending)
        {
            self.pending_scroll = None;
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
                let enter = crate::ui::confirm_with_enter(ui);
                let escape = crate::ui::cancel_with_escape(ui);
                ui.horizontal(|ui| {
                    if ui.button("Discard").clicked() || enter {
                        discard = true;
                    }
                    if ui.button("Cancel").clicked() || escape {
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
    pending_scroll: &'a mut Option<(PathBuf, usize)>,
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

    /// The editor scrolls itself. `egui_dock` would otherwise wrap every tab
    /// in its own `ScrollArea`, where the available size is unbounded and the
    /// editor can't tell how much room it actually has.
    fn scroll_bars(&self, _tab: &Self::Tab) -> [bool; 2] {
        [false, false]
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        if let Some(error) = &tab.error {
            ui.add_space(8.0);
            ui.label(RichText::new(error).color(theme::DANGER));
            return;
        }

        let language = language_for(&tab.path);
        let text_id = tab.text_id;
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

        // The text edit is at least as tall as the visible area, so the whole
        // central panel is clickable. This is measured before the scroll area:
        // inside it the available height is unbounded.
        let row_height =
            ui.fonts_mut(|fonts| fonts.row_height(&egui::FontId::monospace(self.font_size)));
        let available = ui.available_size();
        let rows = ((available.y - 16.0) / row_height).floor().max(1.0) as usize;

        // A jump from the elements panel centers the target line.
        let scroll_to_line = self
            .pending_scroll
            .as_ref()
            .filter(|(path, _)| path == &tab.path)
            .map(|(_, char_index)| {
                tab.content
                    .chars()
                    .take(*char_index)
                    .filter(|character| *character == '\n')
                    .count()
            });

        // Stable id per tab: egui memory (persisted by eframe) keeps each
        // tab's scroll position between runs, across renames too.
        let mut scroll_area = egui::ScrollArea::vertical()
            .id_salt(("editor_scroll", tab.text_id))
            .auto_shrink([false, false]);
        if let Some(line) = scroll_to_line {
            let offset = (line as f32 * row_height - available.y / 2.0).max(0.0);
            scroll_area = scroll_area.vertical_scroll_offset(offset);
        }
        scroll_area.show(ui, |ui| {
            let response = ui.add(
                egui::TextEdit::multiline(&mut tab.content)
                    .id(text_id)
                    .layouter(&mut layouter)
                    .code_editor()
                    .desired_width(available.x)
                    .min_size(available)
                    .desired_rows(rows)
                    .frame(editor_frame(ui.visuals())),
            );
            if response.changed() {
                tab.dirty = true;
                tab.revision += 1;
                *self.last_edit = Some(ui.input(|i| i.time));
            }
        });
        if scroll_to_line.is_some() {
            *self.pending_scroll = None;
        }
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

/// The frame of the editor's text area.
///
/// egui outlines a focused text edit with [`egui::Visuals::selection`]'s
/// stroke; the editor fills the whole main panel, so that outline would draw a
/// border around it whenever it has focus. Passing an explicit frame keeps the
/// padding and background while dropping the border.
fn editor_frame(visuals: &egui::Visuals) -> egui::Frame {
    egui::Frame::default()
        .fill(visuals.text_edit_bg_color())
        .inner_margin(egui::Margin::same(8))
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
            text_id: egui::Id::unique(("editor_text", Path::new(path))),
            path: PathBuf::from(path),
            title: display_name(Path::new(path)),
            content: String::new(),
            error: None,
            dirty: false,
            revision: 0,
        }
    }

    #[test]
    fn editor_frame_has_no_border() {
        let frame = editor_frame(&egui::Visuals::dark());
        assert_eq!(frame.stroke, egui::Stroke::NONE);
        assert_eq!(frame.inner_margin, egui::Margin::same(8));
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
    fn rename_keeps_the_tab_state_id() {
        let mut editor = Editor::default();
        let before = tab(r"C:\proj\src\index.html");
        let text_id = before.text_id;
        editor.dock_state.push_to_focused_leaf(before);

        editor.rename_path(Path::new(r"C:\proj\src"), Path::new(r"C:\proj\app"));

        let after = editor
            .dock_state
            .iter_all_tabs()
            .map(|(_, tab)| tab)
            .next()
            .expect("the tab is still open");
        assert_eq!(after.path, PathBuf::from(r"C:\proj\app\index.html"));
        // Cursor, scroll and undo history live under this id.
        assert_eq!(after.text_id, text_id);
    }

    #[test]
    fn closing_the_last_tab_clears_the_active_path() {
        let mut editor = Editor::default();
        editor.dock_state.push_to_focused_leaf(tab("index.html"));
        editor.active = Some(PathBuf::from("index.html"));

        let tab_path = editor
            .dock_state
            .find_tab_from(|_| true)
            .expect("the tab exists");
        editor.dock_state.remove_tab(tab_path);

        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            editor.show(ui, &crate::settings::EditorSettings::default());
        });
        output.textures_delta.clear();

        assert_eq!(editor.active, None);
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
