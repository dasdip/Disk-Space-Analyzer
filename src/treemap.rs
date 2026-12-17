use crate::model::{FileCategory, NodeId, ScanTree};
use eframe::egui;
use std::f32::consts::TAU;

/// A positioned rectangle produced by the squarified treemap layout.
#[derive(Debug, Clone)]
pub struct TreemapRect {
    pub node_id: NodeId,
    pub rect: egui::Rect,
    pub color: egui::Color32,
    pub depth: u8,
    pub is_dir: bool,
}

/// A positioned ring segment produced by the sunburst layout.
#[derive(Debug, Clone)]
pub struct SunburstArc {
    pub node_id: NodeId,
    pub depth: usize,
    pub start_angle: f32,
    pub end_angle: f32,
    pub color: egui::Color32,
}

fn dominant_category(tree: &ScanTree, node_id: NodeId) -> FileCategory {
    let node = tree.node(node_id);
    if !node.is_dir {
        return node.category;
    }
    // Find largest direct child's category iteratively (fast heuristic for folder hue)
    let mut cur = node_id;
    for _ in 0..4 {
        let n = tree.node(cur);
        if !n.is_dir {
            return n.category;
        }
        if let Some(&first_child) = n.children.iter().find(|&&cid| !tree.node(cid).deleted) {
            cur = first_child;
        } else {
            break;
        }
    }
    tree.node(cur).category
}

pub fn category_color(cat: FileCategory, is_dir: bool, depth: u8) -> egui::Color32 {
    let [r, g, b] = cat.rgb();
    if is_dir {
        // Slightly muted deeper shade for directory containers
        let factor = if depth == 0 { 0.65 } else { 0.78 };
        egui::Color32::from_rgb(
            (r as f32 * factor) as u8,
            (g as f32 * factor) as u8,
            (b as f32 * factor) as u8,
        )
    } else {
        egui::Color32::from_rgb(r, g, b)
    }
}

/// Computes a squarified treemap layout up to 2 levels deep inside `bounds`.
pub fn layout_treemap(tree: &ScanTree, root_id: NodeId, bounds: egui::Rect) -> Vec<TreemapRect> {
    let mut out = Vec::new();
    let root = tree.node(root_id);
    if root.size == 0 || bounds.width() < 4.0 || bounds.height() < 4.0 {
        return out;
    }

    let top_items: Vec<(NodeId, u64)> = root
        .children
        .iter()
        .copied()
        .filter(|&cid| {
            let c = tree.node(cid);
            !c.deleted && c.size > 0
        })
        .take(150)
        .map(|cid| (cid, tree.node(cid).size))
        .collect();

    let level1 = squarify(&top_items, bounds);
    for (nid, rect) in level1 {
        let node = tree.node(nid);
        let cat = dominant_category(tree, nid);
        out.push(TreemapRect {
            node_id: nid,
            rect,
            color: category_color(cat, node.is_dir, 0),
            depth: 0,
            is_dir: node.is_dir,
        });

        // Subdivide large directories (level 2) for rich structural visibility
        if node.is_dir && rect.width() > 38.0 && rect.height() > 38.0 {
            let header_pad = 16.0_f32.min(rect.height() * 0.28);
            let inner = egui::Rect::from_min_max(
                egui::pos2(rect.min.x + 2.0, rect.min.y + header_pad),
                egui::pos2(rect.max.x - 2.0, rect.max.y - 2.0),
            );
            if inner.width() > 16.0 && inner.height() > 16.0 {
                let sub_items: Vec<(NodeId, u64)> = node
                    .children
                    .iter()
                    .copied()
                    .filter(|&cid| {
                        let c = tree.node(cid);
                        !c.deleted && c.size > 0
                    })
                    .take(40)
                    .map(|cid| (cid, tree.node(cid).size))
                    .collect();
                for (sub_id, sub_rect) in squarify(&sub_items, inner) {
                    if sub_rect.width() >= 3.0 && sub_rect.height() >= 3.0 {
                        let sub_node = tree.node(sub_id);
                        let sub_cat = dominant_category(tree, sub_id);
                        out.push(TreemapRect {
                            node_id: sub_id,
                            rect: sub_rect,
                            color: category_color(sub_cat, sub_node.is_dir, 1),
                            depth: 1,
                            is_dir: sub_node.is_dir,
                        });
                    }
                }
            }
        }
    }

    out
}

/// Squarified treemap partitioning (Bruls, Huizing, van Wijk).
fn squarify(items: &[(NodeId, u64)], rect: egui::Rect) -> Vec<(NodeId, egui::Rect)> {
    let total_weight: u64 = items.iter().map(|(_, w)| *w).sum();
    if total_weight == 0 || items.is_empty() || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Vec::new();
    }

    let total_area = (rect.width() as f64) * (rect.height() as f64);
    let normalized: Vec<(NodeId, f64)> = items
        .iter()
        .map(|&(id, w)| (id, (w as f64 / total_weight as f64) * total_area))
        .filter(|(_, area)| *area > 0.5)
        .collect();

    let mut result = Vec::with_capacity(normalized.len());
    let mut remaining = rect;
    let mut idx = 0;

    while idx < normalized.len() && remaining.width() > 0.5 && remaining.height() > 0.5 {
        let short_side = remaining.width().min(remaining.height()) as f64;
        let mut row: Vec<(NodeId, f64)> = Vec::new();
        let mut row_sum = 0.0;
        let mut best_worst = f64::INFINITY;

        while idx < normalized.len() {
            let candidate = normalized[idx];
            row.push(candidate);
            row_sum += candidate.1;
            let new_worst = worst_aspect_ratio(&row, row_sum, short_side);
            if new_worst <= best_worst {
                best_worst = new_worst;
                idx += 1;
            } else {
                row.pop();
                row_sum -= candidate.1;
                break;
            }
        }

        if row.is_empty() {
            // Fallback single item
            let item = normalized[idx];
            row.push(item);
            row_sum = item.1;
            idx += 1;
        }

        remaining = layout_row(&row, row_sum, remaining, &mut result);
    }

    result
}

fn worst_aspect_ratio(row: &[(NodeId, f64)], row_sum: f64, short_side: f64) -> f64 {
    if row.is_empty() || row_sum <= 0.0 || short_side <= 0.0 {
        return f64::INFINITY;
    }
    let s2 = short_side * short_side;
    let sum2 = row_sum * row_sum;
    let mut worst = 0.0_f64;
    for &(_, area) in row {
        if area <= 0.0 {
            continue;
        }
        let r1 = (s2 * area) / sum2;
        let r2 = sum2 / (s2 * area);
        worst = worst.max(r1.max(r2));
    }
    worst
}

fn layout_row(
    row: &[(NodeId, f64)],
    row_sum: f64,
    bounds: egui::Rect,
    out: &mut Vec<(NodeId, egui::Rect)>,
) -> egui::Rect {
    let horizontal = bounds.width() >= bounds.height();
    if horizontal {
        let row_width = ((row_sum / bounds.height() as f64) as f32).min(bounds.width());
        let mut y = bounds.min.y;
        for &(id, area) in row {
            let h = if row_sum > 0.0 {
                ((area / row_sum) as f32) * bounds.height()
            } else {
                0.0
            };
            let rect = egui::Rect::from_min_max(
                egui::pos2(bounds.min.x, y),
                egui::pos2(bounds.min.x + row_width, (y + h).min(bounds.max.y)),
            );
            out.push((id, rect));
            y += h;
        }
        egui::Rect::from_min_max(
            egui::pos2(bounds.min.x + row_width, bounds.min.y),
            bounds.max,
        )
    } else {
        let row_height = ((row_sum / bounds.width() as f64) as f32).min(bounds.height());
        let mut x = bounds.min.x;
        for &(id, area) in row {
            let w = if row_sum > 0.0 {
                ((area / row_sum) as f32) * bounds.width()
            } else {
                0.0
            };
            let rect = egui::Rect::from_min_max(
                egui::pos2(x, bounds.min.y),
                egui::pos2((x + w).min(bounds.max.x), bounds.min.y + row_height),
            );
            out.push((id, rect));
            x += w;
        }
        egui::Rect::from_min_max(
            egui::pos2(bounds.min.x, bounds.min.y + row_height),
            bounds.max,
        )
    }
}

/// Computes concentric ring arcs for a Sunburst chart up to `max_depth` rings.
pub fn layout_sunburst(tree: &ScanTree, root_id: NodeId, max_depth: usize) -> Vec<SunburstArc> {
    let mut arcs = Vec::new();
    let root = tree.node(root_id);
    if root.size == 0 || max_depth == 0 {
        return arcs;
    }

    build_sunburst_level(tree, root_id, 0, max_depth, -TAU * 0.25, TAU * 0.75, &mut arcs);
    arcs
}

fn build_sunburst_level(
    tree: &ScanTree,
    parent_id: NodeId,
    depth: usize,
    max_depth: usize,
    start_angle: f32,
    end_angle: f32,
    out: &mut Vec<SunburstArc>,
) {
    if depth >= max_depth {
        return;
    }
    let parent = tree.node(parent_id);
    let span = end_angle - start_angle;
    if parent.size == 0 || span < 0.012 {
        return;
    }

    let mut cur_angle = start_angle;
    for &cid in &parent.children {
        let child = tree.node(cid);
        if child.deleted || child.size == 0 {
            continue;
        }
        let frac = child.size as f64 / parent.size as f64;
        let child_span = (frac as f32) * span;
        if child_span < 0.008 {
            continue;
        }
        let c_end = cur_angle + child_span;
        let cat = dominant_category(tree, cid);
        out.push(SunburstArc {
            node_id: cid,
            depth,
            start_angle: cur_angle,
            end_angle: c_end,
            color: category_color(cat, child.is_dir, depth.min(1) as u8),
        });
        if child.is_dir {
            build_sunburst_level(tree, cid, depth + 1, max_depth, cur_angle, c_end, out);
        }
        cur_angle = c_end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FsNode;
    use std::path::PathBuf;

    #[test]
    fn test_squarify_covers_bounds() {
        let items = vec![(1, 600), (2, 300), (3, 100)];
        let bounds = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 200.0));
        let rects = squarify(&items, bounds);
        assert_eq!(rects.len(), 3);
        let area_sum: f32 = rects.iter().map(|(_, r)| r.width() * r.height()).sum();
        assert!((area_sum - 80_000.0).abs() < 5.0);
    }

    #[test]
    fn test_sunburst_angles() {
        let tree = ScanTree {
            root: 0,
            root_path: PathBuf::from("C:\\"),
            nodes: vec![
                FsNode {
                    id: 0,
                    parent: None,
                    name: "C:\\".into(),
                    is_dir: true,
                    size: 100,
                    file_count: 2,
                    dir_count: 0,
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
                    name: "a.mp4".into(),
                    is_dir: false,
                    size: 75,
                    file_count: 1,
                    dir_count: 0,
                    modified_secs: None,
                    extension: "mp4".into(),
                    category: FileCategory::Video,
                    children: vec![],
                    deleted: false,
                    access_denied: false,
                },
                FsNode {
                    id: 2,
                    parent: Some(0),
                    name: "b.zip".into(),
                    is_dir: false,
                    size: 25,
                    file_count: 1,
                    dir_count: 0,
                    modified_secs: None,
                    extension: "zip".into(),
                    category: FileCategory::Archive,
                    children: vec![],
                    deleted: false,
                    access_denied: false,
                },
            ],
            ext_stats: vec![],
            top_files: vec![],
            scan_duration_ms: 0,
            skipped_symlinks: 0,
            access_errors: 0,
        };
        let arcs = layout_sunburst(&tree, 0, 3);
        assert_eq!(arcs.len(), 2);
        let span0 = arcs[0].end_angle - arcs[0].start_angle;
        let span1 = arcs[1].end_angle - arcs[1].start_angle;
        assert!((span0 - 0.75 * TAU).abs() < 0.01);
        assert!((span1 - 0.25 * TAU).abs() < 0.01);
    }
}
