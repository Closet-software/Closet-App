use crate::misc::html_elements::{self, Element as HtmlElement};
use crate::misc::project_files::Project;
use crate::settings::{AppearanceSettings, Settings as AppSettings};
use crate::ui::command_palette::{CommandPalette, PaletteAction};
use crate::ui::confirm_with_enter;
use crate::ui::editor::Editor;
use crate::ui::file_dialog::{FileDialog, FileDialogResult};
use crate::ui::new_project::NewProjectDialog;
use crate::ui::panels::{FileTreeAction, PanelAction, Panels};
use crate::ui::shortcuts::{AppCommand, Shortcuts};
use crate::ui::theme;
use crate::ui::title_bar::TitleBar;
use crate::ui::windows::{About, Settings};
use eframe::egui::{self, CursorIcon, PointerButton, Pos2, Rect, ResizeDirection, ViewportCommand};
use std::path::{Path, PathBuf};

const RESIZE_EDGE: f32 = 5.0;

/// How much Ctrl+Plus and Ctrl+Minus change the UI scale.
const ZOOM_STEP: f32 = 0.05;

// Storage keys for the state kept between runs.
const KEY_PROJECT: &str = "project_root";
const KEY_PANEL_PROJECT_FILES: &str = "panel_project_files";
const KEY_PANEL_ELEMENTS: &str = "panel_elements";
const KEY_RECENT_PROJECTS: &str = "recent_projects";
const KEY_RECENT_FILES: &str = "recent_files";
const KEY_SETTINGS_PAGE: &str = "settings_page";
const KEY_SETTINGS_POSITION: &str = "settings_position";
const KEY_OPEN_TABS: &str = "open_tabs";
const KEY_ACTIVE_TAB: &str = "active_tab";

/// How many recent projects are remembered.
const MAX_RECENT_PROJECTS: usize = 10;

/// How many recently opened files are remembered.
const MAX_RECENT_FILES: usize = 20;

/// The element tree of the active tab, re-parsed only when the tab changes.
#[derive(Default)]
struct ElementsCache {
    path: Option<PathBuf>,
    revision: u64,
    tree: Option<HtmlElement>,
}

/// An item stored in the internal file clipboard.
#[derive(Clone, Debug)]
struct FileClipboard {
    path: PathBuf,
    cut: bool,
}

/// A small, single-button message window.
struct Notice {
    title: String,
    message: String,
}

#[derive(Default)]
struct Windows {
    about: About,
    settings: Settings,
}

#[derive(Default)]
pub struct MyApp {
    windows: Windows,
    title_bar: TitleBar,
    panels: Panels,
    editor: Editor,
    file_dialog: FileDialog,
    clipboard: Option<FileClipboard>,
    project: Option<Project>,
    new_project: NewProjectDialog,
    notice: Option<Notice>,
    shortcuts: Shortcuts,
    settings: AppSettings,
    /// The settings file needs to be written once the user stops changing it.
    settings_dirty: bool,
    /// When the last settings change happened (egui time, in seconds).
    settings_changed_at: Option<f64>,
    /// The UI scale has been applied to this run.
    zoom_applied: bool,
    /// A UI scale waiting to be applied once the slider is released.
    pending_zoom: Option<f32>,
    elements: ElementsCache,
    recent_projects: Vec<PathBuf>,
    /// Files opened recently, newest first; the command palette lists them
    /// before the rest of the project.
    recent_files: Vec<PathBuf>,
    command_palette: CommandPalette,
    /// The "Unsaved changes" quit dialog is showing.
    confirm_quit: bool,
    /// The user chose to quit despite unsaved changes.
    quit_confirmed: bool,
    /// Edit events (undo, paste, …) waiting to be injected at the start of the
    /// next frame, before any widget runs.
    pending_edit_events: Vec<egui::Event>,
}

impl eframe::App for MyApp {
    /// Persist the session: the open project and the panel layout.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let project = self
            .project
            .as_ref()
            .map(|project| project.root.to_string_lossy().into_owned())
            .unwrap_or_default();
        storage.set_string(KEY_PROJECT, project);
        storage.set_string(
            KEY_PANEL_PROJECT_FILES,
            self.panels.project_files.to_string(),
        );
        storage.set_string(KEY_PANEL_ELEMENTS, self.panels.elements.to_string());
        // Don't lose a settings change if the app closes before the debounce.
        if self.settings_dirty
            && let Err(message) = self.settings.save()
        {
            eprintln!("Could not save settings: {message}");
        }
        let recent: Vec<String> = self
            .recent_projects
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        storage.set_string(KEY_RECENT_PROJECTS, recent.join("\n"));

        let recent: Vec<String> = self
            .recent_files
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        storage.set_string(KEY_RECENT_FILES, recent.join("\n"));

        // Settings window state.
        storage.set_string(
            KEY_SETTINGS_PAGE,
            self.windows.settings.page_id().to_owned(),
        );
        if let Some(position) = self.windows.settings.position() {
            storage.set_string(
                KEY_SETTINGS_POSITION,
                format!("{},{}", position.x, position.y),
            );
        }

        // Open editor tabs, restored on the next run.
        let tabs: Vec<String> = self
            .editor
            .tab_paths()
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        storage.set_string(KEY_OPEN_TABS, tabs.join("\n"));
        let active = self
            .editor
            .active_path()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        storage.set_string(KEY_ACTIVE_TAB, active);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.flush_edit_events(ui.ctx());

        // The window is frameless outside of macOS, so we provide our own
        // resize borders along the inside edge of the window. The title-bar
        // controls keep their clicks.
        let controls = title_bar_controls_rect(ui.ctx().viewport_rect());
        handle_window_resize(ui.ctx(), false, controls);
        self.handle_quit_request(ui.ctx());

        // Apply the saved UI scale once the egui memory (which also stores a
        // zoom factor) has been restored. egui's built-in keyboard zoom is
        // disabled in `new`; `handle_zoom_input` keeps the setting and the
        // actual zoom factor in sync from here on.
        if !self.zoom_applied {
            self.zoom_applied = true;
            self.apply_ui_scale(ui.ctx(), self.settings.appearance.ui_scale);
        }
        self.handle_zoom_input(ui.ctx());

        let action = self.title_bar.show(
            ui,
            &mut self.windows.about,
            &mut self.panels,
            &self.shortcuts,
            &self.recent_projects,
            self.project.as_ref().map(|project| project.name.as_str()),
            self.editor.can_save(),
        );
        if let Some(command) = action {
            self.run_command(ui.ctx(), command);
        }

        self.refresh_elements();

        let selected_element = self.selected_element_span(ui.ctx());
        let action = self.panels.show(
            ui,
            self.project.as_ref(),
            self.editor.active_path(),
            self.clipboard.as_ref().map(|clipboard| &clipboard.path),
            self.elements.tree.as_ref(),
            selected_element.as_ref(),
        );
        match action {
            Some(PanelAction::File(action)) => self.run_file_action(ui.ctx(), action),
            Some(PanelAction::JumpToElement(byte)) => self.editor.jump_to_byte(ui.ctx(), byte),
            None => {}
        }

        let auto_save_error = egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(theme::EDITOR_BG))
            .show(ui, |ui| self.editor.show(ui, &self.settings.editor))
            .inner;
        if let Some(message) = auto_save_error {
            self.notice = Some(Notice {
                title: "Could not save file".to_owned(),
                message,
            });
        }

        if let Some(project) = self.new_project.show(ui.ctx()) {
            let index = project.root.join("index.html");
            self.set_project(ui.ctx(), project);
            if index.is_file() {
                self.editor.open(index.clone());
                self.remember_recent_file(&index);
            }
        }

        if let Some(result) = self.file_dialog.show(ui.ctx()) {
            self.run_file_dialog_result(result);
        }

        self.windows.about.show(ui);
        let settings_response = self.windows.settings.show(ui, &mut self.settings);
        if settings_response.changed {
            self.settings_dirty = true;
            self.settings_changed_at = Some(ui.input(|i| i.time));
            // Don't zoom mid-drag: the slider would move under the pointer and
            // change the value again, over and over.
            self.pending_zoom = Some(self.settings.appearance.ui_scale);
        }
        if let Some(zoom) = self.pending_zoom
            && !settings_response.pointer_down
            && !ui.input(|i| i.pointer.any_down())
        {
            self.pending_zoom = None;
            ui.ctx().set_zoom_factor(zoom);
        }
        if let Some(scale) = settings_response.zoom_requested
            && !settings_response.pointer_down
        {
            // The Settings window has its own input; apply its zoom request
            // here, once, exactly like the main window's.
            self.apply_ui_scale(ui.ctx(), scale);
        }
        // Write settings.json once the user stops fiddling with a control.
        if self.settings_dirty {
            let now = ui.input(|i| i.time);
            match self.settings_changed_at {
                Some(changed_at) if now - changed_at < 0.5 => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(250));
                }
                _ => {
                    self.settings_dirty = false;
                    if let Err(message) = self.settings.save() {
                        self.notice = Some(Notice {
                            title: "Could not save settings".to_owned(),
                            message,
                        });
                    }
                }
            }
        }
        self.show_notice(ui.ctx());
        self.show_quit_dialog(ui.ctx());

        // The command palette floats over everything.
        // Drop recent files that no longer exist while the list is visible.
        if self.command_palette.is_open() {
            self.recent_files.retain(|path| path.is_file());
        }
        let files: &[PathBuf] = match &self.project {
            Some(project) => project.files(),
            None => &[],
        };
        let root = self.project.as_ref().map(|project| project.root.clone());
        if let Some(action) = self.command_palette.show(
            ui.ctx(),
            files,
            &self.recent_files,
            root.as_deref(),
            &self.shortcuts,
        ) {
            match action {
                PaletteAction::OpenFile(path) => {
                    self.editor.open(path.clone());
                    self.remember_recent_file(&path);
                }
                PaletteAction::Run(command) => self.run_command(ui.ctx(), command),
            }
        }

        // Handle keyboard shortcuts last, so focused text fields get the
        // chance to handle a key first (e.g. Ctrl+W deletes a word while
        // typing, but closes the tab otherwise).
        if let Some(command) = self.shortcuts.command(ui.ctx()) {
            self.run_command(ui.ctx(), command);
            // The command may change what is drawn (e.g. opening the
            // command palette); make sure that is repainted right away.
            ui.ctx().request_repaint();
        }
    }
}

impl MyApp {
    /// Create the app, restoring the project and panels from the last run.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut app = Self::default();

        // The app owns zooming so every change is clamped and reflected in the
        // settings slider.
        cc.egui_ctx
            .options_mut(|options| options.zoom_with_keyboard = false);

        // User preferences live in settings.json.
        let (settings, error) = AppSettings::load();
        app.settings = settings;
        if let Some(message) = error {
            app.notice = Some(Notice {
                title: "Could not load settings".to_owned(),
                message,
            });
        }

        let Some(storage) = cc.storage else {
            return app;
        };

        if let Some(root) = storage.get_string(KEY_PROJECT)
            && !root.is_empty()
            && let Ok(project) = Project::open(PathBuf::from(root))
        {
            app.set_project(&cc.egui_ctx, project);
        }

        let flag = |key: &str, value: &mut bool| {
            if let Some(stored) = storage.get_string(key) {
                *value = stored == "true";
            }
        };
        flag(KEY_PANEL_PROJECT_FILES, &mut app.panels.project_files);
        flag(KEY_PANEL_ELEMENTS, &mut app.panels.elements);

        if let Some(recent) = storage.get_string(KEY_RECENT_PROJECTS) {
            app.recent_projects = stored_paths(&recent);
            app.recent_projects.truncate(MAX_RECENT_PROJECTS);
        }

        if let Some(recent) = storage.get_string(KEY_RECENT_FILES) {
            app.recent_files = stored_paths(&recent);
            app.recent_files.truncate(MAX_RECENT_FILES);
        }

        if let Some(page) = storage.get_string(KEY_SETTINGS_PAGE) {
            app.windows.settings.set_page_id(&page);
        }
        if let Some(position) = storage
            .get_string(KEY_SETTINGS_POSITION)
            .as_deref()
            .and_then(parse_position)
        {
            app.windows.settings.set_position(Some(position));
        }

        // Reopen the tabs from the last run, then focus the active one.
        if let Some(tabs) = storage.get_string(KEY_OPEN_TABS) {
            for path in stored_paths(&tabs) {
                if path.is_file() {
                    app.editor.open(path);
                }
            }
        }
        if let Some(active) = storage.get_string(KEY_ACTIVE_TAB) {
            let active = PathBuf::from(active);
            if active.is_file() {
                app.editor.open(active);
            }
        }

        app
    }

    /// Apply `scale` to both the saved setting and egui's zoom factor.
    fn apply_ui_scale(&mut self, ctx: &egui::Context, scale: f32) {
        let scale = AppearanceSettings::clamp_ui_scale(scale);
        if self.settings.appearance.ui_scale != scale {
            self.settings.appearance.ui_scale = scale;
            self.settings_dirty = true;
            self.settings_changed_at = Some(ctx.input(|i| i.time));
        }
        ctx.set_zoom_factor(scale);
    }

    /// Handle keyboard, wheel, and pinch zoom, clamped to the settings range.
    fn handle_zoom_input(&mut self, ctx: &egui::Context) {
        if let Some(scale) = requested_zoom(ctx, self.settings.appearance.ui_scale) {
            self.apply_ui_scale(ctx, scale);
        }
    }

    /// Re-parse the active tab's HTML when it changed.
    fn refresh_elements(&mut self) {
        // The tree is only used by the elements panel: don't parse while it is
        // hidden. The revision check catches up when it is shown again.
        if !self.panels.elements {
            return;
        }

        let Some((path, text, revision)) = self.editor.active_content() else {
            self.elements = ElementsCache::default();
            return;
        };

        let is_html = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                matches!(extension.to_ascii_lowercase().as_str(), "html" | "htm")
            });
        if self.elements.path.as_deref() == Some(path)
            && self.elements.revision == revision
            && self.elements.tree.is_some() == is_html
        {
            return;
        }

        let tree = if is_html {
            Some(html_elements::parse(text))
        } else {
            None
        };
        self.elements = ElementsCache {
            path: Some(path.to_path_buf()),
            revision,
            tree,
        };
    }

    /// The byte range of the element containing the editor cursor, if any.
    fn selected_element_span(&self, ctx: &egui::Context) -> Option<std::ops::Range<usize>> {
        if !self.panels.elements {
            return None;
        }
        let byte = self.editor.active_cursor_byte(ctx)?;
        let tree = self.elements.tree.as_ref()?;
        html_elements::deepest(tree, byte)
            .filter(|element| element.tag != "#document")
            .map(|element| element.span.clone())
    }

    /// Catch a requested window close while tabs have unsaved changes, so the    /// user can't lose work by accident. Covers the title-bar close button,
    /// the Quit menu item and Alt+F4 alike.
    fn handle_quit_request(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.quit_confirmed || !self.editor.has_dirty() {
            return;
        }

        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        self.confirm_quit = true;
    }

    fn show_quit_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_quit {
            return;
        }

        let mut quit = false;
        let mut cancel = false;
        egui::Window::new("Unsaved changes")
            .id(egui::Id::unique("quit_confirm"))
            .collapsible(false)
            .resizable(false)
            .constrain_to(ctx.viewport_rect())
            .default_pos(ctx.viewport_rect().center())
            .pivot(egui::Align2::CENTER_CENTER)
            .show(ctx, |ui| {
                ui.label("Some files have unsaved changes.");
                ui.label("Quit anyway?");
                ui.add_space(8.0);
                let enter = confirm_with_enter(ui);
                let escape = crate::ui::cancel_with_escape(ui);
                ui.horizontal(|ui| {
                    if ui.button("Quit Without Saving").clicked() || enter {
                        quit = true;
                    }
                    if ui.button("Cancel").clicked() || escape {
                        cancel = true;
                    }
                });
            });

        if quit {
            self.confirm_quit = false;
            self.quit_confirmed = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if cancel {
            self.confirm_quit = false;
        }
    }

    /// Run an [`AppCommand`], whether it came from a menu or a shortcut.
    fn run_command(&mut self, ctx: &egui::Context, command: AppCommand) {
        match command {
            AppCommand::NewFile => {
                // Create next to the active file, or in the project root.
                let parent = self
                    .editor
                    .active_path()
                    .and_then(|path| path.parent().map(Path::to_path_buf))
                    .or_else(|| self.project.as_ref().map(|project| project.root.clone()));
                if let Some(parent) = parent {
                    self.file_dialog.open_new_file(&parent);
                }
            }
            AppCommand::NewProject => self.new_project.open_dialog(),
            AppCommand::OpenProject => self.open_project(ctx),
            AppCommand::OpenFile => self.open_file(),
            AppCommand::OpenRecent(root) => match Project::open(root.clone()) {
                Ok(project) => self.set_project(ctx, project),
                Err(err) => {
                    // Forget projects that can't be opened anymore.
                    self.recent_projects.retain(|path| path != &root);
                    self.notice = Some(Notice {
                        title: "Could not open project".to_owned(),
                        message: err.to_string(),
                    });
                }
            },
            AppCommand::ClearRecent => self.recent_projects.clear(),
            AppCommand::Save => self.save_active(ctx),
            AppCommand::SaveAs => self.save_active_as(),
            AppCommand::CloseTab => self.editor.close_active(),
            AppCommand::Undo => self.send_edit_event(egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }),
            AppCommand::Redo => self.send_edit_event(egui::Event::Key {
                key: egui::Key::Y,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }),
            AppCommand::Cut => self.send_edit_event(egui::Event::Cut),
            AppCommand::Copy => self.send_edit_event(egui::Event::Copy),
            AppCommand::Paste => match arboard::Clipboard::new() {
                Ok(mut clipboard) => match clipboard.get_text() {
                    Ok(text) => self.send_edit_event(egui::Event::Paste(text)),
                    Err(err) => {
                        self.notice = Some(Notice {
                            title: "Could not paste".to_owned(),
                            message: format!("Could not read the clipboard: {err}"),
                        });
                    }
                },
                Err(err) => {
                    self.notice = Some(Notice {
                        title: "Could not paste".to_owned(),
                        message: format!("Could not open the clipboard: {err}"),
                    });
                }
            },
            AppCommand::ToggleProjectFiles => {
                self.panels.project_files = !self.panels.project_files
            }
            AppCommand::ToggleElements => self.panels.elements = !self.panels.elements,
            AppCommand::ToggleFullscreen => {
                let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
            }
            AppCommand::CommandPalette => self.command_palette.toggle(),
            AppCommand::About => self.windows.about.is_open = true,
            AppCommand::Settings => self.windows.settings.open(ctx),
        }
    }

    /// Queue an input event for the focused text editor. It is injected at the
    /// start of the next frame, so it works no matter where in the frame the
    /// command ran.
    fn send_edit_event(&mut self, event: egui::Event) {
        self.pending_edit_events.push(event);
    }

    /// Inject edit events queued on earlier frames, before widgets run.
    fn flush_edit_events(&mut self, ctx: &egui::Context) {
        if self.pending_edit_events.is_empty() {
            return;
        }
        let events = std::mem::take(&mut self.pending_edit_events);
        ctx.input_mut(|input| input.events.extend(events));
    }

    /// Ask for a folder with the native picker and open it as a project.
    fn open_project(&mut self, ctx: &egui::Context) {
        let mut dialog = rfd::FileDialog::new().set_title("Open Project");
        if let Some(project) = &self.project {
            dialog = dialog.set_directory(&project.root);
        }

        let Some(root) = dialog.pick_folder() else {
            return;
        };

        match Project::open(root) {
            Ok(project) => self.set_project(ctx, project),
            Err(err) => {
                self.notice = Some(Notice {
                    title: "Could not open project".to_owned(),
                    message: err.to_string(),
                });
            }
        }
    }

    /// Make `project` the active project and reflect it in the window title.
    fn set_project(&mut self, ctx: &egui::Context, project: Project) {
        ctx.send_viewport_cmd(ViewportCommand::Title(format!("{} — Closet", project.name)));
        self.editor.clear();
        self.clipboard = None;
        // Remember it for the File → Open Recent list.
        self.recent_projects.retain(|path| path != &project.root);
        self.recent_projects.insert(0, project.root.clone());
        self.recent_projects.truncate(MAX_RECENT_PROJECTS);
        self.project = Some(project);
    }

    /// Remember `path` as the most recently opened file.
    fn remember_recent_file(&mut self, path: &Path) {
        self.recent_files.retain(|recent| recent.as_path() != path);
        self.recent_files.insert(0, path.to_path_buf());
        self.recent_files.truncate(MAX_RECENT_FILES);
    }

    /// Follow a renamed file or folder in the recent files list.
    fn rename_recent_file(&mut self, from: &Path, to: &Path) {
        for recent in &mut self.recent_files {
            if let Ok(rest) = recent.strip_prefix(from) {
                *recent = to.join(rest);
            }
        }
    }

    /// Forget a deleted file or folder in the recent files list.
    fn forget_recent_file(&mut self, path: &Path) {
        self.recent_files.retain(|recent| !recent.starts_with(path));
    }

    /// Open a file picked with the native dialog, with or without a project.
    fn open_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Open File")
            .add_filter(
                "Website files",
                &["html", "htm", "css", "js", "json", "md", "txt"],
            )
            .add_filter("All files", &["*"])
            .pick_file()
        else {
            return;
        };
        self.editor.open(path.clone());
        self.remember_recent_file(&path);
    }

    fn show_notice(&mut self, ctx: &egui::Context) {
        let Some(notice) = &self.notice else {
            return;
        };

        let mut open = true;
        let mut dismiss = false;
        egui::Window::new(&notice.title)
            .id(egui::Id::unique("app_notice"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .constrain_to(ctx.viewport_rect())
            .default_pos(ctx.viewport_rect().center())
            .pivot(egui::Align2::CENTER_CENTER)
            .show(ctx, |ui| {
                ui.label(&notice.message);
                ui.add_space(8.0);
                let enter = confirm_with_enter(ui);
                let escape = crate::ui::cancel_with_escape(ui);
                if ui.button("OK").clicked() || enter || escape {
                    dismiss = true;
                }
            });

        if !open || dismiss {
            self.notice = None;
        }
    }

    /// Run a file-tree action requested by the project panel.
    fn run_file_action(&mut self, ctx: &egui::Context, action: FileTreeAction) {
        match action {
            FileTreeAction::OpenFile(path) => {
                self.editor.open(path.clone());
                self.remember_recent_file(&path);
            }
            FileTreeAction::NewFile { parent } => {
                self.file_dialog.open_new_file(&parent);
            }
            FileTreeAction::NewFolder { parent } => {
                self.file_dialog.open_new_folder(&parent);
            }
            FileTreeAction::Reveal { path } => self.reveal_in_explorer(&path),
            FileTreeAction::Copy { path } => self.set_clipboard(path, false),
            FileTreeAction::Cut { path } => self.set_clipboard(path, true),
            FileTreeAction::Paste { target } => self.paste(&target),
            FileTreeAction::CopyPath { path, relative } => {
                let text = if let (Some(project), true) = (&self.project, relative) {
                    strip_prefix_ci(&path, &project.root)
                        .map(|path| path.display().to_string())
                        .unwrap_or_else(|| path.display().to_string())
                } else {
                    path.display().to_string()
                };
                self.copy_text(ctx, text);
            }
            FileTreeAction::CopyFullPath { path } => {
                self.copy_text(ctx, path.display().to_string());
            }
            FileTreeAction::Rename { path } => self.file_dialog.open_rename(&path),
            FileTreeAction::Delete { path } => {
                self.file_dialog
                    .open_delete(&path, self.editor.has_dirty_under(&path));
            }
        }
    }

    fn run_file_dialog_result(&mut self, result: FileDialogResult) {
        match result {
            FileDialogResult::CreateFile { parent, name } => {
                let path = parent.join(&name);
                let created = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path);
                if let Err(err) = created {
                    self.notice = Some(Notice {
                        title: "Could not create file".to_owned(),
                        message: format!("Could not create {}: {err}", path.display()),
                    });
                } else {
                    self.refresh_project_tree();
                    self.editor.open(path.clone());
                    self.remember_recent_file(&path);
                }
            }
            FileDialogResult::CreateFolder { parent, name } => {
                let path = parent.join(&name);
                if let Err(err) = std::fs::create_dir(&path) {
                    self.notice = Some(Notice {
                        title: "Could not create folder".to_owned(),
                        message: format!("Could not create {}: {err}", path.display()),
                    });
                } else {
                    self.refresh_project_tree();
                }
            }
            FileDialogResult::Rename { from, to } => {
                let result = if to != from && to.exists() && !same_path(&to, &from) {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::AlreadyExists,
                        "A file or folder with this name already exists.",
                    ))
                } else {
                    std::fs::rename(&from, &to)
                };
                if let Err(err) = result {
                    self.notice = Some(Notice {
                        title: "Could not rename".to_owned(),
                        message: format!("Could not rename to {}: {err}", to.display()),
                    });
                } else {
                    self.refresh_project_tree();
                    self.editor.rename_path(&from, &to);
                    self.rename_recent_file(&from, &to);
                }
            }
            FileDialogResult::Delete { path } => {
                let is_dir = path.is_dir();
                let result = if is_dir {
                    std::fs::remove_dir_all(&path)
                } else {
                    std::fs::remove_file(&path)
                };
                if let Err(err) = result {
                    self.notice = Some(Notice {
                        title: "Could not delete".to_owned(),
                        message: format!("Could not delete {}: {err}", path.display()),
                    });
                } else {
                    if self
                        .clipboard
                        .as_ref()
                        .is_some_and(|clip| clip.path == path)
                    {
                        self.clipboard = None;
                    }
                    self.editor.close_under(&path);
                    self.forget_recent_file(&path);
                    self.refresh_project_tree();
                }
            }
        }
    }

    fn set_clipboard(&mut self, path: PathBuf, cut: bool) {
        self.clipboard = Some(FileClipboard { path, cut });
    }

    fn copy_text(&self, ctx: &egui::Context, text: String) {
        // Silently ignore clipboard failures; egui owns the backend here.
        ctx.copy_text(text);
    }

    fn paste(&mut self, target: &Path) {
        let Some(source) = self.clipboard.clone() else {
            return;
        };
        let was_cut = source.cut;
        let source = source.path;

        if source == target || target.starts_with(&source) {
            self.notice = Some(Notice {
                title: "Could not paste".to_owned(),
                message: "A folder cannot be pasted into itself.".to_owned(),
            });
            return;
        }

        let destination = target.join(source.file_name().unwrap_or_default());

        let result = if was_cut {
            move_path(&source, &destination)
        } else if source.is_dir() {
            copy_tree(&source, &destination)
        } else if source.is_file() {
            if destination.exists() {
                Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "A file with this name already exists here.",
                ))
            } else {
                std::fs::copy(&source, &destination).map(|_| ())
            }
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "The clipboard item is not a file or folder.",
            ))
        };

        match result {
            Ok(()) => {
                if was_cut {
                    // Move the open tabs along with the file/folder.
                    self.editor.rename_path(&source, &destination);
                    self.rename_recent_file(&source, &destination);
                    self.clipboard = None;
                }
                self.refresh_project_tree();
            }
            Err(err) => {
                self.notice = Some(Notice {
                    title: "Could not paste".to_owned(),
                    message: format!("Could not paste into {}: {err}", target.display()),
                });
            }
        }
    }

    fn reveal_in_explorer(&mut self, path: &Path) {
        #[cfg(target_os = "windows")]
        let result = if path.is_dir() {
            std::process::Command::new("explorer").arg(path).spawn()
        } else {
            // explorer parses this argument itself, so quote the path.
            std::process::Command::new("explorer")
                .arg(format!("/select,\"{}\"", path.display()))
                .spawn()
        };
        #[cfg(target_os = "macos")]
        let result = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn();
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        let result = std::process::Command::new("xdg-open").arg(path).spawn();

        if let Err(err) = result {
            self.notice = Some(Notice {
                title: "Could not reveal file".to_owned(),
                message: format!("Could not open {}: {err}", path.display()),
            });
        }
    }

    fn save_active(&mut self, ctx: &egui::Context) {
        if let Some(Err(message)) = self.editor.save_active() {
            self.notice = Some(Notice {
                title: "Could not save file".to_owned(),
                message,
            });
            ctx.request_repaint();
        }
    }

    /// Ask where to save the active tab, then save it there.
    fn save_active_as(&mut self) {
        let Some(path) = self.editor.active_path().map(Path::to_path_buf) else {
            return;
        };

        let mut dialog = rfd::FileDialog::new().set_title("Save As");
        if let Some(parent) = path.parent() {
            dialog = dialog.set_directory(parent);
        }
        if let Some(name) = path.file_name() {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
        let Some(target) = dialog.save_file() else {
            return;
        };

        let inside_project = self
            .project
            .as_ref()
            .is_some_and(|project| strip_prefix_ci(&target, &project.root).is_some());

        match self.editor.save_as(&target) {
            None => {}
            Some(Err(message)) => {
                self.notice = Some(Notice {
                    title: "Could not save file".to_owned(),
                    message,
                });
            }
            Some(Ok(())) => {
                self.remember_recent_file(&target);
                if inside_project {
                    self.refresh_project_tree();
                }
            }
        }
    }

    fn refresh_project_tree(&mut self) {
        if let Some(project) = self.project.as_mut()
            && let Err(err) = project.refresh_tree()
        {
            self.notice = Some(Notice {
                title: "Could not refresh project".to_owned(),
                message: format!("Could not read {}: {err}", project.root.display()),
            });
        }
    }
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    // Iterative: a deeply nested source must not overflow the stack.
    let mut pending = vec![(src.to_path_buf(), dst.to_path_buf())];
    while let Some((from, to)) = pending.pop() {
        std::fs::create_dir_all(&to)?;
        for entry in std::fs::read_dir(&from)? {
            let entry = entry?;
            let target = to.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                pending.push((entry.path(), target));
            } else {
                std::fs::copy(entry.path(), &target)?;
            }
        }
    }
    Ok(())
}

/// Move a file or folder, falling back to copy-then-delete across volumes.
fn move_path(src: &Path, dst: &Path) -> std::io::Result<()> {
    if dst.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "A file or folder with this name already exists here.",
        ));
    }

    if std::fs::rename(src, dst).is_ok() {
        return Ok(());
    }

    // `rename` fails across filesystems; copy and then remove the original.
    if src.is_dir() {
        copy_tree(src, dst)?;
        std::fs::remove_dir_all(src)
    } else {
        std::fs::copy(src, dst)?;
        std::fs::remove_file(src)
    }
}

/// Paths stored as one path per line.
fn stored_paths(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Whether two paths refer to the same location, ignoring case on Windows.
fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(target_os = "windows") {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
    }
}

/// `path` relative to `prefix`, ignoring case on Windows.
fn strip_prefix_ci(path: &Path, prefix: &Path) -> Option<PathBuf> {
    let path_components: Vec<_> = path.components().collect();
    let prefix_components: Vec<_> = prefix.components().collect();
    if path_components.len() < prefix_components.len() {
        return None;
    }
    let matches = prefix_components
        .iter()
        .zip(&path_components)
        .all(|(prefix, path)| {
            let (prefix, path) = (prefix.as_os_str(), path.as_os_str());
            if cfg!(target_os = "windows") {
                prefix
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&path.to_string_lossy())
            } else {
                prefix == path
            }
        });
    matches.then(|| path_components[prefix_components.len()..].iter().collect())
}

/// Parse a `"x,y"` window position.
fn parse_position(text: &str) -> Option<Pos2> {
    let (x, y) = text.split_once(',')?;
    let x: f32 = x.trim().parse().ok()?;
    let y: f32 = y.trim().parse().ok()?;
    (x.is_finite() && y.is_finite()).then(|| Pos2::new(x, y))
}

/// The UI scale the user asked for this frame with keyboard shortcuts, the
/// wheel or a pinch gesture, for the current viewport.
///
/// `current` seeds relative changes. Matching input is consumed so the same
/// event cannot zoom twice.
pub(crate) fn requested_zoom(ctx: &egui::Context, current: f32) -> Option<f32> {
    use egui::gui_zoom::kb_shortcuts;

    let mut requested = None;

    if ctx.input_mut(|input| input.consume_shortcut(&kb_shortcuts::ZOOM_RESET)) {
        requested = Some(1.0);
    } else {
        if ctx.input_mut(|input| input.consume_shortcut(&kb_shortcuts::ZOOM_IN))
            || ctx.input_mut(|input| input.consume_shortcut(&kb_shortcuts::ZOOM_IN_SECONDARY))
        {
            requested = Some(current + ZOOM_STEP);
        }
        if ctx.input_mut(|input| input.consume_shortcut(&kb_shortcuts::ZOOM_OUT)) {
            requested = Some(current - ZOOM_STEP);
        }
    }

    let zoom_delta = ctx.input(|input| input.zoom_delta());
    if zoom_delta != 1.0 {
        let base = requested.unwrap_or(current);
        requested = Some(base * zoom_delta);
    }

    requested
}

/// Start a native resize when the pointer presses one of the window edges.
///
/// `frameless` is true for the floating Settings window, which disables OS
/// decorations on every platform. The main window only does that outside
/// macOS, where it keeps its native decorations. `reserved` is the part of
/// the edge covered by window controls, which keep their clicks.
pub(crate) fn handle_window_resize(ctx: &egui::Context, frameless: bool, reserved: Rect) {
    if !frameless && cfg!(target_os = "macos") {
        return;
    }

    let (maximized, fullscreen) = ctx.input(|i| {
        let viewport = i.viewport();
        (
            viewport.maximized.unwrap_or(false),
            viewport.fullscreen.unwrap_or(false),
        )
    });
    if maximized || fullscreen {
        return;
    }

    let Some(pointer) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let Some((direction, cursor)) = resize_request(pointer, ctx.viewport_rect(), reserved) else {
        return;
    };

    ctx.set_cursor_icon(cursor);

    if ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary)) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

/// The resize direction and cursor for `pointer`, if it is on a window edge.
///
/// `reserved` is the area of the edge taken by window controls (buttons), so
/// pressing them does not start a resize underneath.
fn resize_request(
    pointer: Pos2,
    screen: Rect,
    reserved: Rect,
) -> Option<(ResizeDirection, CursorIcon)> {
    if reserved.contains(pointer) {
        None
    } else {
        resize_zone(pointer, screen)
    }
}

/// The area of the title bar taken by the window control buttons.
fn title_bar_controls_rect(viewport: Rect) -> Rect {
    if cfg!(target_os = "macos") {
        // macOS keeps its native traffic lights outside the content area.
        return Rect::NOTHING;
    }
    let width = 3.0 * crate::ui::title_bar::CONTROL_WIDTH;
    Rect::from_min_max(
        Pos2::new(viewport.right() - width, viewport.top()),
        viewport.right_top(),
    )
}

fn resize_zone(pos: Pos2, screen: Rect) -> Option<(ResizeDirection, CursorIcon)> {
    let left = pos.x <= screen.left() + RESIZE_EDGE;
    let right = pos.x >= screen.right() - RESIZE_EDGE;
    let top = pos.y <= screen.top() + RESIZE_EDGE;
    let bottom = pos.y >= screen.bottom() - RESIZE_EDGE;

    match (left, right, top, bottom) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe)),
        (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw)),
        (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast)),
        (true, _, _, _) => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
        (_, true, _, _) => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
        (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
        (_, _, _, true) => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Key, Modifiers, RawInput};

    fn run_zoom_event(app: &mut MyApp, event: Event) {
        let ctx = egui::Context::default();
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        let mut output = ctx.run_ui(
            RawInput {
                events: vec![event],
                ..Default::default()
            },
            |_| app.handle_zoom_input(&ctx),
        );
        output.textures_delta.clear();
    }

    fn key_event(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn keyboard_zoom_updates_settings_and_clamps() {
        let mut app = MyApp::default();
        run_zoom_event(&mut app, key_event(Key::Equals, Modifiers::COMMAND));
        assert!((app.settings.appearance.ui_scale - 1.05).abs() < f32::EPSILON);
        assert!(app.settings_dirty);

        let mut app = MyApp::default();
        app.settings.appearance.ui_scale = AppearanceSettings::MAX_UI_SCALE;
        run_zoom_event(&mut app, key_event(Key::Equals, Modifiers::COMMAND));
        assert_eq!(
            app.settings.appearance.ui_scale,
            AppearanceSettings::MAX_UI_SCALE
        );
        assert!(!app.settings_dirty);
    }

    #[test]
    fn wheel_zoom_updates_settings_and_clamps() {
        let mut app = MyApp::default();
        run_zoom_event(&mut app, Event::Zoom(1.5));
        assert!((app.settings.appearance.ui_scale - 1.5).abs() < f32::EPSILON);

        let mut app = MyApp::default();
        run_zoom_event(&mut app, Event::Zoom(10.0));
        assert_eq!(
            app.settings.appearance.ui_scale,
            AppearanceSettings::MAX_UI_SCALE
        );
    }

    #[test]
    fn parses_stored_window_position() {
        assert_eq!(parse_position("120.5,-40"), Some(Pos2::new(120.5, -40.0)));
        assert_eq!(parse_position("10, 20"), Some(Pos2::new(10.0, 20.0)));
        assert_eq!(parse_position("bad"), None);
        assert_eq!(parse_position("1,2,3"), None);
        // A corrupt position must not reach the viewport.
        assert_eq!(parse_position("NaN,10"), None);
        assert_eq!(parse_position("10,inf"), None);
    }

    #[test]
    fn parses_stored_paths_one_per_line() {
        assert_eq!(
            stored_paths("C:\\a.html\n\nC:\\b.html\n"),
            vec![PathBuf::from("C:\\a.html"), PathBuf::from("C:\\b.html")]
        );
        assert!(stored_paths("").is_empty());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn paths_compare_ignoring_case_on_windows() {
        let root = Path::new(r"C:\Users\me\Site");
        let file = Path::new(r"C:\Users\me\Site\src\index.html");

        assert_eq!(
            strip_prefix_ci(file, root),
            Some(PathBuf::from(r"src\index.html"))
        );
        // A sibling with a matching string prefix is not inside the root.
        assert_eq!(
            strip_prefix_ci(Path::new(r"C:\Users\me\Sitex\a.html"), root),
            None
        );
        // Same location, different case.
        assert!(same_path(
            Path::new(r"c:\users\ME\site\index.html"),
            Path::new(r"C:\Users\me\Site\index.html")
        ));
        assert_eq!(
            strip_prefix_ci(Path::new(r"c:\users\me\site\a.html"), root),
            Some(PathBuf::from("a.html"))
        );
    }

    #[test]
    fn window_controls_are_not_resize_handles() {
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        let reserved = Rect::from_min_max(Pos2::new(662.0, 0.0), Pos2::new(800.0, 34.0));

        // Pressing the window controls must reach the buttons, not a resize.
        assert!(resize_request(Pos2::new(790.0, 2.0), screen, reserved).is_none());
        // Just left of the controls the top edge still resizes.
        assert!(matches!(
            resize_request(Pos2::new(600.0, 2.0), screen, reserved),
            Some((ResizeDirection::North, CursorIcon::ResizeVertical))
        ));
        // Other edges are unaffected.
        assert!(resize_request(Pos2::new(2.0, 300.0), screen, reserved).is_some());
    }

    #[test]
    fn edit_events_are_injected_on_the_next_frame() {
        let ctx = egui::Context::default();
        let mut app = MyApp::default();
        app.send_edit_event(egui::Event::Copy);
        assert_eq!(app.pending_edit_events.len(), 1);

        let mut seen = false;
        let mut output = ctx.run_ui(Default::default(), |_ui| {
            app.flush_edit_events(&ctx);
            seen = ctx.input(|i| {
                i.events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Copy))
            });
        });
        output.textures_delta.clear();

        assert!(seen);
        assert!(app.pending_edit_events.is_empty());
    }
}
