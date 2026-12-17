use crate::model::{NodeId, ScanTree};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// Group of identical files sharing the same byte size and SHA-256 content hash.
#[derive(Debug, Clone)]
pub struct DuplicateGroup {
    pub file_size: u64,
    pub hash_hex: String,
    pub node_ids: Vec<NodeId>,
}

impl DuplicateGroup {
    pub fn wasted_bytes(&self) -> u64 {
        if self.node_ids.len() <= 1 {
            0
        } else {
            self.file_size.saturating_mul((self.node_ids.len() - 1) as u64)
        }
    }
}

#[derive(Default)]
pub struct DuplicateProgress {
    pub total_candidates: AtomicU64,
    pub hashed_files: AtomicU64,
}

fn partial_hash(path: &Path, size: u64) -> std::io::Result<[u8; 32]> {
    const SAMPLE: usize = 4096;
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; SAMPLE];

    let n1 = file.read(&mut buf)?;
    hasher.update(&buf[..n1]);

    if size > SAMPLE as u64 {
        let tail_pos = size.saturating_sub(SAMPLE as u64);
        file.seek(SeekFrom::Start(tail_pos))?;
        let n2 = file.read(&mut buf)?;
        hasher.update(&buf[..n2]);
    }

    Ok(hasher.finalize().into())
}

fn full_hash(path: &Path, cancel: &AtomicBool) -> std::io::Result<Option<[u8; 32]>> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(Some(hasher.finalize().into()))
}

fn hex_string(bytes: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{:02x}", b);
    }
    s
}

/// Finds duplicate files in `tree` with size >= `min_size_bytes`.
/// Uses size bucketing -> partial 8KB hash -> full SHA-256 verification.
pub fn find_duplicates(
    tree: &ScanTree,
    min_size_bytes: u64,
    progress: Arc<DuplicateProgress>,
    cancel: Arc<AtomicBool>,
) -> Option<Vec<DuplicateGroup>> {
    let mut by_size: HashMap<u64, Vec<(NodeId, std::path::PathBuf)>> = HashMap::new();
    for node in &tree.nodes {
        if node.deleted || node.is_dir || node.size < min_size_bytes || node.size == 0 {
            continue;
        }
        by_size
            .entry(node.size)
            .or_default()
            .push((node.id, tree.full_path(node.id)));
    }

    let size_buckets: Vec<(u64, Vec<(NodeId, std::path::PathBuf)>)> = by_size
        .into_iter()
        .filter(|(_, items)| items.len() >= 2)
        .collect();

    let total_candidates: u64 = size_buckets.iter().map(|(_, v)| v.len() as u64).sum();
    progress
        .total_candidates
        .store(total_candidates, Ordering::Relaxed);

    // Stage 1: Partial hash in parallel
    let cancel_ref = &cancel;
    let partial_pairs: Vec<(u64, [u8; 32], NodeId, std::path::PathBuf)> = size_buckets
        .into_par_iter()
        .flat_map(|(size, items)| {
            items
                .into_par_iter()
                .filter_map(move |(nid, path)| {
                    if cancel_ref.load(Ordering::Relaxed) {
                        return None;
                    }
                    let ph = partial_hash(&path, size).ok()?;
                    Some((size, ph, nid, path))
                })
                .collect::<Vec<_>>()
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return None;
    }

    let mut by_partial: HashMap<(u64, [u8; 32]), Vec<(NodeId, std::path::PathBuf)>> =
        HashMap::new();
    for (size, ph, nid, path) in partial_pairs {
        by_partial.entry((size, ph)).or_default().push((nid, path));
    }

    let full_candidates: Vec<(u64, NodeId, std::path::PathBuf)> = by_partial
        .into_iter()
        .filter(|(_, v)| v.len() >= 2)
        .flat_map(|((size, _), v)| v.into_iter().map(move |(nid, p)| (size, nid, p)))
        .collect();

    // Stage 2: Full SHA-256 hash in parallel
    let hashed: Vec<(u64, [u8; 32], NodeId)> = full_candidates
        .into_par_iter()
        .filter_map(|(size, nid, path)| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let digest = full_hash(&path, &cancel).ok().flatten()?;
            progress.hashed_files.fetch_add(1, Ordering::Relaxed);
            Some((size, digest, nid))
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return None;
    }

    let mut by_full: HashMap<(u64, [u8; 32]), Vec<NodeId>> = HashMap::new();
    for (size, digest, nid) in hashed {
        by_full.entry((size, digest)).or_default().push(nid);
    }

    let mut groups: Vec<DuplicateGroup> = by_full
        .into_iter()
        .filter(|(_, ids)| ids.len() >= 2)
        .map(|((file_size, digest), node_ids)| DuplicateGroup {
            file_size,
            hash_hex: hex_string(&digest),
            node_ids,
        })
        .collect();

    groups.sort_unstable_by(|a, b| b.wasted_bytes().cmp(&a.wasted_bytes()));
    Some(groups)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::{scan_path, ScanProgress};
    use std::fs;
    use std::time::UNIX_EPOCH;

    #[test]
    fn test_duplicate_detection() {
        let base = std::env::temp_dir().join(format!(
            "disk_dup_test_{}",
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&base).unwrap();
        let payload = vec![42u8; 10_000];
        let other = vec![99u8; 10_000];
        fs::write(base.join("copy1.bin"), &payload).unwrap();
        fs::write(base.join("copy2.bin"), &payload).unwrap();
        fs::write(base.join("unique.bin"), &other).unwrap();

        let tree = scan_path(
            base.clone(),
            Arc::new(ScanProgress::default()),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();

        let groups = find_duplicates(
            &tree,
            1024,
            Arc::new(DuplicateProgress::default()),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();

        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].node_ids.len(), 2);
        assert_eq!(groups[0].file_size, 10_000);
        assert_eq!(groups[0].wasted_bytes(), 10_000);

        let _ = fs::remove_dir_all(&base);
    }
}
