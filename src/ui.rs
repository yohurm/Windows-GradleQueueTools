use eframe::egui::{self, Align, FontData, FontDefinitions, FontFamily, Layout, RichText, ViewportBuilder};
use gradle_queue::{
    cancel_item, find_gradlew, heuristic_gradle_tasks, hook_installed, hook_path, install_hook,
    list_gradle_tasks, move_item, resolve_java_home, set_gradle_args, shorten_project_path,
    snapshot, snapshot_queue, stop_all_busy, stop_pid, uninstall_hook, Locale, QueueConfig,
    QueueItem, QueueMode, SlotView, t,
};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const CREATE_NEW_CONSOLE: u32 = 0x00000010;

pub fn run() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([900.0, 820.0])
            .with_min_inner_size([780.0, 680.0]),
        ..Default::default()
    };
    eframe::run_native(
        "gradle-queue",
        options,
        Box::new(|cc| {
            install_cjk_fonts(&cc.egui_ctx);
            Ok(Box::new(QueueApp::new()))
        }),
    )
}

fn install_cjk_fonts(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = FontDefinitions::default();
            fonts
                .font_data
                .insert("cjk".into(), FontData::from_owned(bytes).into());
            if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
                family.insert(0, "cjk".into());
            }
            if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
                family.push("cjk".into());
            }
            ctx.set_fonts(fonts);
            break;
        }
    }
}

enum ScanPhase {
    Idle,
    Scanning,
    Ready(Vec<String>),
    Failed(String),
}

struct ScanShared {
    path: String,
    phase: ScanPhase,
    remote_pending: bool,
}

struct QueueApp {
    max_parallel: u32,
    wait_minutes: u32,
    java_home_var: String,
    mode: QueueMode,
    locale: Locale,
    slots: Vec<SlotView>,
    jobs: Vec<QueueItem>,
    selected_id: Option<String>,
    add_project: String,
    selected_task: String,
    edit_args: String,
    scan: Arc<Mutex<ScanShared>>,
    last_project_key: String,
    project_dirty_at: Instant,
    last_refresh: Instant,
    status: String,
}

impl QueueApp {
    fn new() -> Self {
        let mut app = Self {
            max_parallel: 2,
            wait_minutes: 25,
            java_home_var: "JAVA_HOME_21".into(),
            mode: QueueMode::Serial,
            locale: Locale::Zh,
            slots: Vec::new(),
            jobs: Vec::new(),
            selected_id: None,
            add_project: String::new(),
            selected_task: String::new(),
            edit_args: String::new(),
            scan: Arc::new(Mutex::new(ScanShared {
                path: String::new(),
                phase: ScanPhase::Idle,
                remote_pending: false,
            })),
            last_project_key: String::new(),
            project_dirty_at: Instant::now(),
            last_refresh: Instant::now() - Duration::from_secs(2),
            status: String::new(),
        };
        app.reload_config();
        app.refresh_slots();
        app
    }

    fn reload_config(&mut self) {
        if let Ok(cfg) = QueueConfig::load() {
            self.max_parallel = cfg.max_parallel;
            self.wait_minutes = cfg.wait_minutes;
            self.java_home_var = cfg.java_home_var;
            self.mode = cfg.default_mode;
            self.locale = cfg.locale;
        }
    }

    fn current_config(&self) -> QueueConfig {
        QueueConfig {
            max_parallel: self.max_parallel.max(1),
            java_home_var: self.java_home_var.trim().to_string(),
            wait_minutes: self.wait_minutes.max(1),
            default_mode: self.mode,
            locale: self.locale,
        }
    }

    fn refresh_slots(&mut self) {
        match snapshot(self.max_parallel.max(1)) {
            Ok(rows) => self.slots = rows,
            Err(err) => self.status = err.to_string(),
        }
        match snapshot_queue() {
            Ok(jobs) => {
                if let Some(id) = &self.selected_id {
                    if !jobs.iter().any(|j| &j.id == id) {
                        self.selected_id = None;
                    }
                }
                self.jobs = jobs;
            }
            Err(err) => self.status = err.to_string(),
        }
        self.last_refresh = Instant::now();
    }

    fn enqueue_from_ui(&mut self) {
        let project = self.add_project.trim().to_string();
        if project.is_empty() {
            self.status = t(self.locale, "error_project").to_string();
            return;
        }
        let exe = match std::env::current_exe() {
            Ok(path) => path,
            Err(err) => {
                self.status = err.to_string();
                return;
            }
        };
        if self.selected_task.trim().is_empty() {
            self.status = t(self.locale, "ui_pick_task").to_string();
            return;
        }
        let mut cmd = Command::new(exe);
        cmd.arg("run")
            .arg("--mode")
            .arg(self.mode.as_str())
            .arg("-p")
            .arg(&project)
            .arg("--java-home-var")
            .arg(&self.java_home_var)
            .arg("--")
            .arg(self.selected_task.trim())
            .creation_flags(CREATE_NEW_CONSOLE);
        match cmd.spawn() {
            Ok(_) => {
                self.status = format!("{}  {}", t(self.locale, "ui_added"), project);
                self.refresh_slots();
            }
            Err(err) => self.status = err.to_string(),
        }
    }

    fn pick_project_dir(&mut self) {
        let mut dialog = rfd::FileDialog::new();
        let current = self.add_project.trim();
        if !current.is_empty() {
            let path = Path::new(current);
            if path.is_dir() {
                dialog = dialog.set_directory(path);
            } else if let Some(parent) = path.parent().filter(|parent| parent.is_dir()) {
                dialog = dialog.set_directory(parent);
            }
        }
        if let Some(folder) = dialog.pick_folder() {
            self.add_project = folder.to_string_lossy().into_owned();
        }
    }

    fn maybe_scan_tasks(&mut self, ctx: &egui::Context) {
        let path = self.add_project.trim().to_string();
        let key = format!("{}\n{}", path, self.java_home_var.trim());
        if key != self.last_project_key {
            self.last_project_key = key;
            self.project_dirty_at = Instant::now();
            self.selected_task.clear();
            if let Ok(mut shared) = self.scan.lock() {
                shared.path.clear();
                shared.phase = ScanPhase::Idle;
                shared.remote_pending = false;
            }
        }
        if path.is_empty() {
            return;
        }
        if self.project_dirty_at.elapsed() < Duration::from_millis(500) {
            ctx.request_repaint_after(Duration::from_millis(120));
            return;
        }
        let Ok(mut shared) = self.scan.lock() else {
            return;
        };
        if shared.path == path && !matches!(shared.phase, ScanPhase::Idle) {
            if shared.remote_pending {
                ctx.request_repaint_after(Duration::from_millis(400));
            }
            if let ScanPhase::Ready(tasks) = &shared.phase {
                if self.selected_task.is_empty()
                    || !tasks.iter().any(|task| task == &self.selected_task)
                {
                    self.selected_task = tasks.first().cloned().unwrap_or_default();
                }
            }
            return;
        }
        if find_gradlew(Path::new(&path)).is_none() {
            shared.path = path;
            shared.phase = ScanPhase::Failed("gradlew".into());
            shared.remote_pending = false;
            self.selected_task.clear();
            return;
        }
        let preview = heuristic_gradle_tasks(Path::new(&path));
        shared.path = path.clone();
        shared.remote_pending = true;
        if preview.is_empty() {
            shared.phase = ScanPhase::Scanning;
        } else {
            shared.phase = ScanPhase::Ready(preview.clone());
            if self.selected_task.is_empty()
                || !preview.iter().any(|task| task == &self.selected_task)
            {
                self.selected_task = preview.first().cloned().unwrap_or_default();
            }
        }
        drop(shared);

        let scan = Arc::clone(&self.scan);
        let java_var = self.java_home_var.trim().to_string();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = list_gradle_tasks(Path::new(&path), &java_var);
            if let Ok(mut shared) = scan.lock() {
                if shared.path == path {
                    shared.remote_pending = false;
                    match result {
                        Ok(tasks) if !tasks.is_empty() => {
                            shared.phase = ScanPhase::Ready(tasks);
                        }
                        Ok(_) => {
                            if !matches!(&shared.phase, ScanPhase::Ready(tasks) if !tasks.is_empty())
                            {
                                shared.phase = ScanPhase::Failed("empty".into());
                            }
                        }
                        Err(err) => {
                            if !matches!(&shared.phase, ScanPhase::Ready(tasks) if !tasks.is_empty())
                            {
                                shared.phase = ScanPhase::Failed(err.to_string());
                            }
                        }
                    }
                }
            }
            ctx.request_repaint();
        });
    }

    fn stop_owner_pid(&mut self, pid: u32) {
        match stop_pid(pid) {
            Ok(_) => {
                self.status = format!("{}  pid={pid}", t(self.locale, "ui_cleaned"));
                self.refresh_slots();
            }
            Err(err) => self.status = err.to_string(),
        }
    }

    fn stop_all_slots(&mut self) {
        match stop_all_busy(self.max_parallel.max(1)) {
            Ok(pids) if pids.is_empty() => {
                self.status = t(self.locale, "ui_free").to_string();
                self.refresh_slots();
            }
            Ok(pids) => {
                self.status = format!(
                    "{}  pid={}",
                    t(self.locale, "ui_cleaned"),
                    pids.iter()
                        .map(|pid| pid.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                );
                self.refresh_slots();
            }
            Err(err) => self.status = err.to_string(),
        }
    }

    fn draw_slots(&mut self, ui: &mut egui::Ui) {
        section_header(ui, t(self.locale, "ui_section_slots"));
        let busy = self.slots.iter().filter(|s| s.busy).count();
        ui.horizontal(|ui| {
            ui.label(format!(
                "{}  {} / {}",
                t(self.locale, "ui_slots_busy"),
                busy,
                self.max_parallel
            ));
            ui.add_space(8.0);
            if ui
                .add_enabled(busy > 0, egui::Button::new(t(self.locale, "ui_cleanup_all")))
                .clicked()
            {
                self.stop_all_slots();
            }
        });
        ui.weak(t(self.locale, "ui_cleanup_hint"));
        ui.add_space(4.0);
        let mut cleanup_pid = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            egui::Grid::new("slots")
                .num_columns(7)
                .striped(true)
                .min_col_width(48.0)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    ui.strong(t(self.locale, "ui_slot"));
                    ui.strong(t(self.locale, "ui_state"));
                    ui.strong(t(self.locale, "ui_pid"));
                    ui.strong(t(self.locale, "ui_mode"));
                    ui.strong(t(self.locale, "ui_project"));
                    ui.strong(t(self.locale, "ui_task"));
                    ui.strong(t(self.locale, "ui_action"));
                    ui.end_row();
                    for row in &self.slots {
                        ui.label(row.index.to_string());
                        if row.busy {
                            ui.colored_label(
                                egui::Color32::from_rgb(180, 80, 40),
                                t(self.locale, "ui_busy"),
                            );
                            let pid = row.pid.unwrap_or(0);
                            let pid_text = if row.exe_name.is_empty() {
                                pid.to_string()
                            } else {
                                format!("{pid}  {}", row.exe_name)
                            };
                            let hover = if row.descendant_count > 0 {
                                format!(
                                    "pid={pid}  {} {}",
                                    row.descendant_count,
                                    t(self.locale, "ui_children")
                                )
                            } else {
                                format!("pid={pid}")
                            };
                            ui.label(&pid_text).on_hover_text(hover);
                            ui.label(&row.mode);
                            let short = shorten_project_path(&row.project_dir);
                            ui.label(&short).on_hover_text(&row.project_dir);
                            let step = if row.current_task.is_empty() {
                                "—"
                            } else {
                                row.current_task.as_str()
                            };
                            ui.label(step).on_hover_text(&row.current_task);
                            let can_stop = pid != 0 && pid != std::process::id();
                            ui.push_id(row.index, |ui| {
                                if ui
                                    .add_enabled(
                                        can_stop,
                                        egui::Button::new(t(self.locale, "ui_cleanup")),
                                    )
                                    .clicked()
                                {
                                    cleanup_pid = Some(pid);
                                }
                            });
                        } else {
                            ui.colored_label(
                                egui::Color32::from_rgb(40, 140, 80),
                                t(self.locale, "ui_free"),
                            );
                            ui.label("—");
                            ui.label("—");
                            ui.label("—");
                            ui.label("—");
                            ui.label("—");
                        }
                        ui.end_row();
                    }
                });
        });
        if let Some(pid) = cleanup_pid {
            self.stop_owner_pid(pid);
        }
    }

    fn save(&mut self) {
        let cfg = self.current_config();
        match cfg.save() {
            Ok(()) => {
                self.status = t(self.locale, "config_saved").to_string();
                self.refresh_slots();
            }
            Err(err) => self.status = err.to_string(),
        }
    }
}

fn section_header(ui: &mut egui::Ui, title: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(title).strong().size(15.0));
    ui.separator();
    ui.add_space(4.0);
}

fn setting_row(ui: &mut egui::Ui, label: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(120.0, ui.spacing().interact_size.y),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(label);
            },
        );
        add_contents(ui);
    });
    ui.add_space(4.0);
}

impl eframe::App for QueueApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.last_refresh.elapsed() >= Duration::from_secs(1) {
            self.refresh_slots();
        }
        if self.mode == QueueMode::Serial {
            self.maybe_scan_tasks(ctx);
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(
            t(self.locale, "ui_title").to_string(),
        ));

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(t(self.locale, "ui_title"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let zh_selected = self.locale == Locale::Zh;
                    if ui
                        .selectable_label(!zh_selected, t(self.locale, "ui_en"))
                        .clicked()
                        && zh_selected
                    {
                        self.locale = Locale::En;
                        self.save();
                    }
                    if ui
                        .selectable_label(zh_selected, t(self.locale, "ui_zh"))
                        .clicked()
                        && !zh_selected
                    {
                        self.locale = Locale::Zh;
                        self.save();
                    }
                    ui.label(t(self.locale, "ui_language"));
                });
            });

            egui::ScrollArea::vertical().show(ui, |ui| {
                if self.mode == QueueMode::Serial {
                    section_header(ui, t(self.locale, "ui_section_queue"));
                    ui.weak(t(self.locale, "ui_queue_hint"));
                    ui.add_space(4.0);
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        if self.jobs.is_empty() {
                            ui.label(t(self.locale, "ui_queue_empty"));
                        } else {
                            egui::Grid::new("jobs")
                                .num_columns(6)
                                .striped(true)
                                .min_col_width(48.0)
                                .spacing([10.0, 6.0])
                                .show(ui, |ui| {
                                    ui.strong(t(self.locale, "ui_pos"));
                                    ui.strong(t(self.locale, "ui_state"));
                                    ui.strong(t(self.locale, "ui_project"));
                                    ui.strong(t(self.locale, "ui_args"));
                                    ui.strong(t(self.locale, "ui_task"));
                                    ui.strong(t(self.locale, "ui_pid"));
                                    ui.end_row();
                                    for (i, job) in self.jobs.iter().enumerate() {
                                        let selected = self.selected_id.as_deref() == Some(job.id.as_str());
                                        if ui.selectable_label(selected, (i + 1).to_string()).clicked()
                                        {
                                            self.selected_id = Some(job.id.clone());
                                            self.edit_args = job.gradle_args.clone();
                                        }
                                        if job.is_running() {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(180, 80, 40),
                                                t(self.locale, "ui_running"),
                                            );
                                        } else {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(140, 100, 40),
                                                t(self.locale, "ui_waiting"),
                                            );
                                        }
                                        let short = shorten_project_path(&job.project_dir);
                                        ui.label(&short).on_hover_text(&job.project_dir);
                                        ui.label(if job.gradle_args.is_empty() {
                                            "—"
                                        } else {
                                            job.gradle_args.as_str()
                                        });
                                        ui.label(if job.current_task.is_empty() {
                                            "—"
                                        } else {
                                            job.current_task.as_str()
                                        });
                                        ui.label(job.pid.to_string());
                                        ui.end_row();
                                    }
                                });
                        }
                    });
                    ui.add_space(6.0);
                    setting_row(ui, t(self.locale, "ui_project_path"), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.add_project).desired_width(360.0),
                        );
                        if ui.button(t(self.locale, "ui_browse")).clicked() {
                            self.pick_project_dir();
                        }
                    });
                    setting_row(ui, t(self.locale, "ui_gradle_args"), |ui| {
                        let (tasks, pending, failed) = match self.scan.lock() {
                            Ok(shared) => {
                                let tasks = match &shared.phase {
                                    ScanPhase::Ready(items) => items.clone(),
                                    _ => Vec::new(),
                                };
                                (tasks, shared.remote_pending, match &shared.phase {
                                    ScanPhase::Failed(reason) => Some(reason.clone()),
                                    _ => None,
                                })
                            }
                            Err(_) => (Vec::new(), false, None),
                        };
                        let selected_text = if self.selected_task.is_empty() {
                            if pending {
                                t(self.locale, "ui_scanning").to_string()
                            } else {
                                t(self.locale, "ui_pick_task").to_string()
                            }
                        } else {
                            self.selected_task.clone()
                        };
                        ui.add_enabled_ui(!tasks.is_empty(), |ui| {
                            egui::ComboBox::from_id_salt("gradle_task")
                                .width(220.0)
                                .selected_text(selected_text)
                                .show_ui(ui, |ui| {
                                    for task in &tasks {
                                        ui.selectable_value(
                                            &mut self.selected_task,
                                            task.clone(),
                                            task,
                                        );
                                    }
                                });
                        });
                        let can_add = !self.selected_task.trim().is_empty();
                        if ui
                            .add_enabled(can_add, egui::Button::new(t(self.locale, "ui_add")))
                            .clicked()
                        {
                            self.enqueue_from_ui();
                        }
                        if pending {
                            ui.weak(t(self.locale, "ui_scanning"));
                        } else if let Some(reason) = failed {
                            let message = match reason.as_str() {
                                "gradlew" => t(self.locale, "ui_no_gradlew").to_string(),
                                "empty" => t(self.locale, "ui_no_tasks").to_string(),
                                _ => format!("{}  {reason}", t(self.locale, "ui_scan_failed")),
                            };
                            ui.colored_label(egui::Color32::from_rgb(180, 60, 60), message);
                        }
                    });
                    ui.horizontal(|ui| {
                        let has = self.selected_id.is_some();
                        if ui
                            .add_enabled(has, egui::Button::new(t(self.locale, "ui_move_up")))
                            .clicked()
                        {
                            if let Some(id) = &self.selected_id {
                                match move_item(id, -1) {
                                    Ok(true) => self.refresh_slots(),
                                    Ok(false) => {}
                                    Err(err) => self.status = err.to_string(),
                                }
                            }
                        }
                        if ui
                            .add_enabled(has, egui::Button::new(t(self.locale, "ui_move_down")))
                            .clicked()
                        {
                            if let Some(id) = &self.selected_id {
                                match move_item(id, 1) {
                                    Ok(true) => self.refresh_slots(),
                                    Ok(false) => {}
                                    Err(err) => self.status = err.to_string(),
                                }
                            }
                        }
                        if ui
                            .add_enabled(has, egui::Button::new(t(self.locale, "ui_remove")))
                            .clicked()
                        {
                            if let Some(id) = &self.selected_id {
                                match cancel_item(id) {
                                    Ok(_) => {
                                        self.status = t(self.locale, "ui_removed").to_string();
                                        self.selected_id = None;
                                        self.refresh_slots();
                                    }
                                    Err(err) => self.status = err.to_string(),
                                }
                            }
                        }
                    });
                    if self
                        .jobs
                        .iter()
                        .any(|j| Some(j.id.as_str()) == self.selected_id.as_deref() && j.is_waiting())
                    {
                        ui.add_space(4.0);
                        setting_row(ui, t(self.locale, "ui_args"), |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.edit_args).desired_width(220.0),
                            );
                            if ui.button(t(self.locale, "ui_edit_args")).clicked() {
                                if let Some(id) = &self.selected_id {
                                    match set_gradle_args(id, &self.edit_args) {
                                        Ok(true) => self.refresh_slots(),
                                        Ok(false) => {}
                                        Err(err) => self.status = err.to_string(),
                                    }
                                }
                            }
                        });
                    }
                }

                self.draw_slots(ui);

                section_header(ui, t(self.locale, "ui_section_config"));
                setting_row(ui, t(self.locale, "ui_mode_label"), |ui| {
                    let serial = t(self.locale, "ui_serial");
                    let parallel = t(self.locale, "ui_parallel");
                    egui::ComboBox::from_id_salt("mode")
                        .width(140.0)
                        .selected_text(if self.mode == QueueMode::Serial {
                            serial
                        } else {
                            parallel
                        })
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(self.mode == QueueMode::Serial, serial)
                                .clicked()
                            {
                                self.mode = QueueMode::Serial;
                                self.save();
                            }
                            if ui
                                .selectable_label(self.mode == QueueMode::Parallel, parallel)
                                .clicked()
                            {
                                self.mode = QueueMode::Parallel;
                                self.save();
                            }
                        });
                });
                if self.mode == QueueMode::Parallel {
                    ui.weak(t(self.locale, "ui_parallel_hint"));
                }
                setting_row(ui, t(self.locale, "ui_max_parallel"), |ui| {
                    ui.add(egui::DragValue::new(&mut self.max_parallel).range(1..=8));
                });
                setting_row(ui, t(self.locale, "ui_wait_minutes"), |ui| {
                    ui.add(egui::DragValue::new(&mut self.wait_minutes).range(1..=120));
                });
                setting_row(ui, t(self.locale, "ui_java_home_var"), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.java_home_var).desired_width(220.0),
                    );
                });
                match resolve_java_home(&self.java_home_var) {
                    Ok(path) => {
                        ui.weak(format!("{}  {path}", t(self.locale, "ui_jdk")));
                    }
                    Err(_) => {
                        ui.colored_label(
                            egui::Color32::from_rgb(180, 60, 60),
                            format!(
                                "{}  {}",
                                t(self.locale, "ui_jdk_missing"),
                                self.java_home_var
                            ),
                        );
                    }
                }

                section_header(ui, t(self.locale, "ui_section_hook"));
                if hook_installed() {
                    ui.colored_label(
                        egui::Color32::from_rgb(40, 140, 80),
                        t(self.locale, "ui_hook_on"),
                    );
                } else {
                    ui.colored_label(
                        egui::Color32::from_rgb(140, 100, 40),
                        t(self.locale, "ui_hook_off"),
                    );
                }
                ui.add_space(2.0);
                ui.weak(format!(
                    "{}  {}",
                    t(self.locale, "ui_hook_path"),
                    hook_path().display()
                ));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(t(self.locale, "ui_install_hook")).clicked() {
                        match install_hook(self.locale) {
                            Ok(path) => self.status = path.display().to_string(),
                            Err(err) => self.status = err.to_string(),
                        }
                    }
                    if ui.button(t(self.locale, "ui_remove_hook")).clicked() {
                        match uninstall_hook(self.locale) {
                            Ok(()) => {
                                self.status = t(self.locale, "hook_removed").to_string();
                            }
                            Err(err) => self.status = err.to_string(),
                        }
                    }
                });

                section_header(ui, t(self.locale, "ui_section_actions"));
                ui.horizontal(|ui| {
                    if ui.button(t(self.locale, "ui_save")).clicked() {
                        self.save();
                    }
                    if ui.button(t(self.locale, "ui_refresh")).clicked() {
                        self.refresh_slots();
                    }
                    if ui.button(t(self.locale, "ui_slots_folder")).clicked() {
                        let root = gradle_queue::slot_root();
                        let _ = std::fs::create_dir_all(&root);
                        let _ = std::process::Command::new("explorer.exe").arg(&root).spawn();
                    }
                });
                if !self.status.is_empty() {
                    ui.add_space(6.0);
                    ui.label(&self.status);
                }
            });
        });
    }
}
