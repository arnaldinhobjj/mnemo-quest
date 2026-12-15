//! Projects (PLAN.md §5.6): a folder on disk that holds everything made while learning one
//! topic — notes, 3D models, media, sources. The app lists its files in the right-hand
//! Files sidebar and opens them on click.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Name of the metadata file at the root of every project folder.
pub const PROJECT_FILE: &str = "mnemo-project.json";
/// Folders created in every new project.
pub const DEFAULT_FOLDERS: [&str; 4] = ["notes", "models", "media", "sources"];
/// Mnemo's own 3D model format: an assembly spec saved as JSON (PLAN.md §8.1).
pub const ASSEMBLY_SUFFIX: &str = ".assembly.json";
/// Deepest folder level shown in the sidebar; deeper content is not listed.
const MAX_DEPTH: usize = 8;
/// Upper bound on listed entries, so a huge folder cannot stall the UI.
const MAX_ENTRIES: usize = 5_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub name: String,
    /// Seconds since the Unix epoch.
    pub created: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub meta: ProjectMeta,
    pub root: PathBuf,
}

/// What the app can do with a file when it is opened from the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Model3d,
    Text,
    Image,
    Video,
    Audio,
    Pdf,
    Other,
}

impl FileKind {
    pub fn from_path(path: &Path) -> FileKind {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if name.ends_with(ASSEMBLY_SUFFIX) {
            return FileKind::Model3d;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        match ext.as_str() {
            "glb" | "gltf" => FileKind::Model3d,
            "md" | "txt" | "json" | "toml" | "yaml" | "yml" | "csv" | "rs" | "py" | "js" | "ts"
            | "html" | "css" | "wgsl" | "srt" | "vtt" => FileKind::Text,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => FileKind::Image,
            "mp4" | "mov" | "webm" | "m4v" => FileKind::Video,
            "mp3" | "wav" | "m4a" | "ogg" | "flac" => FileKind::Audio,
            "pdf" => FileKind::Pdf,
            _ => FileKind::Other,
        }
    }

    /// Short glyph shown before the file name in the sidebar.
    pub fn icon(self) -> &'static str {
        match self {
            FileKind::Model3d => "◆",
            FileKind::Text => "≡",
            FileKind::Image => "▣",
            FileKind::Video => "▶",
            FileKind::Audio => "♪",
            FileKind::Pdf => "▤",
            FileKind::Other => "·",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Dir { children: Vec<FileNode> },
    File { kind: FileKind, size: u64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileNode {
    pub name: String,
    pub path: PathBuf,
    pub node: Node,
}

impl FileNode {
    pub fn is_dir(&self) -> bool {
        matches!(self.node, Node::Dir { .. })
    }
}

/// Turns a user-typed project name into a safe folder name.
pub fn folder_name(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches(|c: char| c == '-' || c == ' ' || c == '.');
    if cleaned.is_empty() {
        "Untitled project".into()
    } else {
        cleaned.chars().take(80).collect()
    }
}

impl Project {
    /// Creates a new project folder under `parent`. If the name is taken, " 2", " 3"… is
    /// appended rather than touching the existing project.
    pub fn create(parent: &Path, name: &str) -> io::Result<Project> {
        let base = folder_name(name);
        std::fs::create_dir_all(parent)?;
        let mut root = parent.join(&base);
        let mut n = 2;
        while root.exists() {
            root = parent.join(format!("{base} {n}"));
            n += 1;
        }
        std::fs::create_dir(&root)?;
        for folder in DEFAULT_FOLDERS {
            std::fs::create_dir(root.join(folder))?;
        }
        let meta = ProjectMeta {
            name: name.trim().to_string(),
            created: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        };
        std::fs::write(
            root.join(PROJECT_FILE),
            serde_json::to_vec_pretty(&meta).map_err(io::Error::other)?,
        )?;
        std::fs::write(
            root.join("notes").join("README.md"),
            format!(
                "# {}\n\nThis is your project folder. Mnemo saves lesson notes, 3D models, \
                 videos and sources here. Anything you drop into this folder shows up in the \
                 Files sidebar.\n",
                meta.name
            ),
        )?;
        Ok(Project { meta, root })
    }

    /// Opens an existing folder. A folder without a project file still opens; it is named
    /// after the folder, so any directory can be browsed as a project.
    pub fn open(root: &Path) -> io::Result<Project> {
        if !root.is_dir() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "not a folder"));
        }
        let meta = std::fs::read(root.join(PROJECT_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| ProjectMeta {
                name: root
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Project")
                    .to_string(),
                created: 0,
            });
        Ok(Project {
            meta,
            root: root.to_path_buf(),
        })
    }

    /// Every project directly inside `dir` (folders holding a project file), sorted by
    /// name. A missing or unreadable `dir` gives an empty list.
    pub fn list(dir: &Path) -> Vec<Project> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut projects: Vec<Project> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join(PROJECT_FILE).is_file())
            .filter_map(|p| Project::open(&p).ok())
            .collect();
        projects.sort_by_key(|p| p.meta.name.to_lowercase());
        projects
    }

    /// The project's files: folders first, then files, each sorted by name. Hidden files
    /// and the project metadata file are left out.
    pub fn tree(&self) -> Vec<FileNode> {
        let mut budget = MAX_ENTRIES;
        list_dir(&self.root, 0, &mut budget)
    }

    /// True if `path` is inside this project (after resolving `..` and links), so files
    /// opened from the sidebar can never escape the project folder.
    pub fn contains(&self, path: &Path) -> bool {
        match (self.root.canonicalize(), path.canonicalize()) {
            (Ok(root), Ok(p)) => p.starts_with(root),
            _ => false,
        }
    }
}

fn list_dir(dir: &Path, depth: usize, budget: &mut usize) -> Vec<FileNode> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut nodes = Vec::new();
    for entry in entries.flatten() {
        if *budget == 0 {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || (depth == 0 && name == PROJECT_FILE) {
            continue;
        }
        // Do not follow symlinks: a link to `/` must not turn into a full-disk scan.
        let Ok(ft) = entry.file_type() else { continue };
        let path = entry.path();
        *budget -= 1;
        let node = if ft.is_dir() {
            Node::Dir {
                children: if depth + 1 < MAX_DEPTH {
                    list_dir(&path, depth + 1, budget)
                } else {
                    Vec::new()
                },
            }
        } else if ft.is_file() {
            Node::File {
                kind: FileKind::from_path(&path),
                size: entry.metadata().map(|m| m.len()).unwrap_or(0),
            }
        } else {
            continue;
        };
        nodes.push(FileNode { name, path, node });
    }
    nodes.sort_by(|a, b| {
        b.is_dir()
            .cmp(&a.is_dir())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    nodes
}

/// Human-readable file size for the sidebar.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mnemo-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn create_makes_folders_and_never_overwrites() {
        let parent = scratch("create");
        let a = Project::create(&parent, "How engines work").unwrap();
        let b = Project::create(&parent, "How engines work").unwrap();
        assert_ne!(a.root, b.root);
        assert!(b.root.ends_with("How engines work 2"));
        for f in DEFAULT_FOLDERS {
            assert!(a.root.join(f).is_dir());
        }
        let reopened = Project::open(&a.root).unwrap();
        assert_eq!(reopened.meta, a.meta);
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn tree_sorts_dirs_first_and_hides_internal_files() {
        let parent = scratch("tree");
        let p = Project::create(&parent, "Tree").unwrap();
        std::fs::write(p.root.join("models").join("engine.glb"), b"x").unwrap();
        std::fs::write(p.root.join(".hidden"), b"x").unwrap();
        std::fs::write(p.root.join("a.txt"), b"hello").unwrap();
        let tree = p.tree();
        let names: Vec<_> = tree.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["media", "models", "notes", "sources", "a.txt"]);
        let models = tree.iter().find(|n| n.name == "models").unwrap();
        let Node::Dir { children } = &models.node else {
            panic!("models is a dir")
        };
        assert_eq!(
            children[0].node,
            Node::File {
                kind: FileKind::Model3d,
                size: 1
            }
        );
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn names_are_sanitised_and_paths_contained() {
        assert_eq!(folder_name("../../etc/passwd"), "etc-passwd");
        assert_eq!(folder_name("   "), "Untitled project");
        let parent = scratch("contain");
        let p = Project::create(&parent, "C").unwrap();
        assert!(p.contains(&p.root.join("notes").join("README.md")));
        assert!(!p.contains(&p.root.join("..").join("..")));
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn lists_only_project_folders() {
        let parent = scratch("list");
        Project::create(&parent, "Zebra stripes").unwrap();
        Project::create(&parent, "atoms").unwrap();
        std::fs::create_dir(parent.join("not a project")).unwrap();
        let names: Vec<String> = Project::list(&parent)
            .into_iter()
            .map(|p| p.meta.name)
            .collect();
        assert_eq!(names, ["atoms", "Zebra stripes"]);
        assert!(Project::list(&parent.join("missing")).is_empty());
    }

    #[test]
    fn sizes_format() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(2048), "2.0 KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5.0 MB");
    }
}
