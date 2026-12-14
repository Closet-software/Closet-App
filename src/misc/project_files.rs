//! The in-memory project model: a folder on disk plus its file tree.

use std::path::{Path, PathBuf};

/// How deep the tree is allowed to recurse.
///
/// Guards against pathological directory structures (and symlink tricks) when
/// a very large folder is opened.
const MAX_TREE_DEPTH: usize = 16;

/// A single file or folder in a project's tree.
pub struct FileEntries {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub children: Vec<FileEntries>,
}

impl FileEntries {
    /// Build a tree for `path`, silently skipping entries that can't be read.
    pub fn from_dir(path: &Path) -> std::io::Result<Self> {
        Ok(Self::build(path, 0))
    }

    fn build(path: &Path, depth: usize) -> Self {
        let is_dir = path.is_dir();
        let mut children = Vec::new();

        if is_dir
            && depth < MAX_TREE_DEPTH
            && let Ok(read_dir) = std::fs::read_dir(path)
        {
            let mut entries: Vec<_> = read_dir.filter_map(Result::ok).collect();
            entries.sort_by_key(|entry| {
                let path = entry.path();
                (
                    !path.is_dir(),
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase(),
                )
            });

            for entry in entries {
                // Relative links could recurse forever; skip them for now.
                if entry
                    .file_type()
                    .map(|kind| kind.is_symlink())
                    .unwrap_or(true)
                {
                    continue;
                }
                children.push(Self::build(&entry.path(), depth + 1));
            }
        }

        Self {
            name: display_name(path),
            path: path.to_path_buf(),
            is_dir,
            children,
        }
    }
}

/// An opened project/website.
pub struct Project {
    /// Canonical path of the project's root folder.
    pub root: PathBuf,
    /// Human-readable project name (the root folder name).
    pub name: String,
    /// The project's file tree, rooted at `root`.
    pub tree: FileEntries,
}

impl Project {
    /// Every file in the project, in tree order.
    pub fn files(&self) -> Vec<PathBuf> {
        fn collect(entry: &FileEntries, files: &mut Vec<PathBuf>) {
            if entry.is_dir {
                for child in &entry.children {
                    collect(child, files);
                }
            } else {
                files.push(entry.path.clone());
            }
        }

        let mut files = Vec::new();
        collect(&self.tree, &mut files);
        files
    }

    /// Open an existing folder as a project.
    pub fn open(path: PathBuf) -> std::io::Result<Self> {
        if !path.is_dir() {
            return Err(error(
                std::io::ErrorKind::InvalidInput,
                format!("{} is not a folder.", path.display()),
            ));
        }

        let name = display_name(&path);
        let tree = FileEntries::from_dir(&path)?;

        Ok(Self {
            root: path,
            name,
            tree,
        })
    }

    /// Refresh the cached file tree from disk (used after filesystem mutations).
    pub fn refresh_tree(&mut self) -> std::io::Result<()> {
        self.tree = FileEntries::from_dir(&self.root)?;
        Ok(())
    }

    /// Create a new project folder named `name` inside `parent`.
    ///
    /// The folder is populated with a small starter `index.html`, then opened.
    pub fn create(parent: &Path, name: &str) -> std::io::Result<Self> {
        let name = name.trim();
        validate_name(name)?;

        let root = parent.join(name);
        if root.exists() {
            return Err(error(
                std::io::ErrorKind::AlreadyExists,
                format!("A folder named \"{name}\" already exists there."),
            ));
        }

        std::fs::create_dir(&root)?;
        std::fs::write(root.join("index.html"), starter_index(name))?;

        Self::open(root)
    }
}

fn validate_name(name: &str) -> std::io::Result<()> {
    const INVALID: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

    if name.is_empty() {
        return Err(error(
            std::io::ErrorKind::InvalidInput,
            "Enter a project name.",
        ));
    }
    if name == "." || name == ".." {
        return Err(error(
            std::io::ErrorKind::InvalidInput,
            "Choose a different project name.",
        ));
    }
    if name.chars().any(|c| c.is_control() || INVALID.contains(&c)) {
        return Err(error(
            std::io::ErrorKind::InvalidInput,
            "Project names can't contain \\ / : * ? \" < > |",
        ));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err(error(
            std::io::ErrorKind::InvalidInput,
            "Project names can't end with a dot or a space.",
        ));
    }

    Ok(())
}

fn starter_index(name: &str) -> String {
    let title = name.replace('&', "&amp;");
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\">\n  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n  <title>{title}</title>\n</head>\n<body>\n  <h1>{title}</h1>\n  <p>This site was created with Closet.</p>\n</body>\n</html>\n"
    )
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

fn error(kind: std::io::ErrorKind, message: impl Into<String>) -> std::io::Error {
    std::io::Error::new(kind, message.into())
}
