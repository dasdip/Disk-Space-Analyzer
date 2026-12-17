use crate::model::DriveInfo;
use sysinfo::{DiskKind, Disks};

/// Discovers all mounted drives/volumes on the machine and computes used/free capacities.
pub fn discover_drives() -> Vec<DriveInfo> {
    let Ok(disks) = Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let mut drives: Vec<DriveInfo> = disks
        .iter()
        .map(|disk| {
            let total = disk.total_space();
            let available = disk.available_space();
            let used = total.saturating_sub(available);
            let kind_label = match disk.kind() {
                DiskKind::SSD => "SSD".to_string(),
                DiskKind::HDD => "HDD".to_string(),
                DiskKind::Unknown(_) => {
                    if disk.is_removable() {
                        "Removable".to_string()
                    } else {
                        "Drive".to_string()
                    }
                }
            };
            DriveInfo {
                name: disk.name().to_string_lossy().to_string(),
                mount_point: disk.mount_point().to_path_buf(),
                file_system: disk.file_system().to_string_lossy().to_string(),
                kind_label,
                total_bytes: total,
                available_bytes: available,
                used_bytes: used,
            }
        })
        .collect();

    // Sort by drive letter (C:\, D:\, E:\, ...) as shown in Windows Explorer.
    drives.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));
    drives
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discover_drives_consistency() {
        let drives = discover_drives();
        for d in &drives {
            if d.total_bytes > 0 {
                assert_eq!(d.used_bytes + d.available_bytes, d.total_bytes);
            }
        }
    }

    #[test]
    fn test_discover_drives_sorted_by_drive_letter() {
        let drives = discover_drives();
        for pair in drives.windows(2) {
            assert!(
                pair[0].mount_point <= pair[1].mount_point,
                "Expected drives sorted by mount_point ascending: {:?} > {:?}",
                pair[0].mount_point,
                pair[1].mount_point
            );
        }
    }
}
