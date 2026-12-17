use crate::drives::discover_drives;
use crate::duplicates::{find_duplicates, DuplicateGroup, DuplicateProgress};
use crate::model::{
    format_bytes, format_count, DriveInfo, FileCategory, NodeId, ScanTree,
};
use crate::scanner::{scan_path, ScanProgress};
use crate::treemap::{layout_sunburst, layout_treemap};
use chrono::{DateTime, Local};
use eframe::egui;
use egui_extras::{Column, TableBuilder};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RightTab {
    Details,
    Treemap,
    Sunburst,
    FileTypes,
    SpaceHogs,
    Duplicates,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SortColumn {
    Name,
    Size,
    Items,
    Modified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DriveSortOrder {
    AvailableDesc,
    AvailableAsc,
    UsedDesc,
    TotalDesc,
    NameAsc,
}

impl DriveSortOrder {
    fn label(self) -> &'static str {
        match self {
            DriveSortOrder::AvailableDesc => "Available: Largest → Lowest",
            DriveSortOrder::AvailableAsc => "Available: Lowest → Largest",
            DriveSortOrder::UsedDesc => "Used: Largest → Lowest",
            DriveSortOrder::TotalDesc => "Capacity: Largest → Lowest",
            DriveSortOrder::NameAsc => "Drive Letter (A → Z)",
        }
    }
}

enum BgMessage {
    ScanFinished(Option<ScanTree>),
    DuplicatesFinished(Option<Vec<DuplicateGroup>>),
}

struct PendingDelete {
    node_id: NodeId,
    path: PathBuf,
    size: u64,
    is_dir: bool,
}

pub struct DiskAnalyzerApp {
    drives: Vec<DriveInfo>,
    selected_drive_idx: usize,
    custom_path: Option<PathBuf>,
    viewing_computer: bool,
    computer_expanded: bool,

    analyzed_roots: HashSet<PathBuf>,
    tree: Option<Arc<ScanTree>>,
    current_dir: NodeId,
    selected_node: Option<NodeId>,
    expanded_nodes: HashSet<NodeId>,

    // Scan background state
    scanning: bool,
    scan_progress: Arc<ScanProgress>,
    scan_cancel: Arc<AtomicBool>,
    scan_target_label: String,

    // Duplicate finder state
    dup_scanning: bool,
    dup_min_size: u64,
    dup_progress: Arc<DuplicateProgress>,
    dup_cancel: Arc<AtomicBool>,
    duplicate_groups: Option<Vec<DuplicateGroup>>,

    bg_rx: Option<Receiver<BgMessage>>,

    // UI state
    right_tab: RightTab,
    search_query: String,
    search_subtree: bool,
    sort_col: SortColumn,
    sort_desc: bool,
    drive_sort: DriveSortOrder,
    dark_mode: bool,

    show_properties_modal: bool,
    show_about_modal: bool,
    pending_delete: Option<PendingDelete>,
    status_toast: Option<(String, bool)>,
}

impl DiskAnalyzerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_modern_theme(&cc.egui_ctx, true);
        let mut app = Self {
            drives: discover_drives(),
            selected_drive_idx: 0,
            custom_path: None,
            viewing_computer: true,
            computer_expanded: true,
            analyzed_roots: HashSet::new(),
            tree: None,
            current_dir: 0,
            selected_node: None,
            expanded_nodes: HashSet::new(),
            scanning: false,
            scan_progress: Arc::new(ScanProgress::default()),
            scan_cancel: Arc::new(AtomicBool::new(false)),
            scan_target_label: String::new(),
            dup_scanning: false,
            dup_min_size: 1024 * 1024, // 1 MB default
            dup_progress: Arc::new(DuplicateProgress::default()),
            dup_cancel: Arc::new(AtomicBool::new(false)),
            duplicate_groups: None,
            bg_rx: None,
            right_tab: RightTab::Details,
            search_query: String::new(),
            search_subtree: false,
            sort_col: SortColumn::Size,
            sort_desc: true,
            drive_sort: DriveSortOrder::NameAsc,
            dark_mode: true,
            show_properties_modal: false,
            show_about_modal: false,
            pending_delete: None,
            status_toast: None,
        };
        app.sort_drives();
        app
    }

    fn sort_drives(&mut self) {
        let selected_mount = self
            .drives
            .get(self.selected_drive_idx)
            .map(|d| d.mount_point.clone());

        match self.drive_sort {
            DriveSortOrder::AvailableDesc => self.drives.sort_by(|a, b| {
                b.available_bytes
                    .cmp(&a.available_bytes)
                    .then_with(|| a.mount_point.cmp(&b.mount_point))
            }),
            DriveSortOrder::AvailableAsc => self.drives.sort_by(|a, b| {
                a.available_bytes
                    .cmp(&b.available_bytes)
                    .then_with(|| a.mount_point.cmp(&b.mount_point))
            }),
            DriveSortOrder::UsedDesc => self.drives.sort_by(|a, b| {
                b.used_bytes
                    .cmp(&a.used_bytes)
                    .then_with(|| a.mount_point.cmp(&b.mount_point))
            }),
            DriveSortOrder::TotalDesc => self.drives.sort_by(|a, b| {
                b.total_bytes
                    .cmp(&a.total_bytes)
                    .then_with(|| a.mount_point.cmp(&b.mount_point))
            }),
            DriveSortOrder::NameAsc => self.drives.sort_by(|a, b| a.mount_point.cmp(&b.mount_point)),
        }

        if let Some(mount) = selected_mount {
            if let Some(new_idx) = self.drives.iter().position(|d| d.mount_point == mount) {
                self.selected_drive_idx = new_idx;
            } else {
                self.selected_drive_idx = 0;
            }
        } else {
            self.selected_drive_idx = 0;
        }
    }

    fn refresh_drives(&mut self) {
        self.drives = discover_drives();
        self.sort_drives();
    }

    fn start_scan(&mut self, path: PathBuf, ctx: &egui::Context) {
        if self.scanning || self.dup_scanning {
            return;
        }
        let progress = Arc::new(ScanProgress::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();

        self.scanning = true;
        self.scan_progress = Arc::clone(&progress);
        self.scan_cancel = Arc::clone(&cancel);
        self.scan_target_label = path.to_string_lossy().into_owned();
        self.bg_rx = Some(rx);
        self.tree = None;
        self.duplicate_groups = None;
        self.status_toast = None;

        let ctx_clone = ctx.clone();
        thread::spawn(move || {
            let result = scan_path(path, progress, cancel);
            let _ = tx.send(BgMessage::ScanFinished(result));
            ctx_clone.request_repaint();
        });
    }

    fn start_duplicate_scan(&mut self, ctx: &egui::Context) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        if self.scanning || self.dup_scanning {
            return;
        }
        let progress = Arc::new(DuplicateProgress::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let min_size = self.dup_min_size;

        self.dup_scanning = true;
        self.dup_progress = Arc::clone(&progress);
        self.dup_cancel = Arc::clone(&cancel);
        self.bg_rx = Some(rx);

        let ctx_clone = ctx.clone();
        thread::spawn(move || {
            let result = find_duplicates(&tree, min_size, progress, cancel);
            let _ = tx.send(BgMessage::DuplicatesFinished(result));
            ctx_clone.request_repaint();
        });
    }

    fn poll_background(&mut self) {
        let msg = self.bg_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(m) = msg {
            self.bg_rx = None;
            match m {
                BgMessage::ScanFinished(Some(tree)) => {
                    self.scanning = false;
                    self.current_dir = tree.root;
                    self.selected_node = Some(tree.root);
                    self.expanded_nodes.clear();
                    self.expanded_nodes.insert(tree.root);
                    self.viewing_computer = false;
                    let root_key = tree.root_path.clone();
                    let root_name = tree.root_path.to_string_lossy().into_owned();
                    let msg = format!(
                        "Analyzed {} ({} files in {:.2}s)",
                        root_name,
                        format_count(tree.root_node().file_count),
                        tree.scan_duration_ms as f64 / 1000.0
                    );
                    self.analyzed_roots.insert(root_key);
                    self.tree = Some(Arc::new(tree));
                    self.status_toast = Some((msg, false));
                }
                BgMessage::ScanFinished(None) => {
                    self.scanning = false;
                    self.status_toast = Some(("Scan cancelled.".to_string(), false));
                }
                BgMessage::DuplicatesFinished(Some(groups)) => {
                    self.dup_scanning = false;
                    let count = groups.len();
                    self.duplicate_groups = Some(groups);
                    self.status_toast = Some((
                        format!("Found {} duplicate file groups.", format_count(count as u64)),
                        false,
                    ));
                }
                BgMessage::DuplicatesFinished(None) => {
                    self.dup_scanning = false;
                    self.status_toast = Some(("Duplicate scan cancelled.".to_string(), false));
                }
            }
        }
    }

    fn active_target_path(&self) -> Option<PathBuf> {
        if let Some(p) = &self.custom_path {
            Some(p.clone())
        } else {
            self.drives
                .get(self.selected_drive_idx)
                .map(|d| d.mount_point.clone())
        }
    }

    fn execute_delete(&mut self, pending: PendingDelete) {
        match trash::delete(&pending.path) {
            Ok(()) => {
                if let Some(tree_arc) = &mut self.tree {
                    let tree = Arc::make_mut(tree_arc);
                    // If currently viewing inside deleted dir, move current_dir up to parent
                    if tree.ancestors(self.current_dir).contains(&pending.node_id) {
                        self.current_dir = tree.node(pending.node_id).parent.unwrap_or(tree.root);
                    }
                    tree.mark_deleted(pending.node_id);
                }
                if let Some(groups) = &mut self.duplicate_groups {
                    for g in groups.iter_mut() {
                        g.node_ids.retain(|&id| id != pending.node_id);
                    }
                    groups.retain(|g| g.node_ids.len() >= 2);
                }
                self.selected_node = None;
                self.status_toast = Some((
                    format!(
                        "Moved to Recycle Bin: {} ({})",
                        pending.path.display(),
                        format_bytes(pending.size)
                    ),
                    false,
                ));
            }
            Err(err) => {
                self.status_toast = Some((format!("Failed to delete: {}", err), true));
            }
        }
    }

    fn active_selected_fs_path(&self) -> Option<PathBuf> {
        if !self.viewing_computer {
            if let Some(tree) = &self.tree {
                if let Some(sel) = self.selected_node {
                    return Some(tree.full_path(sel));
                }
                return Some(tree.full_path(self.current_dir));
            }
        }
        self.active_target_path()
    }

    fn select_drive(&mut self, idx: usize) {
        self.selected_drive_idx = idx;
        self.custom_path = None;
        if let Some(drive) = self.drives.get(idx) {
            if let Some(active) = &self.tree {
                if active.root_path == drive.mount_point {
                    return;
                }
            }
            self.tree = None;
            self.duplicate_groups = None;
            self.selected_node = None;
        }
    }

    fn go_back(&mut self) {
        if self.viewing_computer {
            return;
        }
        if let Some(tree) = &self.tree {
            if self.current_dir != tree.root {
                if let Some(pid) = tree.node(self.current_dir).parent {
                    self.current_dir = pid;
                    self.selected_node = Some(pid);
                    return;
                }
            }
        }
        self.viewing_computer = true;
    }

    fn trigger_analyze_selected(&mut self, ctx: &egui::Context) {
        if self.scanning {
            return;
        }
        if let Some(target) = self.active_target_path() {
            self.start_scan(target, ctx);
        }
    }

    fn trigger_delete_selected(&mut self) {
        if self.viewing_computer {
            return;
        }
        if let Some(tree) = &self.tree {
            if let Some(sel) = self.selected_node {
                if sel != tree.root {
                    let node = tree.node(sel);
                    self.pending_delete = Some(PendingDelete {
                        node_id: sel,
                        path: tree.full_path(sel),
                        size: node.size,
                        is_dir: node.is_dir,
                    });
                }
            }
        }
    }

    fn render_menu_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui
                    .add_enabled(!self.scanning, egui::Button::new("Analyze Selected (A)"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.close();
                    self.trigger_analyze_selected(ctx);
                }
                if ui
                    .add_enabled(!self.scanning, egui::Button::new("Browse Folder..."))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.close();
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.custom_path = Some(folder.clone());
                        self.start_scan(folder, ctx);
                    }
                }
                if ui
                    .add_enabled(self.tree.is_some(), egui::Button::new("Export CSV..."))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.close();
                    self.export_current_view_csv();
                }
                if ui
                    .button("Refresh Drives")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.close();
                    self.refresh_drives();
                }
                ui.separator();
                if ui
                    .button("Exit")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            ui.menu_button("Edit", |ui| {
                let path_opt = self.active_selected_fs_path();
                if ui
                    .add_enabled(path_opt.is_some(), egui::Button::new("Copy Path"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.close();
                    if let Some(p) = path_opt {
                        ctx.copy_text(p.to_string_lossy().into_owned());
                        self.status_toast = Some((format!("Copied path: {}", p.display()), false));
                    }
                }
                if ui
                    .button("Properties (P)")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.close();
                    self.show_properties_modal = true;
                }
                let can_del = !self.viewing_computer
                    && self
                        .tree
                        .as_ref()
                        .zip(self.selected_node)
                        .is_some_and(|(t, s)| s != t.root);
                if ui
                    .add_enabled(can_del, egui::Button::new("Delete (to Recycle Bin) (D)"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.close();
                    self.trigger_delete_selected();
                }
            });

            ui.menu_button("View", |ui| {
                if ui
                    .add_enabled(!self.viewing_computer, egui::Button::new("Back (B)"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.close();
                    self.go_back();
                }
                ui.menu_button("Sort Drives", |ui| {
                    let mut changed = false;
                    for order in [
                        DriveSortOrder::AvailableDesc,
                        DriveSortOrder::AvailableAsc,
                        DriveSortOrder::UsedDesc,
                        DriveSortOrder::TotalDesc,
                        DriveSortOrder::NameAsc,
                    ] {
                        if ui
                            .selectable_value(&mut self.drive_sort, order, order.label())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .changed()
                        {
                            changed = true;
                        }
                    }
                    if changed {
                        self.sort_drives();
                    }
                });
                ui.separator();
                let theme_lbl = if self.dark_mode {
                    "Switch to Light Mode"
                } else {
                    "Switch to Dark Mode"
                };
                if ui
                    .button(theme_lbl)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.close();
                    self.dark_mode = !self.dark_mode;
                    apply_modern_theme(ctx, self.dark_mode);
                }
            });

            ui.menu_button("Help", |ui| {
                if ui
                    .button("Keyboard Shortcuts & About")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.close();
                    self.show_about_modal = true;
                }
            });
        });
    }

    fn render_action_toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal_wrapped(|ui| {
            let can_analyze = !self.scanning && self.active_target_path().is_some();
            if self.scanning {
                if toolbar_action_btn(ui, "X", "Stop Scan", true, true).clicked() {
                    self.scan_cancel.store(true, Ordering::Relaxed);
                }
            } else if toolbar_action_btn(ui, "A", "Analyze", can_analyze, true).clicked() {
                self.trigger_analyze_selected(ctx);
            }

            if toolbar_action_btn(ui, "B", "Back", !self.viewing_computer, false).clicked() {
                self.go_back();
            }

            let sel_path = self.active_selected_fs_path();
            if toolbar_action_btn(ui, "E", "Explorer", sel_path.is_some(), false).clicked() {
                if let Some(p) = &sel_path {
                    if p.is_dir() {
                        open_folder_in_explorer(p);
                    } else {
                        reveal_in_explorer(p);
                    }
                }
            }

            if toolbar_action_btn(ui, "C", "Command Prompt", sel_path.is_some(), false).clicked() {
                if let Some(p) = &sel_path {
                    let dir = if p.is_dir() {
                        p.clone()
                    } else {
                        p.parent().map(Path::to_path_buf).unwrap_or_else(|| p.clone())
                    };
                    open_cmd_at(&dir);
                }
            }

            if toolbar_action_btn(ui, "P", "Properties", true, false).clicked() {
                self.show_properties_modal = true;
            }

            let can_delete = !self.viewing_computer
                && self
                    .tree
                    .as_ref()
                    .zip(self.selected_node)
                    .is_some_and(|(t, s)| s != t.root);
            if toolbar_action_btn(ui, "D", "Delete (to Recycle Bin)", can_delete, false).clicked() {
                self.trigger_delete_selected();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let theme_icon = if self.dark_mode { "Light" } else { "Dark" };
                if ui
                    .button(theme_icon)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.dark_mode = !self.dark_mode;
                    apply_modern_theme(ctx, self.dark_mode);
                }
                if ui
                    .button("Browse...")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                    && !self.scanning
                {
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.custom_path = Some(folder.clone());
                        self.start_scan(folder, ctx);
                    }
                }
            });
        });

        if self.scanning {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
            let (files, dirs, bytes, cur_path) = self.scan_progress.snapshot();
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.strong(format!("Analyzing {} ...", self.scan_target_label));
                ui.label(
                    egui::RichText::new(format!(
                        "{} files · {} folders · {}",
                        format_count(files),
                        format_count(dirs),
                        format_bytes(bytes)
                    ))
                    .small(),
                );
                ui.label(
                    egui::RichText::new(truncate_middle(&cur_path, 55))
                        .small()
                        .weak(),
                );
            });
        }
    }

    fn render_left_tree_pane(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.strong("Name");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("Refresh")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.refresh_drives();
                }
            });
        });
        ui.separator();

        egui::ScrollArea::both()
            .id_salt("left_tree_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Root "Computer" node
                ui.horizontal(|ui| {
                    let arrow = if self.computer_expanded { "▾" } else { "▸" };
                    if ui
                        .small_button(arrow)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.computer_expanded = !self.computer_expanded;
                    }
                    let resp = ui
                        .selectable_label(self.viewing_computer, "🖥  Computer")
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        self.viewing_computer = true;
                        self.custom_path = None;
                    }
                });

                if !self.computer_expanded {
                    return;
                }

                let drives_snapshot = self.drives.clone();
                let mut select_drive_idx: Option<usize> = None;
                let mut analyze_drive_idx: Option<usize> = None;
                let mut select_folder: Option<(usize, NodeId)> = None;

                for (idx, drive) in drives_snapshot.iter().enumerate() {
                    let is_drive_tree = self
                        .tree
                        .as_ref()
                        .filter(|t| t.root_path == drive.mount_point)
                        .cloned();
                    let is_selected_drive =
                        !self.viewing_computer && self.custom_path.is_none() && self.selected_drive_idx == idx;

                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        if let Some(ref dtree) = is_drive_tree {
                            let is_exp = self.expanded_nodes.contains(&dtree.root);
                            let arrow = if is_exp { "▾" } else { "▸" };
                            if ui
                                .small_button(arrow)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                if is_exp {
                                    self.expanded_nodes.remove(&dtree.root);
                                } else {
                                    self.expanded_nodes.insert(dtree.root);
                                }
                            }
                        } else {
                            ui.add_space(18.0);
                        }

                        let label = format!("💾  {}", drive.display_title());
                        let is_highlighted = is_selected_drive
                            && self
                                .tree
                                .as_ref()
                                .is_none_or(|t| self.current_dir == t.root);
                        let resp = ui
                            .selectable_label(is_highlighted, label)
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            select_drive_idx = Some(idx);
                        }
                        if resp.double_clicked() {
                            analyze_drive_idx = Some(idx);
                        }
                    });

                    // Render first-level & expanded subfolders if this drive has been analyzed
                    if let Some(dtree) = is_drive_tree {
                        if self.expanded_nodes.contains(&dtree.root) {
                            self.render_tree_children(
                                ui,
                                &dtree,
                                dtree.root,
                                1,
                                idx,
                                is_selected_drive,
                                &mut select_folder,
                            );
                        }
                    }
                }

                if let Some(idx) = select_drive_idx {
                    self.select_drive(idx);
                    self.viewing_computer = false;
                }
                if let Some(idx) = analyze_drive_idx {
                    self.select_drive(idx);
                    self.viewing_computer = false;
                    if let Some(d) = self.drives.get(idx) {
                        self.start_scan(d.mount_point.clone(), ctx);
                    }
                }
                if let Some((d_idx, nid)) = select_folder {
                    self.select_drive(d_idx);
                    self.viewing_computer = false;
                    self.current_dir = nid;
                    self.selected_node = Some(nid);
                }
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tree_children(
        &mut self,
        ui: &mut egui::Ui,
        dtree: &ScanTree,
        parent_id: NodeId,
        depth: usize,
        drive_idx: usize,
        is_active_drive: bool,
        select_folder: &mut Option<(usize, NodeId)>,
    ) {
        if depth > 6 {
            return;
        }
        let mut dirs: Vec<NodeId> = dtree
            .node(parent_id)
            .children
            .iter()
            .copied()
            .filter(|&cid| {
                let n = dtree.node(cid);
                n.is_dir && !n.deleted
            })
            .collect();
        dirs.sort_by(|&a, &b| dtree.node(b).size.cmp(&dtree.node(a).size));

        for cid in dirs.into_iter().take(60) {
            let n = dtree.node(cid);
            let has_subdirs = n
                .children
                .iter()
                .any(|&gc| dtree.node(gc).is_dir && !dtree.node(gc).deleted);
            let is_exp = self.expanded_nodes.contains(&cid);
            let is_sel = is_active_drive && self.current_dir == cid;

            ui.horizontal(|ui| {
                ui.add_space(14.0 + (depth as f32) * 14.0);
                if has_subdirs {
                    let arrow = if is_exp { "▾" } else { "▸" };
                    if ui
                        .small_button(arrow)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        if is_exp {
                            self.expanded_nodes.remove(&cid);
                        } else {
                            self.expanded_nodes.insert(cid);
                        }
                    }
                } else {
                    ui.add_space(18.0);
                }

                let resp = ui
                    .selectable_label(is_sel, format!("📁  {}", truncate_end(&n.name, 24)))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    *select_folder = Some((drive_idx, cid));
                }
                if resp.double_clicked() && has_subdirs {
                    if is_exp {
                        self.expanded_nodes.remove(&cid);
                    } else {
                        self.expanded_nodes.insert(cid);
                    }
                }
            });

            if is_exp {
                self.render_tree_children(
                    ui,
                    dtree,
                    cid,
                    depth + 1,
                    drive_idx,
                    is_active_drive,
                    select_folder,
                );
            }
        }
    }

    fn render_computer_drives_table(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.strong("Drives");
            ui.label(
                egui::RichText::new(format!("({} — sorted by {})", self.drives.len(), self.drive_sort.label()))
                    .small()
                    .weak(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut sort_changed = false;
                egui::ComboBox::from_id_salt("drive_sort_order")
                    .selected_text(self.drive_sort.label())
                    .width(205.0)
                    .show_ui(ui, |ui| {
                        for order in [
                            DriveSortOrder::AvailableDesc,
                            DriveSortOrder::AvailableAsc,
                            DriveSortOrder::UsedDesc,
                            DriveSortOrder::TotalDesc,
                            DriveSortOrder::NameAsc,
                        ] {
                            if ui
                                .selectable_value(&mut self.drive_sort, order, order.label())
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .changed()
                            {
                                sort_changed = true;
                            }
                        }
                    });
                if sort_changed {
                    self.sort_drives();
                }
            });
        });
        ui.add_space(4.0);

        let drives_snapshot = self.drives.clone();
        let mut clicked_drive: Option<usize> = None;
        let mut dbl_clicked_drive: Option<usize> = None;

        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(Column::initial(175.0).at_least(120.0).clip(true))
            .column(Column::initial(95.0).at_least(75.0))
            .column(Column::initial(95.0).at_least(75.0))
            .column(Column::initial(145.0).at_least(110.0))
            .column(Column::remainder().at_least(85.0))
            .header(24.0, |mut header| {
                header.col(|ui| {
                    ui.strong("Name");
                });
                header.col(|ui| {
                    ui.strong("Total Size");
                });
                header.col(|ui| {
                    ui.strong("Free Size");
                });
                header.col(|ui| {
                    ui.strong("Percentage");
                });
                header.col(|ui| {
                    ui.strong("Status");
                });
            })
            .body(|mut body| {
                for (idx, drive) in drives_snapshot.iter().enumerate() {
                    let is_sel = self.custom_path.is_none() && self.selected_drive_idx == idx;
                    let is_analyzed = self
                        .tree
                        .as_ref()
                        .is_some_and(|t| t.root_path == drive.mount_point)
                        || self.analyzed_roots.contains(&drive.mount_point);
                    let is_analyzing = self.scanning
                        && self.scan_target_label == drive.mount_point.to_string_lossy();

                    body.row(26.0, |mut row| {
                        row.set_selected(is_sel);

                        row.col(|ui| {
                            let resp = ui
                                .add(
                                    egui::Label::new(
                                        egui::RichText::new(format!("💾  {}", drive.display_title()))
                                            .strong(),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if resp.clicked() {
                                clicked_drive = Some(idx);
                            }
                            if resp.double_clicked() {
                                dbl_clicked_drive = Some(idx);
                            }
                        });

                        row.col(|ui| {
                            ui.label(format_bytes(drive.total_bytes));
                        });

                        row.col(|ui| {
                            ui.label(
                                egui::RichText::new(format_bytes(drive.available_bytes))
                                    .strong()
                                    .color(egui::Color32::from_rgb(52, 211, 153)),
                            );
                        });

                        row.col(|ui| {
                            let frac = drive.usage_fraction();
                            let bar_color = if frac > 0.90 {
                                egui::Color32::from_rgb(239, 68, 68)
                            } else if frac > 0.75 {
                                egui::Color32::from_rgb(245, 158, 11)
                            } else {
                                egui::Color32::from_rgb(34, 197, 94)
                            };
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::ProgressBar::new(frac)
                                        .fill(bar_color)
                                        .desired_width(92.0)
                                        .desired_height(12.0),
                                );
                                ui.label(format!("{:.0}%", frac * 100.0));
                            });
                        });

                        row.col(|ui| {
                            if is_analyzing {
                                ui.colored_label(
                                    egui::Color32::from_rgb(96, 165, 250),
                                    "Analyzing...",
                                );
                            } else if is_analyzed {
                                ui.colored_label(
                                    egui::Color32::from_rgb(52, 211, 153),
                                    "Analyzed",
                                );
                            } else {
                                ui.label(egui::RichText::new("Not analyzed").weak());
                            }
                        });
                    });
                }
            });

        if let Some(idx) = clicked_drive {
            self.select_drive(idx);
        }
        if let Some(idx) = dbl_clicked_drive {
            self.select_drive(idx);
            self.viewing_computer = false;
            if let Some(d) = self.drives.get(idx) {
                let already_loaded = self
                    .tree
                    .as_ref()
                    .is_some_and(|t| t.root_path == d.mount_point);
                if !already_loaded {
                    self.start_scan(d.mount_point.clone(), ctx);
                }
            }
        }
    }

    fn export_current_view_csv(&mut self) {
        let Some(tree) = &self.tree else {
            return;
        };
        let Some(save_path) = rfd::FileDialog::new()
            .set_file_name("disk-space-report.csv")
            .add_filter("CSV", &["csv"])
            .save_file()
        else {
            return;
        };

        let mut csv = String::from("Name,Type,SizeBytes,SizeFormatted,SharePercent,Files,Folders,FullPath\n");
        let dir_node = tree.node(self.current_dir);
        let parent_size = dir_node.size.max(1) as f64;
        let mut children: Vec<NodeId> = dir_node
            .children
            .iter()
            .copied()
            .filter(|&id| !tree.node(id).deleted)
            .collect();
        children.sort_by(|&a, &b| tree.node(b).size.cmp(&tree.node(a).size));

        for nid in children {
            let n = tree.node(nid);
            let kind = if n.is_dir { "Folder" } else { "File" };
            let pct = (n.size as f64 / parent_size) * 100.0;
            let full = tree.full_path(nid);
            let escaped_name = n.name.replace('"', "\"\"");
            let escaped_path = full.display().to_string().replace('"', "\"\"");
            csv.push_str(&format!(
                "\"{}\",{},{},\"{}\",{:.2},{},{},\"{}\"\n",
                escaped_name,
                kind,
                n.size,
                format_bytes(n.size),
                pct,
                n.file_count,
                n.dir_count,
                escaped_path
            ));
        }

        match std::fs::write(&save_path, csv) {
            Ok(()) => {
                self.status_toast = Some((
                    format!("Exported CSV report to {}", save_path.display()),
                    false,
                ));
            }
            Err(err) => {
                self.status_toast = Some((format!("Failed to export CSV: {}", err), true));
            }
        }
    }

    fn render_breadcrumbs_and_filter(&mut self, ui: &mut egui::Ui, tree: &ScanTree) {
        ui.horizontal_wrapped(|ui| {
            let parent_id = tree.node(self.current_dir).parent;
            if ui
                .add_enabled(parent_id.is_some(), egui::Button::new("Up"))
                .clicked()
            {
                if let Some(pid) = parent_id {
                    self.current_dir = pid;
                    self.selected_node = Some(pid);
                }
            }

            let chain = tree.ancestors(self.current_dir);
            for (i, &nid) in chain.iter().enumerate() {
                if i > 0 {
                    ui.label(">");
                }
                let label = if i == 0 {
                    tree.root_path.to_string_lossy().into_owned()
                } else {
                    tree.node(nid).name.clone()
                };
                if ui
                    .selectable_label(nid == self.current_dir, label)
                    .clicked()
                {
                    self.current_dir = nid;
                    self.selected_node = Some(nid);
                }
            }
        });

        ui.horizontal(|ui| {
            ui.label("Filter:");
            ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text("name or *.ext (e.g. *.mp4)")
                    .desired_width(210.0),
            );
            if !self.search_query.is_empty() && ui.button("Clear").clicked() {
                self.search_query.clear();
            }
            ui.checkbox(&mut self.search_subtree, "Search Subtree");
        });
    }

    fn render_directory_table(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };

        self.render_breadcrumbs_and_filter(ui, &tree);
        ui.separator();

        let parent_size = tree.node(self.current_dir).size.max(1);
        let query = self.search_query.trim().to_ascii_lowercase();

        let mut rows: Vec<NodeId> = if !query.is_empty() && self.search_subtree {
            let mut matched = Vec::new();
            let mut stack = vec![self.current_dir];
            while let Some(nid) = stack.pop() {
                let node = tree.node(nid);
                if node.deleted {
                    continue;
                }
                if nid != self.current_dir && matches_filter(&node.name, &query) {
                    matched.push(nid);
                    if matched.len() >= 2000 {
                        break;
                    }
                }
                for &cid in &node.children {
                    stack.push(cid);
                }
            }
            matched
        } else {
            tree.node(self.current_dir)
                .children
                .iter()
                .copied()
                .filter(|&cid| {
                    let n = tree.node(cid);
                    !n.deleted && (query.is_empty() || matches_filter(&n.name, &query))
                })
                .collect()
        };

        // Sort rows
        rows.sort_unstable_by(|&a, &b| {
            let na = tree.node(a);
            let nb = tree.node(b);
            let ord = match self.sort_col {
                SortColumn::Name => na.name.to_ascii_lowercase().cmp(&nb.name.to_ascii_lowercase()),
                SortColumn::Size => na.size.cmp(&nb.size),
                SortColumn::Items => na
                    .file_count
                    .saturating_add(na.dir_count)
                    .cmp(&nb.file_count.saturating_add(nb.dir_count)),
                SortColumn::Modified => na.modified_secs.cmp(&nb.modified_secs),
            };
            if self.sort_desc {
                ord.reverse()
            } else {
                ord
            }
        });

        let available_h = ui.available_height().max(150.0);
        let mut drill_into: Option<NodeId> = None;
        let mut select_id: Option<NodeId> = None;
        let mut delete_req: Option<PendingDelete> = None;
        let mut reveal_path: Option<PathBuf> = None;
        let mut copy_path: Option<PathBuf> = None;

        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .max_scroll_height(available_h)
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(Column::initial(220.0).at_least(120.0).clip(true))
            .column(Column::initial(88.0).at_least(70.0))
            .column(Column::initial(90.0).at_least(70.0))
            .column(Column::initial(72.0).at_least(55.0))
            .column(Column::remainder().at_least(95.0))
            .header(22.0, |mut header| {
                header.col(|ui| {
                    if sort_header(ui, "Name", SortColumn::Name, self.sort_col, self.sort_desc) {
                        toggle_sort(&mut self.sort_col, &mut self.sort_desc, SortColumn::Name);
                    }
                });
                header.col(|ui| {
                    if sort_header(ui, "Size", SortColumn::Size, self.sort_col, self.sort_desc) {
                        toggle_sort(&mut self.sort_col, &mut self.sort_desc, SortColumn::Size);
                    }
                });
                header.col(|ui| {
                    ui.strong("% Share");
                });
                header.col(|ui| {
                    if sort_header(ui, "Items", SortColumn::Items, self.sort_col, self.sort_desc) {
                        toggle_sort(&mut self.sort_col, &mut self.sort_desc, SortColumn::Items);
                    }
                });
                header.col(|ui| {
                    if sort_header(
                        ui,
                        "Modified",
                        SortColumn::Modified,
                        self.sort_col,
                        self.sort_desc,
                    ) {
                        toggle_sort(
                            &mut self.sort_col,
                            &mut self.sort_desc,
                            SortColumn::Modified,
                        );
                    }
                });
            })
            .body(|body| {
                body.rows(22.0, rows.len(), |mut row| {
                    let nid = rows[row.index()];
                    let node = tree.node(nid);
                    let is_selected = self.selected_node == Some(nid);
                    row.set_selected(is_selected);

                    let prefix = if node.is_dir {
                        if node.access_denied {
                            "[Locked] "
                        } else {
                            "[Dir] "
                        }
                    } else {
                        "  "
                    };

                    row.col(|ui| {
                        let [r, g, b] = node.category.rgb();
                        let color = if node.is_dir {
                            ui.visuals().strong_text_color()
                        } else {
                            egui::Color32::from_rgb(r, g, b)
                        };
                        let label_text = if self.search_subtree && !query.is_empty() {
                            tree.full_path(nid).to_string_lossy().into_owned()
                        } else {
                            format!("{}{}", prefix, node.name)
                        };
                        let resp = ui
                            .add(
                                egui::Label::new(egui::RichText::new(label_text).color(color))
                                    .sense(egui::Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            select_id = Some(nid);
                        }
                        if resp.double_clicked() && node.is_dir && !node.access_denied {
                            drill_into = Some(nid);
                        }
                        resp.context_menu(|ui| {
                            if node.is_dir && !node.access_denied && ui.button("Open Folder Here").clicked() {
                                drill_into = Some(nid);
                                ui.close();
                            }
                            if ui.button("Reveal in Explorer").clicked() {
                                reveal_path = Some(tree.full_path(nid));
                                ui.close();
                            }
                            if ui.button("Copy Full Path").clicked() {
                                copy_path = Some(tree.full_path(nid));
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Move to Recycle Bin").clicked() {
                                delete_req = Some(PendingDelete {
                                    node_id: nid,
                                    path: tree.full_path(nid),
                                    size: node.size,
                                    is_dir: node.is_dir,
                                });
                                ui.close();
                            }
                        });
                    });

                    row.col(|ui| {
                        ui.label(format_bytes(node.size));
                    });

                    row.col(|ui| {
                        let pct = (node.size as f32 / parent_size as f32).clamp(0.0, 1.0);
                        ui.add(
                            egui::ProgressBar::new(pct)
                                .text(format!("{:.1}%", pct * 100.0))
                                .desired_width(82.0),
                        );
                    });

                    row.col(|ui| {
                        if node.is_dir {
                            ui.label(format_count(node.file_count + node.dir_count));
                        } else {
                            ui.label("1");
                        }
                    });

                    row.col(|ui| {
                        ui.label(format_timestamp(node.modified_secs));
                    });
                });
            });

        if let Some(id) = select_id {
            self.selected_node = Some(id);
        }
        if let Some(id) = drill_into {
            self.current_dir = id;
            self.selected_node = Some(id);
            self.search_query.clear();
        }
        if let Some(p) = reveal_path {
            reveal_in_explorer(&p);
        }
        if let Some(p) = copy_path {
            ui.ctx().copy_text(p.to_string_lossy().into_owned());
            self.status_toast = Some((format!("Copied path: {}", p.display()), false));
        }
        if let Some(req) = delete_req {
            self.pending_delete = Some(req);
        }
    }

    fn render_right_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.right_tab, RightTab::Details, "Details")
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if !self.viewing_computer && self.tree.is_some() {
                ui.selectable_value(&mut self.right_tab, RightTab::Treemap, "Treemap")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.selectable_value(&mut self.right_tab, RightTab::Sunburst, "Sunburst")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.selectable_value(&mut self.right_tab, RightTab::FileTypes, "File Types")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.selectable_value(&mut self.right_tab, RightTab::SpaceHogs, "Space Hogs")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.selectable_value(&mut self.right_tab, RightTab::Duplicates, "Duplicates")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
            }
        });
        ui.separator();

        if self.viewing_computer || self.tree.is_none() {
            if self.viewing_computer {
                self.render_computer_drives_table(ui, ctx);
            } else if let Some(d) = self.drives.get(self.selected_drive_idx).cloned() {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    ui.heading(format!("{} is not analyzed yet", d.display_title()));
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "{} free of {} total ({:.0}% used)",
                            format_bytes(d.available_bytes),
                            format_bytes(d.total_bytes),
                            d.usage_fraction() * 100.0
                        ))
                        .weak(),
                    );
                    ui.add_space(12.0);
                    if ui
                        .add_enabled(
                            !self.scanning && d.total_bytes > 0,
                            egui::Button::new(
                                egui::RichText::new("Analyze Drive Now (A)")
                                    .color(egui::Color32::WHITE)
                                    .strong(),
                            )
                            .fill(egui::Color32::from_rgb(37, 99, 235)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.start_scan(d.mount_point, ctx);
                    }
                });
            }
            return;
        }

        match self.right_tab {
            RightTab::Details => self.render_directory_table(ui),
            RightTab::Treemap => self.render_treemap_tab(ui),
            RightTab::Sunburst => self.render_sunburst_tab(ui),
            RightTab::FileTypes => self.render_file_types_tab(ui),
            RightTab::SpaceHogs => self.render_space_hogs_tab(ui),
            RightTab::Duplicates => self.render_duplicates_tab(ui, ctx),
        }
    }

    fn render_treemap_tab(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };

        // Category legend bar
        ui.horizontal_wrapped(|ui| {
            for cat in FileCategory::ALL {
                let [r, g, b] = cat.rgb();
                let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, 2.0, egui::Color32::from_rgb(r, g, b));
                ui.label(egui::RichText::new(cat.label()).small());
            }
        });
        ui.add_space(4.0);

        let avail = ui.available_size();
        let (response, painter) =
            ui.allocate_painter(egui::vec2(avail.x.max(100.0), avail.y.max(160.0)), egui::Sense::click());
        let bounds = response.rect;

        let rects = layout_treemap(&tree, self.current_dir, bounds);
        let pointer_pos = response.hover_pos();
        let mut hovered_id: Option<NodeId> = None;

        // Draw top-level rects first, then depth-1 rects on top
        for item in &rects {
            let is_hovered = pointer_pos.map(|p| item.rect.contains(p)).unwrap_or(false);
            if is_hovered {
                hovered_id = Some(item.node_id);
            }
            let is_selected = self.selected_node == Some(item.node_id);
            let fill = if is_hovered {
                brighten(item.color, 1.22)
            } else {
                item.color
            };
            let stroke = if is_selected {
                egui::Stroke::new(2.0, egui::Color32::WHITE)
            } else if item.depth == 0 {
                egui::Stroke::new(1.5, egui::Color32::from_gray(28))
            } else {
                egui::Stroke::new(0.8, egui::Color32::from_gray(42))
            };

            painter.rect_filled(item.rect, 1.0, fill);
            painter.rect_stroke(item.rect, 1.0, stroke, egui::StrokeKind::Inside);

            if item.rect.width() > 48.0 && item.rect.height() > 18.0 {
                let node = tree.node(item.node_id);
                let label = if item.depth == 0 && item.is_dir {
                    format!("{} ({})", node.name, format_bytes(node.size))
                } else {
                    node.name.clone()
                };
                let text_pos = if item.depth == 0 && item.is_dir {
                    egui::pos2(item.rect.min.x + 4.0, item.rect.min.y + 2.0)
                } else {
                    egui::pos2(item.rect.min.x + 4.0, item.rect.min.y + 3.0)
                };
                let max_chars = ((item.rect.width() - 8.0) / 6.8).max(4.0) as usize;
                let truncated = truncate_end(&label, max_chars);
                painter.text(
                    text_pos,
                    egui::Align2::LEFT_TOP,
                    truncated,
                    egui::FontId::proportional(11.0),
                    egui::Color32::WHITE,
                );
            }
        }

        if let Some(hid) = hovered_id {
            let node = tree.node(hid);
            let parent_sz = tree.node(self.current_dir).size.max(1);
            let pct = (node.size as f64 / parent_sz as f64) * 100.0;
            response.clone().on_hover_text(format!(
                "{}\nSize: {} ({:.2}%)\nFiles: {}  |  Folders: {}\n(Click to select, Double-click folder to open)",
                tree.full_path(hid).display(),
                format_bytes(node.size),
                pct,
                format_count(node.file_count),
                format_count(node.dir_count)
            ));

            if response.clicked() {
                self.selected_node = Some(hid);
            }
            if response.double_clicked() && node.is_dir && !node.access_denied {
                self.current_dir = hid;
                self.selected_node = Some(hid);
            }
        }
    }

    fn render_sunburst_tab(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let avail = ui.available_size();
        let (response, painter) =
            ui.allocate_painter(egui::vec2(avail.x.max(120.0), avail.y.max(180.0)), egui::Sense::click());
        let rect = response.rect;
        let center = rect.center();
        let max_radius = (rect.width().min(rect.height()) * 0.46).max(40.0);
        let center_r = max_radius * 0.22;
        let ring_w = (max_radius - center_r) / 4.0;

        let arcs = layout_sunburst(&tree, self.current_dir, 4);
        let pointer_pos = response.hover_pos();
        let mut hovered_id: Option<NodeId> = None;

        // Determine pointer polar coordinates for fast hit testing
        let pointer_polar = pointer_pos.map(|p| {
            let dx = p.x - center.x;
            let dy = p.y - center.y;
            let dist = (dx * dx + dy * dy).sqrt();
            let mut angle = dy.atan2(dx);
            // Normalize to match [-TAU*0.25 .. TAU*0.75]
            if angle < -std::f32::consts::FRAC_PI_2 {
                angle += std::f32::consts::TAU;
            }
            (dist, angle)
        });

        for arc in &arcs {
            let r_in = center_r + (arc.depth as f32) * ring_w;
            let r_out = r_in + ring_w - 1.5;

            let is_hovered = pointer_polar
                .map(|(dist, ang)| {
                    dist >= r_in && dist <= r_out && ang >= arc.start_angle && ang <= arc.end_angle
                })
                .unwrap_or(false);
            if is_hovered {
                hovered_id = Some(arc.node_id);
            }

            let is_selected = self.selected_node == Some(arc.node_id);
            let fill = if is_hovered {
                brighten(arc.color, 1.25)
            } else {
                arc.color
            };
            let stroke = if is_selected {
                egui::Stroke::new(2.0, egui::Color32::WHITE)
            } else {
                egui::Stroke::new(0.8, egui::Color32::from_gray(26))
            };

            draw_annular_sector(
                &painter,
                center,
                r_in,
                r_out,
                arc.start_angle,
                arc.end_angle,
                fill,
                stroke,
            );
        }

        // Center hub circle (click to go up one level)
        let center_hovered = pointer_polar
            .map(|(dist, _)| dist < center_r)
            .unwrap_or(false);
        let hub_color = if center_hovered {
            egui::Color32::from_gray(65)
        } else {
            egui::Color32::from_gray(42)
        };
        painter.circle_filled(center, center_r - 2.0, hub_color);
        let cur_node = tree.node(self.current_dir);
        painter.text(
            egui::pos2(center.x, center.y - 8.0),
            egui::Align2::CENTER_CENTER,
            truncate_end(&cur_node.name, 14),
            egui::FontId::proportional(12.0),
            egui::Color32::WHITE,
        );
        painter.text(
            egui::pos2(center.x, center.y + 10.0),
            egui::Align2::CENTER_CENTER,
            format_bytes(cur_node.size),
            egui::FontId::proportional(11.0),
            egui::Color32::LIGHT_GRAY,
        );

        if center_hovered && response.clicked() {
            if let Some(pid) = cur_node.parent {
                self.current_dir = pid;
                self.selected_node = Some(pid);
            }
        } else if let Some(hid) = hovered_id {
            let node = tree.node(hid);
            let parent_sz = cur_node.size.max(1);
            let pct = (node.size as f64 / parent_sz as f64) * 100.0;
            response.clone().on_hover_text(format!(
                "{}\nSize: {} ({:.2}%)\nFiles: {}\n(Click to select/open folder)",
                tree.full_path(hid).display(),
                format_bytes(node.size),
                pct,
                format_count(node.file_count)
            ));
            if response.clicked() {
                self.selected_node = Some(hid);
                if node.is_dir && !node.access_denied {
                    self.current_dir = hid;
                }
            }
        }
    }

    fn render_file_types_tab(&self, ui: &mut egui::Ui) {
        let Some(tree) = &self.tree else {
            return;
        };
        let total = tree.root_node().size.max(1);

        ui.label(
            egui::RichText::new(format!(
                "Breakdown of {} distinct file extensions across {} files:",
                format_count(tree.ext_stats.len() as u64),
                format_count(tree.root_node().file_count)
            ))
            .weak(),
        );
        ui.add_space(4.0);

        let avail_h = ui.available_height().max(150.0);
        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .max_scroll_height(avail_h)
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(Column::initial(110.0).at_least(80.0))
            .column(Column::initial(115.0).at_least(80.0))
            .column(Column::initial(95.0).at_least(70.0))
            .column(Column::initial(120.0).at_least(90.0))
            .column(Column::remainder().at_least(70.0))
            .header(22.0, |mut header| {
                header.col(|ui| {
                    ui.strong("Extension");
                });
                header.col(|ui| {
                    ui.strong("Category");
                });
                header.col(|ui| {
                    ui.strong("Total Size");
                });
                header.col(|ui| {
                    ui.strong("% of Scan");
                });
                header.col(|ui| {
                    ui.strong("Files");
                });
            })
            .body(|body| {
                body.rows(22.0, tree.ext_stats.len(), |mut row| {
                    let stat = &tree.ext_stats[row.index()];
                    let [r, g, b] = stat.category.rgb();
                    let col = egui::Color32::from_rgb(r, g, b);
                    row.col(|ui| {
                        ui.colored_label(col, &stat.extension);
                    });
                    row.col(|ui| {
                        ui.label(stat.category.label());
                    });
                    row.col(|ui| {
                        ui.label(format_bytes(stat.total_bytes));
                    });
                    row.col(|ui| {
                        let frac = (stat.total_bytes as f32 / total as f32).clamp(0.0, 1.0);
                        ui.add(
                            egui::ProgressBar::new(frac)
                                .fill(col)
                                .text(format!("{:.1}%", frac * 100.0)),
                        );
                    });
                    row.col(|ui| {
                        ui.label(format_count(stat.file_count));
                    });
                });
            });
    }

    fn render_space_hogs_tab(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        ui.label(
            egui::RichText::new(format!(
                "Top {} largest individual files across the scanned drive/folder:",
                tree.top_files.len()
            ))
            .weak(),
        );
        ui.add_space(4.0);

        let mut reveal_path: Option<PathBuf> = None;
        let mut delete_req: Option<PendingDelete> = None;
        let avail_h = ui.available_height().max(150.0);

        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .max_scroll_height(avail_h)
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(Column::initial(90.0).at_least(70.0))
            .column(Column::initial(160.0).at_least(100.0).clip(true))
            .column(Column::remainder().at_least(160.0).clip(true))
            .column(Column::initial(130.0).at_least(110.0))
            .header(22.0, |mut header| {
                header.col(|ui| {
                    ui.strong("Size");
                });
                header.col(|ui| {
                    ui.strong("File Name");
                });
                header.col(|ui| {
                    ui.strong("Full Path");
                });
                header.col(|ui| {
                    ui.strong("Actions");
                });
            })
            .body(|body| {
                body.rows(24.0, tree.top_files.len(), |mut row| {
                    let nid = tree.top_files[row.index()];
                    let node = tree.node(nid);
                    let path = tree.full_path(nid);
                    let [r, g, b] = node.category.rgb();
                    row.col(|ui| {
                        ui.strong(format_bytes(node.size));
                    });
                    row.col(|ui| {
                        ui.colored_label(egui::Color32::from_rgb(r, g, b), &node.name);
                    });
                    row.col(|ui| {
                        ui.label(egui::RichText::new(path.to_string_lossy().as_ref()).small().weak());
                    });
                    row.col(|ui| {
                        if ui.small_button("Reveal").clicked() {
                            reveal_path = Some(path.clone());
                        }
                        if ui.small_button("Trash").clicked() {
                            delete_req = Some(PendingDelete {
                                node_id: nid,
                                path,
                                size: node.size,
                                is_dir: false,
                            });
                        }
                    });
                });
            });

        if let Some(p) = reveal_path {
            reveal_in_explorer(&p);
        }
        if let Some(req) = delete_req {
            self.pending_delete = Some(req);
        }
    }

    fn render_duplicates_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.tree.is_none() {
            return;
        }

        ui.horizontal(|ui| {
            ui.label("Min file size:");
            egui::ComboBox::from_id_salt("dup_min_size")
                .selected_text(format_bytes(self.dup_min_size))
                .show_ui(ui, |ui| {
                    for (sz, lbl) in [
                        (100 * 1024, "100 KB"),
                        (1024 * 1024, "1 MB"),
                        (10 * 1024 * 1024, "10 MB"),
                        (50 * 1024 * 1024, "50 MB"),
                    ] {
                        ui.selectable_value(&mut self.dup_min_size, sz, lbl);
                    }
                });

            if self.dup_scanning {
                if ui.button("Cancel").clicked() {
                    self.dup_cancel.store(true, Ordering::Relaxed);
                }
                ctx.request_repaint();
                let total = self.dup_progress.total_candidates.load(Ordering::Relaxed);
                let hashed = self.dup_progress.hashed_files.load(Ordering::Relaxed);
                ui.spinner();
                ui.label(format!(
                    "Hashing candidate files: {} / {}",
                    format_count(hashed),
                    format_count(total)
                ));
            } else if ui.button("Find Duplicate Files").clicked() {
                self.start_duplicate_scan(ctx);
            }
        });

        ui.separator();

        let Some(groups) = self.duplicate_groups.clone() else {
            ui.label(
                egui::RichText::new(
                    "Click 'Find Duplicate Files' to detect identical files (matched by exact byte size + SHA-256 hash).",
                )
                .weak(),
            );
            return;
        };

        let total_wasted: u64 = groups.iter().map(|g| g.wasted_bytes()).sum();
        ui.strong(format!(
            "{} duplicate groups found · {} reclaimable space",
            format_count(groups.len() as u64),
            format_bytes(total_wasted)
        ));
        ui.add_space(6.0);

        let Some(tree) = self.tree.clone() else {
            return;
        };

        let mut reveal_path: Option<PathBuf> = None;
        let mut delete_req: Option<PendingDelete> = None;

        egui::ScrollArea::vertical()
            .id_salt("dup_scroll")
            .show(ui, |ui| {
                for (gi, grp) in groups.iter().take(150).enumerate() {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.strong(format!(
                                "Group #{} — {} each ({} copies, {} wasted)",
                                gi + 1,
                                format_bytes(grp.file_size),
                                grp.node_ids.len(),
                                format_bytes(grp.wasted_bytes())
                            ));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "SHA256: {}...",
                                            &grp.hash_hex[..12]
                                        ))
                                        .small()
                                        .weak(),
                                    );
                                },
                            );
                        });
                        for &nid in &grp.node_ids {
                            let path = tree.full_path(nid);
                            ui.horizontal(|ui| {
                                ui.label(path.to_string_lossy().as_ref());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Trash").clicked() {
                                            delete_req = Some(PendingDelete {
                                                node_id: nid,
                                                path: path.clone(),
                                                size: grp.file_size,
                                                is_dir: false,
                                            });
                                        }
                                        if ui.small_button("Reveal").clicked() {
                                            reveal_path = Some(path.clone());
                                        }
                                    },
                                );
                            });
                        }
                    });
                    ui.add_space(4.0);
                }
            });

        if let Some(p) = reveal_path {
            reveal_in_explorer(&p);
        }
        if let Some(req) = delete_req {
            self.pending_delete = Some(req);
        }
    }

    fn render_bottom_bar(&mut self, ui: &mut egui::Ui) {
        let (title, total_sz, free_sz, used_sz, files_cnt, folders_cnt) = if !self.viewing_computer {
            if let Some(tree) = &self.tree {
                let nid = self.selected_node.unwrap_or(self.current_dir);
                let node = tree.node(nid);
                let label = if nid == tree.root {
                    tree.root_path.to_string_lossy().into_owned()
                } else {
                    node.name.clone()
                };
                if let Some(d) = self.drives.get(self.selected_drive_idx) {
                    if nid == tree.root && self.custom_path.is_none() {
                        (
                            d.display_title(),
                            d.total_bytes,
                            d.available_bytes,
                            d.used_bytes,
                            node.file_count,
                            node.dir_count,
                        )
                    } else {
                        (
                            label,
                            node.size,
                            d.available_bytes,
                            node.size,
                            node.file_count,
                            node.dir_count,
                        )
                    }
                } else {
                    (label, node.size, 0, node.size, node.file_count, node.dir_count)
                }
            } else if let Some(d) = self.drives.get(self.selected_drive_idx) {
                (
                    d.display_title(),
                    d.total_bytes,
                    d.available_bytes,
                    d.used_bytes,
                    0,
                    0,
                )
            } else {
                ("This PC".to_string(), 0, 0, 0, 0, 0)
            }
        } else {
            let total: u64 = self.drives.iter().map(|d| d.total_bytes).sum();
            let free: u64 = self.drives.iter().map(|d| d.available_bytes).sum();
            let used = total.saturating_sub(free);
            let files = self
                .tree
                .as_ref()
                .map(|t| t.root_node().file_count)
                .unwrap_or(0);
            let dirs = self
                .tree
                .as_ref()
                .map(|t| t.root_node().dir_count)
                .unwrap_or(0);
            ("This PC".to_string(), total, free, used, files, dirs)
        };

        let used_frac = if total_sz > 0 {
            (used_sz as f32 / total_sz as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };

        ui.horizontal_wrapped(|ui| {
            // Left: Icon + Target Title
            ui.strong(format!("🖥  {}", truncate_end(&title, 28)));
            ui.separator();

            // Middle: Used space bar + Total / Free sizes
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Used space:").small());
                    let bar_color = if used_frac > 0.90 {
                        egui::Color32::from_rgb(239, 68, 68)
                    } else if used_frac > 0.75 {
                        egui::Color32::from_rgb(245, 158, 11)
                    } else {
                        egui::Color32::from_rgb(34, 197, 94)
                    };
                    ui.add(
                        egui::ProgressBar::new(used_frac)
                            .fill(bar_color)
                            .desired_width(110.0)
                            .desired_height(12.0),
                    );
                    ui.label(egui::RichText::new(format!("{:.0}%", used_frac * 100.0)).small().strong());
                });
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("Total size: {}", format_bytes(total_sz)))
                            .small()
                            .color(egui::Color32::from_rgb(52, 211, 153)),
                    );
                    ui.label(egui::RichText::new("·").small().weak());
                    ui.label(
                        egui::RichText::new(format!("Free size: {}", format_bytes(free_sz)))
                            .small()
                            .color(egui::Color32::from_rgb(96, 165, 250)),
                    );
                });
            });

            ui.separator();

            // Right: Total contents (Files / Folders) + Toast
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("Total contents").small().strong());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("Files: {}", format_count(files_cnt))).small(),
                    );
                    ui.label(egui::RichText::new("·").small().weak());
                    ui.label(
                        egui::RichText::new(format!("Folders: {}", format_count(folders_cnt)))
                            .small(),
                    );
                });
            });

            if let Some((msg, is_err)) = &self.status_toast {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let color = if *is_err {
                        egui::Color32::from_rgb(239, 68, 68)
                    } else {
                        egui::Color32::from_rgb(52, 211, 153)
                    };
                    ui.colored_label(color, truncate_end(msg, 45));
                });
            }
        });
    }

    fn render_properties_modal(&mut self, ctx: &egui::Context) {
        if !self.show_properties_modal {
            return;
        }
        let mut close = false;
        egui::Window::new("Properties")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                if self.viewing_computer {
                    let total: u64 = self.drives.iter().map(|d| d.total_bytes).sum();
                    let free: u64 = self.drives.iter().map(|d| d.available_bytes).sum();
                    ui.strong("This PC");
                    ui.separator();
                    ui.label(format!("Drives detected: {}", self.drives.len()));
                    ui.label(format!("Total capacity: {}", format_bytes(total)));
                    ui.label(format!("Available space: {}", format_bytes(free)));
                    ui.label(format!("Used space: {}", format_bytes(total.saturating_sub(free))));
                } else if let Some(tree) = &self.tree {
                    let nid = self.selected_node.unwrap_or(self.current_dir);
                    let node = tree.node(nid);
                    let path = tree.full_path(nid);
                    ui.strong(&node.name);
                    ui.separator();
                    ui.label(format!("Type: {}", if node.is_dir { "Folder" } else { "File" }));
                    ui.label(format!("Path: {}", path.display()));
                    ui.label(format!(
                        "Size: {} ({} bytes)",
                        format_bytes(node.size),
                        format_count(node.size)
                    ));
                    ui.label(format!("Files: {}", format_count(node.file_count)));
                    ui.label(format!("Folders: {}", format_count(node.dir_count)));
                    ui.label(format!("Modified: {}", format_timestamp(node.modified_secs)));
                } else if let Some(d) = self.drives.get(self.selected_drive_idx) {
                    ui.strong(d.display_title());
                    ui.separator();
                    ui.label(format!("Mount point: {}", d.mount_point.display()));
                    ui.label(format!("Filesystem: {} ({})", d.file_system, d.kind_label));
                    ui.label(format!("Total capacity: {}", format_bytes(d.total_bytes)));
                    ui.label(format!("Free space: {}", format_bytes(d.available_bytes)));
                    ui.label(format!("Used space: {}", format_bytes(d.used_bytes)));
                }
                ui.add_space(8.0);
                if ui
                    .button("Close")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    close = true;
                }
            });
        if close {
            self.show_properties_modal = false;
        }
    }

    fn render_about_modal(&mut self, ctx: &egui::Context) {
        if !self.show_about_modal {
            return;
        }
        let mut close = false;
        egui::Window::new("About & Keyboard Shortcuts")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.strong("Disk Space Analyzer (Windows)");
                ui.label("Lightweight Rust desktop disk analyzer with largest-to-lowest free space drive sorting.");
                ui.separator();
                ui.label("Shortcuts:");
                ui.label("  A  — Analyze selected drive or folder");
                ui.label("  B  — Back to parent folder / Computer");
                ui.label("  E  — Open in Windows Explorer");
                ui.label("  C  — Open Command Prompt at path");
                ui.label("  P  — View Properties");
                ui.label("  D  — Delete selected item (to Recycle Bin)");
                ui.add_space(8.0);
                if ui
                    .button("Close")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    close = true;
                }
            });
        if close {
            self.show_about_modal = false;
        }
    }

    fn render_delete_modal(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_delete.as_ref() else {
            return;
        };
        let path_str = pending.path.to_string_lossy().into_owned();
        let kind = if pending.is_dir { "folder" } else { "file" };
        let size_str = format_bytes(pending.size);

        let mut confirm = false;
        let mut cancel = false;

        egui::Window::new("Confirm Move to Recycle Bin")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(format!(
                    "Are you sure you want to move this {} ({}) to the Recycle Bin?",
                    kind, size_str
                ));
                ui.add_space(4.0);
                ui.code(&path_str);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new("Move to Recycle Bin")
                                .fill(egui::Color32::from_rgb(190, 60, 60)),
                        )
                        .clicked()
                    {
                        confirm = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });

        if confirm {
            if let Some(p) = self.pending_delete.take() {
                self.execute_delete(p);
            }
        } else if cancel {
            self.pending_delete = None;
        }
    }
}

impl eframe::App for DiskAnalyzerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_background();

        // Keyboard shortcuts matching toolbar badges (when not typing in a text input)
        if !ctx.egui_wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::A)) {
                self.trigger_analyze_selected(&ctx);
            } else if ctx.input(|i| i.key_pressed(egui::Key::B)) {
                self.go_back();
            } else if ctx.input(|i| i.key_pressed(egui::Key::E)) {
                if let Some(p) = self.active_selected_fs_path() {
                    if p.is_dir() {
                        open_folder_in_explorer(&p);
                    } else {
                        reveal_in_explorer(&p);
                    }
                }
            } else if ctx.input(|i| i.key_pressed(egui::Key::C)) {
                if let Some(p) = self.active_selected_fs_path() {
                    let dir = if p.is_dir() {
                        p
                    } else {
                        p.parent().map(Path::to_path_buf).unwrap_or(p)
                    };
                    open_cmd_at(&dir);
                }
            } else if ctx.input(|i| i.key_pressed(egui::Key::P)) {
                self.show_properties_modal = true;
            } else if ctx.input(|i| i.key_pressed(egui::Key::D)) {
                self.trigger_delete_selected();
            }
        }

        egui::Panel::top("menu_bar").show(ui, |ui| {
            self.render_menu_bar(ui, &ctx);
        });

        egui::Panel::top("action_toolbar").show(ui, |ui| {
            self.render_action_toolbar(ui, &ctx);
        });

        egui::Panel::bottom("bottom_bar").show(ui, |ui| {
            self.render_bottom_bar(ui);
        });

        egui::Panel::left("left_tree_panel")
            .resizable(true)
            .default_size(245.0)
            .size_range(175.0..=380.0)
            .show(ui, |ui| {
                self.render_left_tree_pane(ui, &ctx);
            });

        egui::CentralPanel::default().show(ui, |ui| {
            self.render_right_panel(ui, &ctx);
        });

        self.render_delete_modal(&ctx);
        self.render_properties_modal(&ctx);
        self.render_about_modal(&ctx);
    }
}

fn toolbar_action_btn(
    ui: &mut egui::Ui,
    shortcut: &str,
    label: &str,
    enabled: bool,
    primary: bool,
) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    let key_color = if primary && enabled {
        egui::Color32::WHITE
    } else if enabled {
        egui::Color32::from_rgb(96, 165, 250)
    } else {
        ui.visuals().weak_text_color()
    };
    let text_color = if primary && enabled {
        egui::Color32::WHITE
    } else if enabled {
        ui.visuals().text_color()
    } else {
        ui.visuals().weak_text_color()
    };

    job.append(
        &format!("{}  ", shortcut),
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(13.0),
            color: key_color,
            ..Default::default()
        },
    );
    job.append(
        label,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(13.0),
            color: text_color,
            ..Default::default()
        },
    );

    let mut btn = egui::Button::new(job);
    if primary && enabled {
        btn = btn.fill(egui::Color32::from_rgb(37, 99, 235));
    }
    let resp = ui.add_enabled(enabled, btn);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

fn open_cmd_at(dir: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "cmd.exe", "/K", "cd", "/d"])
            .arg(dir)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
    }
}

fn sort_header(
    ui: &mut egui::Ui,
    label: &str,
    col: SortColumn,
    active: SortColumn,
    desc: bool,
) -> bool {
    let text = if col == active {
        format!("{} {}", label, if desc { "▼" } else { "▲" })
    } else {
        label.to_string()
    };
    ui.button(egui::RichText::new(text).strong()).clicked()
}

fn toggle_sort(active: &mut SortColumn, desc: &mut bool, clicked: SortColumn) {
    if *active == clicked {
        *desc = !*desc;
    } else {
        *active = clicked;
        *desc = clicked != SortColumn::Name;
    }
}

fn matches_filter(name: &str, query_lower: &str) -> bool {
    let name_lower = name.to_ascii_lowercase();
    if let Some(ext) = query_lower.strip_prefix("*.") {
        name_lower.ends_with(&format!(".{}", ext))
    } else {
        name_lower.contains(query_lower)
    }
}

fn format_timestamp(secs: Option<i64>) -> String {
    let Some(ts) = secs else {
        return "-".to_string();
    };
    DateTime::from_timestamp(ts, 0)
        .map(|dt| {
            let local: DateTime<Local> = dt.into();
            local.format("%Y-%m-%d %H:%M").to_string()
        })
        .unwrap_or_else(|| "-".to_string())
}

fn truncate_end(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars || max_chars < 4 {
        return s.to_string();
    }
    let prefix: String = s.chars().take(max_chars - 3).collect();
    format!("{}...", prefix)
}

fn truncate_middle(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars || max_chars < 10 {
        return s.to_string();
    }
    let half = (max_chars - 3) / 2;
    let start: String = s.chars().take(half).collect();
    let end: String = s.chars().skip(count - half).collect();
    format!("{}...{}", start, end)
}

fn brighten(c: egui::Color32, factor: f32) -> egui::Color32 {
    egui::Color32::from_rgb(
        ((c.r() as f32 * factor).min(255.0)) as u8,
        ((c.g() as f32 * factor).min(255.0)) as u8,
        ((c.b() as f32 * factor).min(255.0)) as u8,
    )
}

fn draw_annular_sector(
    painter: &egui::Painter,
    center: egui::Pos2,
    r_in: f32,
    r_out: f32,
    start_angle: f32,
    end_angle: f32,
    fill: egui::Color32,
    stroke: egui::Stroke,
) {
    let span = (end_angle - start_angle).max(0.0);
    let steps = ((span * r_out / 5.0).ceil() as usize).clamp(3, 64);
    let mut mesh = egui::Mesh::default();
    let mut outer_pts = Vec::with_capacity(steps + 1);
    let mut inner_pts = Vec::with_capacity(steps + 1);

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let ang = start_angle + t * span;
        let (sin, cos) = ang.sin_cos();
        let p_in = egui::pos2(center.x + r_in * cos, center.y + r_in * sin);
        let p_out = egui::pos2(center.x + r_out * cos, center.y + r_out * sin);
        inner_pts.push(p_in);
        outer_pts.push(p_out);
        mesh.colored_vertex(p_in, fill);
        mesh.colored_vertex(p_out, fill);
    }

    for i in 0..steps {
        let base = (i * 2) as u32;
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base + 1, base + 3, base + 2);
    }

    painter.add(egui::Shape::mesh(mesh));
    if stroke.width > 0.0 {
        painter.line_segment([inner_pts[0], outer_pts[0]], stroke);
        painter.line_segment([inner_pts[steps], outer_pts[steps]], stroke);
        painter.add(egui::Shape::line(outer_pts, stroke));
    }
}

fn apply_modern_theme(ctx: &egui::Context, dark_mode: bool) {
    let theme = if dark_mode {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    let mut style = (*ctx.style_of(theme)).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);

    let mut visuals = if dark_mode {
        let mut v = egui::Visuals::dark();
        v.panel_fill = egui::Color32::from_rgb(15, 18, 24);
        v.window_fill = egui::Color32::from_rgb(22, 27, 34);
        v.faint_bg_color = egui::Color32::from_rgb(22, 27, 34);
        v.extreme_bg_color = egui::Color32::from_rgb(11, 14, 19);
        v.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(22, 27, 34);
        v.widgets.noninteractive.bg_stroke =
            egui::Stroke::new(1.0, egui::Color32::from_rgb(48, 54, 61));
        v.widgets.inactive.bg_fill = egui::Color32::from_rgb(33, 38, 45);
        v.widgets.hovered.bg_fill = egui::Color32::from_rgb(48, 54, 61);
        v.widgets.active.bg_fill = egui::Color32::from_rgb(59, 130, 246);
        v.selection.bg_fill = egui::Color32::from_rgb(37, 99, 235);
        v
    } else {
        let mut v = egui::Visuals::light();
        v.panel_fill = egui::Color32::from_rgb(246, 248, 250);
        v.window_fill = egui::Color32::WHITE;
        v.faint_bg_color = egui::Color32::WHITE;
        v.widgets.noninteractive.bg_stroke =
            egui::Stroke::new(1.0, egui::Color32::from_rgb(208, 215, 222));
        v.selection.bg_fill = egui::Color32::from_rgb(37, 99, 235);
        v
    };

    let radius = egui::CornerRadius::same(6);
    visuals.window_corner_radius = egui::CornerRadius::same(10);
    visuals.menu_corner_radius = radius;
    visuals.widgets.noninteractive.corner_radius = radius;
    visuals.widgets.inactive.corner_radius = radius;
    visuals.widgets.hovered.corner_radius = radius;
    visuals.widgets.active.corner_radius = radius;

    style.visuals = visuals;
    ctx.set_style_of(theme, style);
    ctx.set_theme(theme);
}

fn open_folder_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer")
            .arg(path)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

fn reveal_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .args(["-R", &path.to_string_lossy()])
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(parent) = path.parent() {
            let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
        }
    }
}
