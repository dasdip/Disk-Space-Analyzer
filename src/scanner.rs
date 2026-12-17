use crate::model::{FileCategory, FsNode, NodeId, ScanTree};
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, UNIX_EPOCH};

/// Thread-safe live scan telemetry read by the UI thread at 60 FPS.
#[derive(Default)]
pub struct ScanProgress {
    pub files_scanned: AtomicU64,
    pub dirs_scanned: AtomicU64,
    pub bytes_scanned: AtomicU64,
    pub access_errors: AtomicU64,
    pub skipped_symlinks: AtomicU64,
    pub current_path: Mutex<String>,
}

impl ScanProgress {
    pub fn set_current_path(&self, path: &Path) {
        if let Ok(mut guard) = self.current_path.try_lock() {
            *guard = path.to_string_lossy().into_owned();
        }
    }

    pub fn snapshot(&self) -> (u64, u64, u64, String) {
        let files = self.files_scanned.load(Ordering::Relaxed);
        let dirs = self.dirs_scanned.load(Ordering::Relaxed);
        let bytes = self.bytes_scanned.load(Ordering::Relaxed);
        let path = self
            .current_path
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        (files, dirs, bytes, path)
    }
}

struct TempNode {
    name: String,
    is_dir: bool,
    size: u64,
    file_count: u64,
    dir_count: u64,
    modified_secs: Option<i64>,
    extension: String,
    category: FileCategory,
    access_denied: bool,
    children: Vec<TempNode>,
}

fn system_time_to_secs(t: std::io::Result<std::time::SystemTime>) -> Option<i64> {
    t.ok()
        .and_then(|st| st.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
}

#[cfg(windows)]
fn is_dir_reparse_point(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    match fs::symlink_metadata(path) {
        Ok(meta) => (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0,
        Err(_) => false,
    }
}

#[cfg(not(windows))]
fn is_dir_reparse_point(_path: &Path) -> bool {
    false
}

fn scan_dir_recursive(
    path: &Path,
    name: String,
    modified_secs: Option<i64>,
    progress: &ScanProgress,
    cancel: &AtomicBool,
    depth: usize,
) -> Option<TempNode> {
    if cancel.load(Ordering::Relaxed) {
        return None;
    }

    let dirs_so_far = progress.dirs_scanned.fetch_add(1, Ordering::Relaxed);
    if dirs_so_far % 64 == 0 {
        progress.set_current_path(path);
    }

    let entries = match fs::read_dir(path) {
        Ok(rd) => rd,
        Err(_) => {
            progress.access_errors.fetch_add(1, Ordering::Relaxed);
            return Some(TempNode {
                name,
                is_dir: true,
                size: 0,
                file_count: 0,
                dir_count: 0,
                modified_secs,
                extension: String::new(),
                category: FileCategory::Other,
                access_denied: true,
                children: Vec::new(),
            });
        }
    };

    let mut file_children: Vec<TempNode> = Vec::new();
    let mut sub_dirs: Vec<(PathBuf, String, Option<i64>)> = Vec::new();
    let mut local_files: u64 = 0;
    let mut local_bytes: u64 = 0;

    for entry_res in entries {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let entry = match entry_res {
            Ok(e) => e,
            Err(_) => {
                progress.access_errors.fetch_add(1, Ordering::Relaxed);
                continue;
            }
        };

        let ft = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => {
                progress.access_errors.fetch_add(1, Ordering::Relaxed);
                continue;
            }
        };

        if ft.is_symlink() {
            progress.skipped_symlinks.fetch_add(1, Ordering::Relaxed);
            continue;
        }

        let entry_name = entry.file_name().to_string_lossy().into_owned();
        let entry_path = entry.path();

        if ft.is_dir() {
            if is_dir_reparse_point(&entry_path) {
                progress.skipped_symlinks.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            let dir_mod = fs::metadata(&entry_path)
                .ok()
                .and_then(|m| system_time_to_secs(m.modified()));
            sub_dirs.push((entry_path, entry_name, dir_mod));
        } else if ft.is_file() {
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => {
                    progress.access_errors.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
            };
            let size = meta.len();
            let mod_secs = system_time_to_secs(meta.modified());
            let ext = Path::new(&entry_name)
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let category = FileCategory::from_extension(&ext);

            local_files = local_files.saturating_add(1);
            local_bytes = local_bytes.saturating_add(size);

            file_children.push(TempNode {
                name: entry_name,
                is_dir: false,
                size,
                file_count: 1,
                dir_count: 0,
                modified_secs: mod_secs,
                extension: ext,
                category,
                access_denied: false,
                children: Vec::new(),
            });
        }
    }

    if local_files > 0 {
        progress
            .files_scanned
            .fetch_add(local_files, Ordering::Relaxed);
        progress
            .bytes_scanned
            .fetch_add(local_bytes, Ordering::Relaxed);
    }

    let dir_children: Vec<TempNode> = if depth < 5 && sub_dirs.len() > 1 {
        sub_dirs
            .into_par_iter()
            .filter_map(|(p, n, m)| scan_dir_recursive(&p, n, m, progress, cancel, depth + 1))
            .collect()
    } else {
        sub_dirs
            .into_iter()
            .filter_map(|(p, n, m)| scan_dir_recursive(&p, n, m, progress, cancel, depth + 1))
            .collect()
    };

    if cancel.load(Ordering::Relaxed) {
        return None;
    }

    let mut children = Vec::with_capacity(file_children.len() + dir_children.len());
    children.extend(file_children);
    children.extend(dir_children);

    let mut total_size: u64 = 0;
    let mut total_files: u64 = 0;
    let mut total_dirs: u64 = 0;

    for child in &children {
        total_size = total_size.saturating_add(child.size);
        total_files = total_files.saturating_add(child.file_count);
        if child.is_dir {
            total_dirs = total_dirs.saturating_add(1 + child.dir_count);
        }
    }

    children.sort_unstable_by(|a, b| b.size.cmp(&a.size));

    Some(TempNode {
        name,
        is_dir: true,
        size: total_size,
        file_count: total_files,
        dir_count: total_dirs,
        modified_secs,
        extension: String::new(),
        category: FileCategory::Other,
        access_denied: false,
        children,
    })
}

fn flatten_temp_node(
    temp: TempNode,
    parent: Option<NodeId>,
    nodes: &mut Vec<FsNode>,
) -> NodeId {
    let id = nodes.len();
    nodes.push(FsNode {
        id,
        parent,
        name: temp.name,
        is_dir: temp.is_dir,
        size: temp.size,
        file_count: temp.file_count,
        dir_count: temp.dir_count,
        modified_secs: temp.modified_secs,
        extension: temp.extension,
        category: temp.category,
        children: Vec::with_capacity(temp.children.len()),
        deleted: false,
        access_denied: temp.access_denied,
    });

    let mut child_ids = Vec::with_capacity(temp.children.len());
    for child in temp.children {
        let cid = flatten_temp_node(child, Some(id), nodes);
        child_ids.push(cid);
    }
    nodes[id].children = child_ids;
    id
}

/// Scans `root_path` in parallel and builds a complete [`ScanTree`].
/// Returns `None` if cancelled via `cancel`.
pub fn scan_path(
    root_path: PathBuf,
    progress: Arc<ScanProgress>,
    cancel: Arc<AtomicBool>,
) -> Option<ScanTree> {
    let start = Instant::now();
    let root_name = root_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root_path.to_string_lossy().into_owned());

    let root_mod = fs::metadata(&root_path)
        .ok()
        .and_then(|m| system_time_to_secs(m.modified()));

    let temp_root = scan_dir_recursive(&root_path, root_name, root_mod, &progress, &cancel, 0)?;

    let mut nodes = Vec::new();
    let root = flatten_temp_node(temp_root, None, &mut nodes);

    let mut tree = ScanTree {
        root,
        root_path,
        nodes,
        ext_stats: Vec::new(),
        top_files: Vec::new(),
        scan_duration_ms: start.elapsed().as_millis() as u64,
        skipped_symlinks: progress.skipped_symlinks.load(Ordering::Relaxed),
        access_errors: progress.access_errors.load(Ordering::Relaxed),
    };
    tree.rebuild_analytics(250);
    Some(tree)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scan_temp_directory() {
        let base = std::env::temp_dir().join(format!(
            "disk_analyzer_test_{}",
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let sub = base.join("videos");
        fs::create_dir_all(&sub).unwrap();
        fs::write(base.join("readme.txt"), vec![b'a'; 120]).unwrap();
        fs::write(sub.join("clip.mp4"), vec![b'b'; 500]).unwrap();

        let progress = Arc::new(ScanProgress::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let tree = scan_path(base.clone(), progress, cancel).expect("scan should succeed");

        assert_eq!(tree.root_node().size, 620);
        assert_eq!(tree.root_node().file_count, 2);
        assert_eq!(tree.root_node().dir_count, 1);
        // Children sorted descending by size: "videos" (500) before "readme.txt" (120)
        assert_eq!(tree.node(tree.root_node().children[0]).name, "videos");
        assert_eq!(tree.node(tree.root_node().children[1]).name, "readme.txt");
        assert_eq!(tree.ext_stats.len(), 2);
        assert_eq!(tree.ext_stats[0].extension, ".mp4");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn test_scan_cancellation() {
        let base = std::env::temp_dir();
        let progress = Arc::new(ScanProgress::default());
        let cancel = Arc::new(AtomicBool::new(true));
        let result = scan_path(base, progress, cancel);
        assert!(result.is_none());
    }
}
