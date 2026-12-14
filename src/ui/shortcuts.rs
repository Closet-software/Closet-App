//! Keyboard shortcuts.
//!
//! Every shortcut is declared once, in [`Shortcuts::default`], by pairing a
//! key combination with an [`AppCommand`]:
//!
//! ```ignore
//! .bind("Ctrl+N", AppCommand::NewProject)
//! ```
//!
//! The same binding drives both the keyboard dispatcher and the menu labels
//! ("Ctrl+N" is shown next to "New Project…" in the File menu), so adding a
//! shortcut here is all that is needed to make it work everywhere.
//!
//! Combinations are written `Modifier+Modifier+Key`, using egui's key names:
//! `Ctrl+N`, `Ctrl+Shift+E`, `Alt+Left`, `F1`, `Ctrl+Enter`, …
//!
//! * `Ctrl` is the platform-aware command key: Ctrl on Windows/Linux and
//!   Command on macOS (it is displayed accordingly).
//! * `Shift` and `Alt` behave as usual.
//! * The key comes last and is parsed by [`egui::Key::from_name`], so `A`,
//!   `Space`, `Left`/`ArrowLeft`, `Enter`, `F5`, … all work.
//!
//! Bindings are matched in the order they are declared and the first match
//! wins, so declare more specific combinations first (e.g. `Ctrl+Shift+S`
//! before `Ctrl+S`).

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use std::path::PathBuf;

/// Something the app can do, triggered from a menu, a button or a shortcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppCommand {
    // File
    NewFile,
    NewProject,
    OpenProject,
    /// Open a project from the recent list.
    OpenRecent(PathBuf),
    /// Forget the recent projects.
    ClearRecent,
    Save,
    SaveAs,
    CloseTab,
    // Edit (the menu drives these; the keys are handled by the focused widget)
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    // View
    ToggleProjectFiles,
    ToggleElements,
    ToggleConsole,
    ToggleFullscreen,
    CommandPalette,
    // Windows
    About,
    Settings,
    // The terminal
    RestartTerminal,
}

/// All keyboard bindings, parsed once at startup.
pub struct Shortcuts {
    bindings: Vec<Binding>,
}

struct Binding {
    shortcut: KeyboardShortcut,
    command: AppCommand,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self::new()
            // File
            // More specific combinations go first: `Ctrl+Shift+N` must be
            // tested before `Ctrl+N`, which would also match it.
            .bind("Ctrl+Shift+N", AppCommand::NewProject)
            .bind("Ctrl+N", AppCommand::NewFile)
            .bind("Ctrl+O", AppCommand::OpenProject)
            // Before `Ctrl+S`: the looser pattern would also match it.
            .bind("Ctrl+Shift+S", AppCommand::SaveAs)
            .bind("Ctrl+S", AppCommand::Save)
            .bind("Ctrl+W", AppCommand::CloseTab)
            // View
            .bind("Ctrl+B", AppCommand::ToggleProjectFiles)
            .bind("Ctrl+Shift+E", AppCommand::ToggleElements)
            .bind("Ctrl+J", AppCommand::ToggleConsole)
            .bind("F11", AppCommand::ToggleFullscreen)
            .bind("Ctrl+P", AppCommand::CommandPalette)
            // Windows
            .bind("F1", AppCommand::About)
            .bind("Ctrl+,", AppCommand::Settings)
    }
}

impl Shortcuts {
    fn new() -> Self {
        Self {
            bindings: Vec::new(),
        }
    }

    /// Bind the combination `keys` (e.g. `"Ctrl+Shift+E"`) to `command`.
    ///
    /// # Panics
    ///
    /// Panics on a malformed combination, which can only happen from a typo
    /// in this file.
    #[must_use]
    pub fn bind(mut self, keys: &str, command: AppCommand) -> Self {
        match parse(keys) {
            Some(shortcut) => self.bindings.push(Binding { shortcut, command }),
            None => panic!("invalid shortcut {keys:?}"),
        }
        self
    }

    /// Consume a matching key press from this frame, if there is one.
    ///
    /// Call this at the end of the frame so that focused text fields get the
    /// chance to handle a key first (e.g. Ctrl+W deletes a word in a text
    /// editor).
    pub fn command(&self, ctx: &egui::Context) -> Option<AppCommand> {
        ctx.input_mut(|input| {
            self.bindings.iter().find_map(|binding| {
                input
                    .consume_shortcut(&binding.shortcut)
                    .then(|| binding.command.clone())
            })
        })
    }

    /// The combination bound to `command`, formatted for the current
    /// platform (e.g. `"Ctrl + N"` or `"⌘N"`), for menu labels.
    pub fn label(&self, ctx: &egui::Context, command: AppCommand) -> Option<String> {
        self.bindings
            .iter()
            .find(|binding| binding.command == command)
            .map(|binding| format_shortcut(ctx, &binding.shortcut))
    }
}

/// Format a shortcut for menus, e.g. `"Ctrl + Shift + E"` or `"Ctrl + ,"`.
///
/// egui's own formatter prints the English key name (`"Ctrl+Comma"`); here
/// punctuation keys are shown as the character they type and the parts are
/// spaced out.
pub fn format_shortcut(ctx: &egui::Context, shortcut: &KeyboardShortcut) -> String {
    let is_mac = ctx.os().is_mac();
    if is_mac {
        // Keep egui's compact symbol notation on macOS (`⌘N`, `⇧⌘E`, …).
        return ctx.format_shortcut(shortcut);
    }

    let modifiers = shortcut.modifiers;
    let mut parts = Vec::new();
    if modifiers.ctrl || modifiers.command {
        parts.push("Ctrl".to_owned());
    }
    if modifiers.alt {
        parts.push("Alt".to_owned());
    }
    if modifiers.shift {
        parts.push("Shift".to_owned());
    }
    parts.push(shortcut.logical_key.symbol_or_name().to_owned());
    parts.join(" + ")
}

/// Parse `"Ctrl+Shift+E"` into a [`KeyboardShortcut`].
fn parse(keys: &str) -> Option<KeyboardShortcut> {
    let mut parts = keys.split('+').rev();
    let key = Key::from_name(parts.next()?.trim())?;

    let mut modifiers = Modifiers::NONE;
    for part in parts {
        modifiers = modifiers.plus(match part.trim() {
            "Ctrl" | "Cmd" | "Command" | "Mod" => Modifiers::COMMAND,
            "Shift" => Modifiers::SHIFT,
            "Alt" | "Option" => Modifiers::ALT,
            _ => return None,
        });
    }

    Some(KeyboardShortcut::new(modifiers, key))
}
