use std::collections::HashMap;
use std::path::PathBuf;

/// Unique arena index for a node in [`ScanTree`].
pub type NodeId = usize;

/// Information about a mounted storage drive/volume.
#[derive(Debug, Clone)]
pub struct DriveInfo {
    pub name: String,
    pub mount_point: PathBuf,
    pub file_system: String,
    pub kind_label: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
}

impl DriveInfo {
    pub fn usage_fraction(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
        }
    }

    pub fn display_title(&self) -> String {
        let mount = self.mount_point.to_string_lossy();
        if self.name.trim().is_empty() {
            mount.to_string()
        } else {
            format!("{} ({})", mount, self.name.trim())
        }
    }
}

/// High-level category for file extension color-coding and analytics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileCategory {
    Video,
    Audio,
    Image,
    Archive,
    Executable,
    Document,
    Code,
    DiskImage,
    Other,
}

impl FileCategory {
    pub const ALL: [FileCategory; 9] = [
        FileCategory::Video,
        FileCategory::Audio,
        FileCategory::Image,
        FileCategory::Archive,
        FileCategory::Executable,
        FileCategory::Document,
        FileCategory::Code,
        FileCategory::DiskImage,
        FileCategory::Other,
    ];

    pub fn from_extension(ext: &str) -> Self {
        match ext {
            "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "mpg" | "mpeg"
            | "m2ts" | "mts" => Self::Video,
            "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => Self::Audio,
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" | "tiff" | "tif"
            | "raw" | "heic" | "psd" => Self::Image,
            "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "zst" | "cab" => Self::Archive,
            "exe" | "msi" | "dll" | "sys" | "bat" | "cmd" | "ps1" | "app" | "deb" | "rpm"
            | "apk" => Self::Executable,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "md" | "rtf"
            | "csv" | "odt" | "epub" => Self::Document,
            "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "cpp" | "h" | "hpp" | "java"
            | "go" | "cs" | "json" | "toml" | "yaml" | "yml" | "xml" | "html" | "css" | "sql"
            | "lock" | "rlib" | "pdb" => Self::Code,
            "iso" | "img" | "vhd" | "vhdx" | "vmdk" | "vdi" | "qcow2" | "bin" | "wim" => {
                Self::DiskImage
            }
            _ => Self::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Video => "Video",
            Self::Audio => "Audio",
            Self::Image => "Images",
            Self::Archive => "Archives",
            Self::Executable => "Programs & Sys",
            Self::Document => "Documents",
            Self::Code => "Code & Dev",
            Self::DiskImage => "Disk Images",
            Self::Other => "Other",
        }
    }

    /// Crisp RGB color tuple for visualizations and badges.
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Video => [225, 87, 89],       // Coral Red
            Self::Audio => [78, 121, 167],      // Steel Blue
            Self::Image => [89, 161, 79],       // Emerald Green
            Self::Archive => [242, 142, 43],    // Amber Orange
            Self::Executable => [176, 122, 161],// Plum Purple
            Self::Document => [118, 183, 178],  // Teal
            Self::Code => [237, 201, 72],       // Warm Gold
            Self::DiskImage => [255, 157, 167], // Rose
            Self::Other => [156, 117, 95],      // Warm Taupe
        }
    }
}

/// A file or directory node stored in the [`ScanTree`] arena.
#[derive(Debug, Clone)]
pub struct FsNode {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub file_count: u64,
    pub dir_count: u64,
    pub modified_secs: Option<i64>,
    pub extension: String,
    pub category: FileCategory,
    pub children: Vec<NodeId>,
    pub deleted: bool,
    pub access_denied: bool,
}

/// Aggregated statistics for a single file extension.
#[derive(Debug, Clone)]
pub struct ExtensionStat {
    pub extension: String,
    pub category: FileCategory,
    pub total_bytes: u64,
    pub file_count: u64,
}

/// Complete scanned filesystem hierarchy and pre-computed analytics.
#[derive(Debug, Clone)]
pub struct ScanTree {
    pub root: NodeId,
    pub root_path: PathBuf,
    pub nodes: Vec<FsNode>,
    pub ext_stats: Vec<ExtensionStat>,
    pub top_files: Vec<NodeId>,
    pub scan_duration_ms: u64,
    pub skipped_symlinks: u64,
    pub access_errors: u64,
}

impl ScanTree {
    pub fn node(&self, id: NodeId) -> &FsNode {
        &self.nodes[id]
    }

    pub fn root_node(&self) -> &FsNode {
        &self.nodes[self.root]
    }

    /// Reconstructs the full filesystem path for any node in the tree.
    pub fn full_path(&self, id: NodeId) -> PathBuf {
        let mut segments = Vec::new();
        let mut cur = Some(id);
        while let Some(nid) = cur {
            let node = &self.nodes[nid];
            if node.parent.is_none() {
                break;
            }
            segments.push(node.name.as_str());
            cur = node.parent;
        }
        let mut path = self.root_path.clone();
        for seg in segments.into_iter().rev() {
            path.push(seg);
        }
        path
    }

    /// Returns the chain of ancestor node IDs from root down to `id` (inclusive).
    pub fn ancestors(&self, id: NodeId) -> Vec<NodeId> {
        let mut chain = Vec::new();
        let mut cur = Some(id);
        while let Some(nid) = cur {
            chain.push(nid);
            cur = self.nodes[nid].parent;
        }
        chain.reverse();
        chain
    }

    /// Recomputes `ext_stats` and `top_files` (up to `max_top`) across all active nodes.
    pub fn rebuild_analytics(&mut self, max_top: usize) {
        let mut ext_map: HashMap<String, (FileCategory, u64, u64)> = HashMap::new();
        let mut files: Vec<(u64, NodeId)> = Vec::new();

        for node in &self.nodes {
            if node.deleted || node.is_dir {
                continue;
            }
            let key = if node.extension.is_empty() {
                "(no extension)".to_string()
            } else {
                format!(".{}", node.extension)
            };
            let entry = ext_map
                .entry(key)
                .or_insert((node.category, 0, 0));
            entry.1 = entry.1.saturating_add(node.size);
            entry.2 = entry.2.saturating_add(1);
            files.push((node.size, node.id));
        }

        let mut ext_stats: Vec<ExtensionStat> = ext_map
            .into_iter()
            .map(|(extension, (category, total_bytes, file_count))| ExtensionStat {
                extension,
                category,
                total_bytes,
                file_count,
            })
            .collect();
        ext_stats.sort_unstable_by(|a, b| b.total_bytes.cmp(&a.total_bytes));
        self.ext_stats = ext_stats;

        files.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        files.truncate(max_top);
        self.top_files = files.into_iter().map(|(_, id)| id).collect();
    }

    /// Marks `id` (and all descendants if it is a folder) as deleted and subtracts
    /// its totals from every ancestor up to root.
    pub fn mark_deleted(&mut self, id: NodeId) {
        if id == self.root || self.nodes[id].deleted {
            return;
        }
        let delta_size = self.nodes[id].size;
        let delta_files = self.nodes[id].file_count;
        let delta_dirs = if self.nodes[id].is_dir {
            self.nodes[id].dir_count.saturating_add(1)
        } else {
            0
        };

        // Mark subtree deleted iteratively.
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            if self.nodes[cur].deleted {
                continue;
            }
            self.nodes[cur].deleted = true;
            for &child in &self.nodes[cur].children {
                stack.push(child);
            }
        }

        // Subtract from ancestors.
        let mut anc = self.nodes[id].parent;
        while let Some(pid) = anc {
            let p = &mut self.nodes[pid];
            p.size = p.size.saturating_sub(delta_size);
            p.file_count = p.file_count.saturating_sub(delta_files);
            p.dir_count = p.dir_count.saturating_sub(delta_dirs);
            anc = p.parent;
        }

        // Re-sort parent's active children by size descending.
        if let Some(pid) = self.nodes[id].parent {
            let mut children = std::mem::take(&mut self.nodes[pid].children);
            children.retain(|&cid| !self.nodes[cid].deleted);
            children.sort_unstable_by(|&a, &b| self.nodes[b].size.cmp(&self.nodes[a].size));
            self.nodes[pid].children = children;
        }

        self.rebuild_analytics(250);
    }
}

/// Formats a byte count into a human-readable IEC/binary-friendly string (e.g. `14.25 GB`).
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{} B", bytes);
    }
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if val >= 100.0 {
        format!("{:.1} {}", val, UNITS[idx])
    } else if val >= 10.0 {
        format!("{:.2} {}", val, UNITS[idx])
    } else {
        format!("{:.2} {}", val, UNITS[idx])
    }
}

/// Formats an integer with thousand separators (e.g. `1,234,567`).
pub fn format_count(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.00 KB");
        assert_eq!(format_bytes(1024 * 1024 * 15), "15.00 MB");
    }

    #[test]
    fn test_format_count() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1000), "1,000");
        assert_eq!(format_count(1_234_567), "1,234,567");
    }

    #[test]
    fn test_mark_deleted_updates_ancestors() {
        let mut tree = ScanTree {
            root: 0,
            root_path: PathBuf::from("C:\\Test"),
            nodes: vec![
                FsNode {
                    id: 0,
                    parent: None,
                    name: "Test".into(),
                    is_dir: true,
                    size: 300,
                    file_count: 2,
                    dir_count: 1,
                    modified_secs: None,
                    extension: String::new(),
                    category: FileCategory::Other,
                    children: vec![1, 2],
                    deleted: false,
                    access_denied: false,
                },
                FsNode {
                    id: 1,
                    parent: Some(0),
                    name: "sub".into(),
                    is_dir: true,
                    size: 200,
                    file_count: 1,
                    dir_count: 0,
                    modified_secs: None,
                    extension: String::new(),
                    category: FileCategory::Other,
                    children: vec![3],
                    deleted: false,
                    access_denied: false,
                },
                FsNode {
                    id: 2,
                    parent: Some(0),
                    name: "a.txt".into(),
                    is_dir: false,
                    size: 100,
                    file_count: 1,
                    dir_count: 0,
                    modified_secs: None,
                    extension: "txt".into(),
                    category: FileCategory::Document,
                    children: vec![],
                    deleted: false,
                    access_denied: false,
                },
                FsNode {
                    id: 3,
                    parent: Some(1),
                    name: "b.mp4".into(),
                    is_dir: false,
                    size: 200,
                    file_count: 1,
                    dir_count: 0,
                    modified_secs: None,
                    extension: "mp4".into(),
                    category: FileCategory::Video,
                    children: vec![],
                    deleted: false,
                    access_denied: false,
                },
            ],
            ext_stats: vec![],
            top_files: vec![],
            scan_duration_ms: 1,
            skipped_symlinks: 0,
            access_errors: 0,
        };
        tree.rebuild_analytics(10);
        assert_eq!(tree.top_files, vec![3, 2]);

        tree.mark_deleted(1);
        assert!(tree.node(1).deleted);
        assert!(tree.node(3).deleted);
        assert_eq!(tree.root_node().size, 100);
        assert_eq!(tree.root_node().file_count, 1);
        assert_eq!(tree.root_node().dir_count, 0);
        assert_eq!(tree.top_files, vec![2]);
    }
}
