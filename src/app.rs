use crate::misc::html_elements::{self, Element as HtmlElement};
use crate::misc::project_files::Project;
use crate::settings::Settings as AppSettings;
use crate::ui::command_palette::{CommandPalette, PaletteAction};
use crate::ui::editor::Editor;
use crate::ui::file_dialog::{FileDialog, FileDialogResult};
use crate::ui::new_project::NewProjectDialog;
use crate::ui::panels::{FileTreeAction, Panels};
use crate::ui::shortcuts::{AppCommand, Shortcuts};
use crate::ui::theme;
use crate::ui::title_bar::TitleBar;
use crate::ui::windows::{About, Settings};
use eframe::egui::{self, CursorIcon, PointerButton, Pos2, Rect, ResizeDirection, ViewportCommand};
use egui_term::{BackendSettings, PtyEvent, TerminalBackend};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

const RESIZE_EDGE: f32 = 5.0;

// Storage keys for the state kept between runs.
const KEY_PROJECT: &str = "project_root";
const KEY_PANEL_PROJECT_FILES: &str = "panel_project_files";
const KEY_PANEL_ELEMENTS: &str = "panel_elements";
const KEY_PANEL_CONSOLE: &str = "panel_console";
const KEY_RECENT_PROJECTS: &str = "recent_projects";

/// How many recent projects are remembered.
const MAX_RECENT_PROJECTS: usize = 10;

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

/// The terminal running in the command panel.
struct TerminalState {
    backend: TerminalBackend,
    events: Receiver<(u64, PtyEvent)>,
}

impl TerminalState {
    /// Start a shell in `working_directory`.
    fn spawn(ctx: &egui::Context, working_directory: Option<PathBuf>) -> Option<Self> {
        let (sender, events) = mpsc::channel();

        // PowerShell gives Windows the familiar `ls`, `clear`, `cat`, … aliases.
        #[cfg(target_os = "windows")]
        let (shell, args) = ("powershell.exe".to_owned(), vec!["-NoLogo".to_owned()]);
        #[cfg(not(target_os = "windows"))]
        let (shell, args) = (
            std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_owned()),
            Vec::new(),
        );

        let backend = TerminalBackend::new(
            0,
            ctx.clone(),
            sender,
            BackendSettings {
                shell,
                args,
                working_directory,
            },
        )
        .ok()?;

        Some(Self { backend, events })
    }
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
    command_palette: CommandPalette,
    /// The terminal running in the command panel, spawned on first use.
    terminal: Option<TerminalState>,
    /// The "Unsaved changes" quit dialog is showing.
    confirm_quit: bool,
    /// The user chose to quit despite unsaved changes.
    quit_confirmed: bool,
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
        storage.set_string(KEY_PANEL_CONSOLE, self.panels.console.to_string());
        // Don't lose a settings change if the app closes before the debounce.
        if self.settings_dirty {
            let _ = self.settings.save();
        }
        let recent: Vec<String> = self
            .recent_projects
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        storage.set_string(KEY_RECENT_PROJECTS, recent.join("\n"));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // The window is frameless outside of macOS, so we provide our own
        // resize borders along the inside edge of the window.
        handle_window_resize(ui.ctx());
        self.handle_quit_request(ui.ctx());

        // Apply the saved UI scale once the egui memory (which also stores a
        // zoom factor) has been restored. Afterwards Ctrl+scroll zoom is free
        // to change it again.
        if !self.zoom_applied {
            self.zoom_applied = true;
            ui.ctx().set_zoom_factor(self.settings.appearance.ui_scale);
        }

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

        // The terminal lives in the command panel; start it on first use.
        self.poll_terminal();
        if self.panels.console {
            self.ensure_terminal(ui.ctx());
        }
        self.refresh_elements();

        let action = self.panels.show(
            ui,
            self.project.as_ref(),
            self.editor.active_path(),
            self.clipboard.as_ref().map(|clipboard| &clipboard.path),
            self.terminal.as_mut().map(|terminal| &mut terminal.backend),
            self.settings.terminal.font_size,
            self.elements.tree.as_ref(),
        );
        if let Some(action) = action {
            self.run_file_action(ui.ctx(), action);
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
                self.editor.open(index);
            }
        }

        if let Some(result) = self.file_dialog.show(ui.ctx()) {
            self.run_file_dialog_result(result);
        }

        self.windows.about.show(ui);
        if self.windows.settings.show(ui, &mut self.settings) {
            self.settings_dirty = true;
            self.settings_changed_at = Some(ui.input(|i| i.time));
            // Don't zoom mid-drag: the slider would move under the pointer and
            // change the value again, over and over.
            self.pending_zoom = Some(self.settings.appearance.ui_scale);
        }
        if let Some(zoom) = self.pending_zoom
            && !ui.input(|i| i.pointer.any_down())
        {
            self.pending_zoom = None;
            ui.ctx().set_zoom_factor(zoom);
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
        let files = self
            .project
            .as_ref()
            .map(Project::files)
            .unwrap_or_default();
        let root = self.project.as_ref().map(|project| project.root.clone());
        if let Some(action) =
            self.command_palette
                .show(ui.ctx(), &files, root.as_deref(), &self.shortcuts)
        {
            match action {
                PaletteAction::OpenFile(path) => self.editor.open(path),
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
        flag(KEY_PANEL_CONSOLE, &mut app.panels.console);

        if let Some(recent) = storage.get_string(KEY_RECENT_PROJECTS) {
            app.recent_projects = recent
                .lines()
                .filter(|line| !line.is_empty())
                .map(PathBuf::from)
                .collect();
            app.recent_projects.truncate(MAX_RECENT_PROJECTS);
        }

        app
    }

    /// Start the terminal if it isn't running yet.
    fn ensure_terminal(&mut self, ctx: &egui::Context) {
        if self.terminal.is_some() {
            return;
        }
        let working_directory = self
            .project
            .as_ref()
            .map(|project| project.root.clone())
            .or_else(|| std::env::current_dir().ok());
        self.terminal = TerminalState::spawn(ctx, working_directory);
    }

    /// Drain terminal events; drop the terminal once the shell has exited
    /// (the next command-panel view starts a fresh one).
    fn poll_terminal(&mut self) {
        let mut exited = false;
        if let Some(terminal) = &mut self.terminal {
            while let Ok((_, event)) = terminal.events.try_recv() {
                if matches!(event, PtyEvent::Exit) {
                    exited = true;
                }
            }
        }
        if exited {
            self.terminal = None;
        }
    }

    /// Re-parse the active tab's HTML when it changed.
    fn refresh_elements(&mut self) {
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
                ui.horizontal(|ui| {
                    if ui.button("Quit Without Saving").clicked() {
                        quit = true;
                    }
                    if ui.button("Cancel").clicked() {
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
            AppCommand::Undo => self.send_edit_event(
                ctx,
                egui::Event::Key {
                    key: egui::Key::Z,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                },
            ),
            AppCommand::Redo => self.send_edit_event(
                ctx,
                egui::Event::Key {
                    key: egui::Key::Y,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                },
            ),
            AppCommand::Cut => self.send_edit_event(ctx, egui::Event::Cut),
            AppCommand::Copy => self.send_edit_event(ctx, egui::Event::Copy),
            AppCommand::Paste => {
                if let Ok(mut clipboard) = arboard::Clipboard::new()
                    && let Ok(text) = clipboard.get_text()
                {
                    self.send_edit_event(ctx, egui::Event::Paste(text));
                }
            }
            AppCommand::ToggleProjectFiles => {
                self.panels.project_files = !self.panels.project_files
            }
            AppCommand::ToggleElements => self.panels.elements = !self.panels.elements,
            AppCommand::ToggleConsole => self.panels.console = !self.panels.console,
            AppCommand::ToggleFullscreen => {
                let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
            }
            AppCommand::CommandPalette => self.command_palette.toggle(),
            AppCommand::About => self.windows.about.is_open = true,
            AppCommand::Settings => self.windows.settings.is_open = true,
            AppCommand::RestartTerminal => self.terminal = None,
        }
    }

    /// Inject an input event for the focused widget (text editor or terminal).
    fn send_edit_event(&self, ctx: &egui::Context, event: egui::Event) {
        ctx.input_mut(|input| input.events.push(event));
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
        // The shell is restarted in the project folder on the next frame:
        // typing `Set-Location` into the running shell leaves the command
        // visible in the terminal, and erasing it reliably isn't possible
        // (PSReadLine/ConPTY redraw the line). A fresh prompt is cleaner.
        if self.terminal.is_some() {
            self.terminal = None;
        }
        // Remember it for the File → Open Recent list.
        self.recent_projects.retain(|path| path != &project.root);
        self.recent_projects.insert(0, project.root.clone());
        self.recent_projects.truncate(MAX_RECENT_PROJECTS);
        self.project = Some(project);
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
                if ui.button("OK").clicked() {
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
            FileTreeAction::OpenFile(path) => self.editor.open(path),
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
                    path.strip_prefix(&project.root)
                        .map(|path| path.display().to_string())
                        .unwrap_or_else(|_| path.display().to_string())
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
                    if let Some(project) = self.project.as_mut() {
                        let _ = project.refresh_tree();
                    }
                    self.editor.open(path);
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
                    if let Some(project) = self.project.as_mut() {
                        let _ = project.refresh_tree();
                    }
                }
            }
            FileDialogResult::Rename { from, to } => {
                let result = if to != from && to.exists() {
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
                    if let Some(project) = self.project.as_mut() {
                        let _ = project.refresh_tree();
                    }
                    self.editor.rename_path(&from, &to);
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
                    if let Some(project) = self.project.as_mut() {
                        let _ = project.refresh_tree();
                    }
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
                    self.clipboard = None;
                }
                if let Some(project) = self.project.as_mut() {
                    let _ = project.refresh_tree();
                }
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
        {
            if path.is_dir() {
                let _ = std::process::Command::new("explorer").arg(path).spawn();
            } else {
                let _ = std::process::Command::new("explorer")
                    .arg(format!("/select,{}", path.display()))
                    .spawn();
            }
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open")
                .arg("-R")
                .arg(path)
                .spawn();
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            let _ = std::process::Command::new("xdg-open").arg(path).spawn();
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
            .is_some_and(|project| target.starts_with(&project.root));

        match self.editor.save_as(&target) {
            None => {}
            Some(Err(message)) => {
                self.notice = Some(Notice {
                    title: "Could not save file".to_owned(),
                    message,
                });
            }
            Some(Ok(())) if inside_project => self.refresh_project_tree(),
            Some(Ok(())) => {}
        }
    }

    fn refresh_project_tree(&mut self) {
        if let Some(project) = self.project.as_mut() {
            let _ = project.refresh_tree();
        }
    }
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to)?;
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

/// Start a native resize when the pointer presses one of the window edges.
fn handle_window_resize(ctx: &egui::Context) {
    // macOS keeps its native decorated window (and traffic lights).
    if cfg!(target_os = "macos") {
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
    let Some((direction, cursor)) = resize_zone(pointer, ctx.viewport_rect()) else {
        return;
    };

    ctx.set_cursor_icon(cursor);

    if ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary)) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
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
