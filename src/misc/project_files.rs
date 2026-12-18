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
        Ok(Self::build(path, path.is_dir(), 0))
    }

    fn build(path: &Path, is_dir: bool, depth: usize) -> Self {
        let mut children = Vec::new();

        if is_dir
            && depth < MAX_TREE_DEPTH
            && let Ok(read_dir) = std::fs::read_dir(path)
        {
            let mut entries: Vec<_> = read_dir
                .filter_map(Result::ok)
                .filter_map(|entry| {
                    let file_type = entry.file_type().ok()?;
                    // Relative links could recurse forever; skip them for now.
                    if file_type.is_symlink() {
                        return None;
                    }
                    Some((entry, file_type.is_dir()))
                })
                .collect();
            // Cache the key: computing it per comparison would hit the disk
            // O(n log n) times.
            entries.sort_by_cached_key(|(entry, is_dir)| {
                (!*is_dir, entry.file_name().to_string_lossy().to_lowercase())
            });

            for (entry, is_dir) in entries {
                children.push(Self::build(&entry.path(), is_dir, depth + 1));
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
    /// Every file in the tree, in tree order; rebuilt with the tree.
    files: Vec<PathBuf>,
}

impl Project {
    /// Every file in the project, in tree order.
    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }

    /// Recompute the flattened file list after the tree changed.
    fn rebuild_files(&mut self) {
        self.files = collect_files(&self.tree);
    }

    /// Open an existing folder as a project.
    pub fn open(path: PathBuf) -> std::io::Result<Self> {
        if !path.is_dir() {
            return Err(error(
                std::io::ErrorKind::InvalidInput,
                format!("{} is not a folder.", path.display()),
            ));
        }

        let path = canonicalize(&path)?;
        let name = display_name(&path);
        let tree = FileEntries::from_dir(&path)?;
        let files = collect_files(&tree);

        Ok(Self {
            root: path,
            name,
            tree,
            files,
        })
    }

    /// Refresh the cached file tree from disk (used after filesystem mutations).
    pub fn refresh_tree(&mut self) -> std::io::Result<()> {
        self.tree = FileEntries::from_dir(&self.root)?;
        self.rebuild_files();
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
        if let Err(err) = std::fs::write(root.join("index.html"), starter_index(name)) {
            // Don't leave a half-created project behind.
            if let Err(cleanup) = std::fs::remove_dir_all(&root) {
                eprintln!("Could not clean up {}: {cleanup}", root.display());
            }
            return Err(err);
        }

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

/// Canonicalize `path` into a form the rest of the app can compare.
///
/// On Windows, canonical paths start with `\\?\`, which never matches the
/// paths from file dialogs or the file tree; strip it where that is safe.
fn canonicalize(path: &Path) -> std::io::Result<PathBuf> {
    let canonical = std::fs::canonicalize(path)?;
    #[cfg(target_os = "windows")]
    {
        if let Some(text) = canonical.to_str()
            && let Some(stripped) = text.strip_prefix(r"\\?\")
            && !stripped.starts_with("UNC\\")
        {
            return Ok(PathBuf::from(stripped));
        }
    }
    Ok(canonical)
}

/// Every file below `entry`, in tree order.
fn collect_files(entry: &FileEntries) -> Vec<PathBuf> {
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
    collect(entry, &mut files);
    files
}

fn error(kind: std::io::ErrorKind, message: impl Into<String>) -> std::io::Error {
    std::io::Error::new(kind, message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, is_dir: bool, children: Vec<FileEntries>) -> FileEntries {
        FileEntries {
            name: name.to_owned(),
            path: PathBuf::from(name),
            is_dir,
            children,
        }
    }

    #[test]
    fn collects_files_in_tree_order() {
        let tree = entry(
            "root",
            true,
            vec![
                entry(
                    "src",
                    true,
                    vec![
                        entry("a.html", false, Vec::new()),
                        entry("b.css", false, Vec::new()),
                    ],
                ),
                entry("index.html", false, Vec::new()),
            ],
        );
        assert_eq!(
            collect_files(&tree),
            vec![
                PathBuf::from("a.html"),
                PathBuf::from("b.css"),
                PathBuf::from("index.html")
            ]
        );
    }

    #[test]
    fn from_dir_sorts_folders_first_then_names() {
        let dir = std::env::temp_dir().join(format!("closet-file-entries-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Folder")).expect("create folder");
        std::fs::write(dir.join("b.txt"), "").expect("write b");
        std::fs::write(dir.join("A.txt"), "").expect("write A");

        let tree = FileEntries::from_dir(&dir).expect("read tree");
        let names: Vec<&str> = tree
            .children
            .iter()
            .map(|child| child.name.as_str())
            .collect();
        assert_eq!(names, ["Folder", "A.txt", "b.txt"]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_canonicalizes_the_root() {
        let dir = std::env::temp_dir().join(format!("closet-project-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create");
        std::fs::write(dir.join("index.html"), "x").expect("write");

        let project = Project::open(dir.clone()).expect("open");
        assert_eq!(project.root, canonicalize(&dir).expect("canonical"));
        assert_eq!(
            project.files(),
            [project.root.join("index.html")].as_slice()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
