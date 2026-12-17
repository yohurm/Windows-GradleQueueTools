use crate::broker::protocol::{
    classify_weight, BrokerSnapshot, JobState, JobView, JobWeight, LaneView, SubmitRequest,
    SubmitResponse,
};
use crate::config::QueueConfig;
use crate::paths;
use crate::stamp;
use crate::sys::SystemResources;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Instant;

const MAX_HISTORY_JOBS: usize = 40;

#[derive(Debug, Clone)]
pub struct JobRecord {
    pub view: JobView,
    pub created_at: Instant,
    pub started_at: Option<Instant>,
    pub manual_priority: i64,
    pub seq: u64,
}

#[derive(Debug, Clone)]
pub struct DispatchAssignment {
    pub job_id: String,
    pub lane_id: u32,
    pub project_dir: String,
    pub project_key: String,
    pub gradle_argv: Vec<String>,
    pub java_home: String,
    pub weight: JobWeight,
    pub log_path: String,
}

#[derive(Debug, Clone)]
struct LaneSlot {
    id: u32,
    job_id: Option<String>,
}

pub struct Scheduler {
    broker_pid: u32,
    started_utc: String,
    pub config: QueueConfig,
    next_seq: u64,
    lanes: Vec<LaneSlot>,
    jobs: Vec<JobRecord>,
    /// Tracks recent completed runs per project to apply mild fairness penalty.
    recent_project_runs: HashMap<String, u32>,
}

impl Scheduler {
    pub fn new(config: QueueConfig, total_ram_mb: u64) -> Self {
        let resolved_lanes = config.resolved_max_lanes(total_ram_mb);
        let mut lanes = Vec::new();
        for id in 0..resolved_lanes {
            lanes.push(LaneSlot { id, job_id: None });
        }
        Self {
            broker_pid: std::process::id(),
            started_utc: stamp::utc_now(),
            config,
            next_seq: 1,
            lanes,
            jobs: Vec::new(),
            recent_project_runs: HashMap::new(),
        }
    }

    pub fn update_config(&mut self, next: QueueConfig, total_ram_mb: u64) {
        let target_lanes = next.resolved_max_lanes(total_ram_mb);
        self.config = next;
        while (self.lanes.len() as u32) < target_lanes {
            let id = self.lanes.len() as u32;
            self.lanes.push(LaneSlot { id, job_id: None });
        }
        // Only shrink idle tail lanes; busy lanes finish naturally.
        while (self.lanes.len() as u32) > target_lanes {
            if let Some(last) = self.lanes.last() {
                if last.job_id.is_none() {
                    self.lanes.pop();
                    continue;
                }
            }
            break;
        }
    }

    pub fn has_pending_or_active(&self) -> bool {
        self.jobs.iter().any(|j| !j.view.state.is_terminal())
    }

    pub fn get_job(&self, job_id: &str) -> Option<JobView> {
        self.jobs
            .iter()
            .find(|j| j.view.id == job_id)
            .map(|j| j.view.clone())
    }

    pub fn job_elapsed_sec(&self, job_id: &str) -> u64 {
        self.jobs
            .iter()
            .find(|j| j.view.id == job_id)
            .map(|j| {
                j.started_at
                    .unwrap_or(j.created_at)
                    .elapsed()
                    .as_secs()
            })
            .unwrap_or(0)
    }

    pub fn submit(&mut self, req: SubmitRequest) -> SubmitResponse {
        let (canon, project_key) = paths::normalize_project_key(Path::new(&req.project_dir));
        let project_dir = canon.display().to_string();
        let normalized_args = req.gradle_argv.join(" ").trim().to_string();

        // 1. Optional attach to an already Running identical job on the same project.
        if req.attach_if_running {
            if let Some(existing) = self.jobs.iter_mut().find(|j| {
                j.view.state == JobState::Running
                    && j.view.project_key == project_key
                    && j.view.gradle_args == normalized_args
            }) {
                existing.view.coalesced_count += 1;
                return SubmitResponse {
                    job: existing.view.clone(),
                    coalesced: true,
                    attached_running: true,
                    queue_position: 0,
                };
            }
        }

        // 2. Trailing Coalesce: merge identical (project_key, args) into an existing Queued job.
        if let Some(idx) = self.jobs.iter().position(|j| {
            j.view.state == JobState::Queued
                && j.view.project_key == project_key
                && j.view.gradle_args == normalized_args
        }) {
            self.jobs[idx].view.coalesced_count += 1;
            let job = self.jobs[idx].view.clone();
            let pos = self.queue_position(&job.id);
            return SubmitResponse {
                job,
                coalesced: true,
                attached_running: false,
                queue_position: pos,
            };
        }

        let seq = self.next_seq;
        self.next_seq += 1;
        let id = format!("j{}-{}", stamp::unix_millis(), seq);
        let weight = req
            .weight
            .unwrap_or_else(|| classify_weight(&req.gradle_argv));
        let log_path = paths::job_log_path(&id).display().to_string();

        let view = JobView {
            id: id.clone(),
            project_dir,
            project_key,
            gradle_args: normalized_args,
            gradle_argv: req.gradle_argv,
            java_home: req.java_home,
            weight,
            state: JobState::Queued,
            lane_id: None,
            pid: None,
            current_task: String::new(),
            created_utc: stamp::utc_now(),
            started_utc: None,
            finished_utc: None,
            exit_code: None,
            log_path,
            coalesced_count: 1,
            workspace_mutated: false,
            error: None,
        };
        self.jobs.push(JobRecord {
            view: view.clone(),
            created_at: Instant::now(),
            started_at: None,
            manual_priority: 0,
            seq,
        });
        let pos = self.queue_position(&id);
        SubmitResponse {
            job: view,
            coalesced: false,
            attached_running: false,
            queue_position: pos,
        }
    }

    pub fn effective_max_lanes(&self, resources: SystemResources) -> u32 {
        let configured = self.config.resolved_max_lanes(resources.total_ram_mb);
        if configured <= 1 {
            return 1;
        }
        // Memory-aware admission: if free RAM is known and below threshold, cap concurrency to 1.
        if resources.avail_ram_mb > 0 && resources.avail_ram_mb < self.config.min_free_ram_mb {
            return 1;
        }
        configured
    }

    /// Selects ready Queued jobs that satisfy:
    /// 1. Project mutex (no Running or Draining job for the same project_key)
    /// 2. Effective max lanes (memory-aware)
    /// 3. Weight budget (if 0 active jobs, always allow 1 job even if weight > budget)
    /// Ordered by SJF + Aging + manual priority - recent project penalty.
    pub fn dispatch_ready(&mut self, resources: SystemResources) -> Vec<DispatchAssignment> {
        let mut assignments = Vec::new();
        let eff_max_lanes = self.effective_max_lanes(resources);

        loop {
            let active_jobs: Vec<&JobRecord> = self
                .jobs
                .iter()
                .filter(|j| j.view.state.is_active())
                .collect();
            let active_count = active_jobs.len() as u32;
            if active_count >= eff_max_lanes {
                break;
            }
            let used_weight: u32 = active_jobs.iter().map(|j| j.view.weight.units()).sum();
            let busy_projects: HashSet<&str> = active_jobs
                .iter()
                .map(|j| j.view.project_key.as_str())
                .collect();

            let free_lane = self
                .lanes
                .iter()
                .take(eff_max_lanes as usize)
                .find(|l| l.job_id.is_none())
                .map(|l| l.id);
            let Some(lane_id) = free_lane else {
                break;
            };

            let mut best: Option<(usize, i64)> = None;
            for (idx, job) in self.jobs.iter().enumerate() {
                if job.view.state != JobState::Queued {
                    continue;
                }
                if busy_projects.contains(job.view.project_key.as_str()) {
                    continue;
                }
                let w = job.view.weight.units();
                if active_count > 0 && used_weight + w > self.config.weight_budget {
                    continue;
                }
                let wait_secs = job.created_at.elapsed().as_secs() as i64;
                let recent_penalty = *self
                    .recent_project_runs
                    .get(&job.view.project_key)
                    .unwrap_or(&0) as i64
                    * 20;
                let score =
                    job.view.weight.base_priority() + wait_secs * 2 + job.manual_priority
                        - recent_penalty;
                match best {
                    None => best = Some((idx, score)),
                    Some((best_idx, best_score)) => {
                        if score > best_score
                            || (score == best_score && job.seq < self.jobs[best_idx].seq)
                        {
                            best = Some((idx, score));
                        }
                    }
                }
            }

            let Some((chosen_idx, _)) = best else {
                break;
            };

            let now_utc = stamp::utc_now();
            let job = &mut self.jobs[chosen_idx];
            job.view.state = JobState::Running;
            job.view.lane_id = Some(lane_id);
            job.view.started_utc = Some(now_utc);
            job.started_at = Some(Instant::now());

            let assignment = DispatchAssignment {
                job_id: job.view.id.clone(),
                lane_id,
                project_dir: job.view.project_dir.clone(),
                project_key: job.view.project_key.clone(),
                gradle_argv: job.view.gradle_argv.clone(),
                java_home: job.view.java_home.clone(),
                weight: job.view.weight,
                log_path: job.view.log_path.clone(),
            };

            if let Some(lane) = self.lanes.iter_mut().find(|l| l.id == lane_id) {
                lane.job_id = Some(assignment.job_id.clone());
            }
            assignments.push(assignment);
        }

        assignments
    }

    pub fn set_job_pid(&mut self, job_id: &str, pid: u32) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.view.id == job_id) {
            job.view.pid = Some(pid);
        }
    }

    pub fn set_current_task(&mut self, job_id: &str, task: String) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.view.id == job_id) {
            job.view.current_task = task;
        }
    }

    pub fn mark_draining(&mut self, job_id: &str) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.view.id == job_id) {
            if job.view.state == JobState::Running {
                job.view.state = JobState::Draining;
            }
        }
    }

    pub fn complete_job(
        &mut self,
        job_id: &str,
        final_state: JobState,
        exit_code: Option<i32>,
        workspace_mutated: bool,
        error: Option<String>,
    ) {
        let mut released_lane = None;
        let mut project_key = None;
        if let Some(job) = self.jobs.iter_mut().find(|j| j.view.id == job_id) {
            released_lane = job.view.lane_id;
            project_key = Some(job.view.project_key.clone());
            job.view.state = final_state;
            job.view.exit_code = exit_code;
            job.view.finished_utc = Some(stamp::utc_now());
            job.view.workspace_mutated = workspace_mutated;
            job.view.error = error;
            job.view.pid = None;
        }
        if let Some(lane_id) = released_lane {
            if let Some(lane) = self.lanes.iter_mut().find(|l| l.id == lane_id) {
                if lane.job_id.as_deref() == Some(job_id) {
                    lane.job_id = None;
                }
            }
        }
        if let Some(pk) = project_key {
            let count = self.recent_project_runs.entry(pk.clone()).or_insert(0);
            *count = (*count + 1).min(5);
            // Decay other projects slightly so fairness adapts over time.
            for (k, v) in self.recent_project_runs.iter_mut() {
                if *v > 0 && k != &pk {
                    *v = v.saturating_sub(1);
                }
            }
        }
        self.trim_history();
    }

    /// Cancels a Queued job immediately; returns `Some(job_id)` if it is Running and needs runner abort.
    pub fn cancel_job(&mut self, job_id: &str) -> Result<Option<String>, String> {
        let Some(job) = self.jobs.iter_mut().find(|j| j.view.id == job_id) else {
            return Err(format!("job not found: {job_id}"));
        };
        match job.view.state {
            JobState::Queued => {
                job.view.state = JobState::Cancelled;
                job.view.finished_utc = Some(stamp::utc_now());
                self.trim_history();
                Ok(None)
            }
            JobState::Running => {
                job.view.state = JobState::Draining;
                Ok(Some(job.view.id.clone()))
            }
            JobState::Draining => Ok(Some(job.view.id.clone())),
            _ => Ok(None),
        }
    }

    pub fn cancel_all(&mut self) -> Vec<String> {
        let mut active_to_abort = Vec::new();
        for job in &mut self.jobs {
            match job.view.state {
                JobState::Queued => {
                    job.view.state = JobState::Cancelled;
                    job.view.finished_utc = Some(stamp::utc_now());
                }
                JobState::Running => {
                    job.view.state = JobState::Draining;
                    active_to_abort.push(job.view.id.clone());
                }
                JobState::Draining => {
                    active_to_abort.push(job.view.id.clone());
                }
                _ => {}
            }
        }
        self.trim_history();
        active_to_abort
    }

    pub fn move_queued(&mut self, job_id: &str, delta: i32) -> bool {
        let queued_indices: Vec<usize> = self
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, j)| j.view.state == JobState::Queued)
            .map(|(i, _)| i)
            .collect();
        let Some(pos) = queued_indices
            .iter()
            .position(|&idx| self.jobs[idx].view.id == job_id)
        else {
            return false;
        };
        let target = pos as i32 + delta;
        if target < 0 || target >= queued_indices.len() as i32 {
            return false;
        }
        let a = queued_indices[pos];
        let b = queued_indices[target as usize];
        self.jobs.swap(a, b);
        if delta < 0 {
            self.jobs[b].manual_priority += 50;
        } else {
            self.jobs[b].manual_priority -= 50;
        }
        true
    }

    pub fn set_queued_args(&mut self, job_id: &str, raw_args: &str) -> bool {
        let Some(job) = self.jobs.iter_mut().find(|j| j.view.id == job_id) else {
            return false;
        };
        if job.view.state != JobState::Queued {
            return false;
        }
        let trimmed = raw_args.trim().to_string();
        let argv = paths::split_quoted_args(&trimmed);
        if argv.is_empty() {
            return false;
        }
        job.view.weight = classify_weight(&argv);
        job.view.gradle_argv = argv;
        job.view.gradle_args = trimmed;
        true
    }

    pub fn snapshot(&self, resources: SystemResources) -> BrokerSnapshot {
        let eff_max_lanes = self.effective_max_lanes(resources);
        let used_weight: u32 = self
            .jobs
            .iter()
            .filter(|j| j.view.state.is_active())
            .map(|j| j.view.weight.units())
            .sum();

        let lanes: Vec<LaneView> = self
            .lanes
            .iter()
            .map(|lane| {
                let daemon_dir = paths::lane_daemon_dir(lane.id).display().to_string();
                if let Some(ref jid) = lane.job_id {
                    if let Some(job) = self.jobs.iter().find(|j| &j.view.id == jid) {
                        return LaneView {
                            id: lane.id,
                            busy: true,
                            draining: job.view.state == JobState::Draining,
                            job_id: Some(job.view.id.clone()),
                            pid: job.view.pid,
                            project_dir: job.view.project_dir.clone(),
                            current_task: job.view.current_task.clone(),
                            weight: Some(job.view.weight),
                            started_utc: job.view.started_utc.clone().unwrap_or_default(),
                            daemon_dir,
                        };
                    }
                }
                LaneView {
                    id: lane.id,
                    busy: false,
                    draining: false,
                    job_id: None,
                    pid: None,
                    project_dir: String::new(),
                    current_task: String::new(),
                    weight: None,
                    started_utc: String::new(),
                    daemon_dir,
                }
            })
            .collect();

        // Active & queued jobs first, then recent completed jobs (newest first).
        let mut active_or_queued: Vec<JobView> = self
            .jobs
            .iter()
            .filter(|j| !j.view.state.is_terminal())
            .map(|j| j.view.clone())
            .collect();
        let mut terminal: Vec<JobView> = self
            .jobs
            .iter()
            .filter(|j| j.view.state.is_terminal())
            .rev()
            .take(MAX_HISTORY_JOBS)
            .map(|j| j.view.clone())
            .collect();
        active_or_queued.append(&mut terminal);

        BrokerSnapshot {
            broker_pid: self.broker_pid,
            started_utc: self.started_utc.clone(),
            config: self.config.clone(),
            resources,
            used_weight,
            effective_max_lanes: eff_max_lanes,
            lanes,
            jobs: active_or_queued,
        }
    }

    fn queue_position(&self, job_id: &str) -> usize {
        self.jobs
            .iter()
            .filter(|j| j.view.state == JobState::Queued)
            .position(|j| j.view.id == job_id)
            .map(|i| i + 1)
            .unwrap_or(0)
    }

    fn trim_history(&mut self) {
        let terminal_count = self
            .jobs
            .iter()
            .filter(|j| j.view.state.is_terminal())
            .count();
        if terminal_count <= MAX_HISTORY_JOBS {
            return;
        }
        let mut to_drop = terminal_count - MAX_HISTORY_JOBS;
        self.jobs.retain(|j| {
            if to_drop > 0 && j.view.state.is_terminal() {
                to_drop -= 1;
                false
            } else {
                true
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plenty_ram() -> SystemResources {
        SystemResources {
            total_ram_mb: 32768,
            avail_ram_mb: 16384,
            cpu_cores: 16,
        }
    }

    fn low_ram() -> SystemResources {
        SystemResources {
            total_ram_mb: 16384,
            avail_ram_mb: 2048,
            cpu_cores: 16,
        }
    }

    fn req(dir: &str, args: &[&str]) -> SubmitRequest {
        SubmitRequest {
            project_dir: dir.into(),
            gradle_argv: args.iter().map(|s| s.to_string()).collect(),
            java_home: r"D:\JDK\21".into(),
            weight: None,
            attach_if_running: false,
        }
    }

    #[test]
    fn same_project_never_runs_in_parallel_and_coalesces_duplicates() {
        let mut sched = Scheduler::new(QueueConfig::default(), plenty_ram().total_ram_mb);
        let r1 = sched.submit(req(r"D:\Repos\AppA", &["assembleDebug"]));
        let dispatched1 = sched.dispatch_ready(plenty_ram());
        assert_eq!(dispatched1.len(), 1);
        assert_eq!(dispatched1[0].job_id, r1.job.id);

        // 5 more agents submit the exact same build while r1 is running.
        let r2 = sched.submit(req(r"D:\Repos\AppA", &["assembleDebug"]));
        assert!(!r2.coalesced);
        for _ in 0..4 {
            let dup = sched.submit(req(r"D:\Repos\AppA", &["assembleDebug"]));
            assert!(dup.coalesced);
            assert_eq!(dup.job.id, r2.job.id);
        }
        assert_eq!(sched.get_job(&r2.job.id).unwrap().coalesced_count, 5);

        // Even with 2 lanes and plenty of RAM, same project must NOT dispatch r2 yet!
        let dispatched2 = sched.dispatch_ready(plenty_ram());
        assert!(dispatched2.is_empty());

        // While r1 is Draining, r2 still must NOT dispatch!
        sched.mark_draining(&r1.job.id);
        assert!(sched.dispatch_ready(plenty_ram()).is_empty());

        // Once r1 finishes, r2 dispatches immediately.
        sched.complete_job(&r1.job.id, JobState::Succeeded, Some(0), false, None);
        let dispatched3 = sched.dispatch_ready(plenty_ram());
        assert_eq!(dispatched3.len(), 1);
        assert_eq!(dispatched3[0].job_id, r2.job.id);
    }

    #[test]
    fn cross_project_light_overtakes_heavy_and_runs_in_parallel_within_budget() {
        let mut sched = Scheduler::new(QueueConfig::default(), plenty_ram().total_ram_mb);
        // ProjA Normal (2) + ProjB Normal (2) = 4 <= budget(4) -> both run in parallel!
        let a = sched.submit(req(r"D:\Repos\AppA", &["assembleDebug"]));
        let b = sched.submit(req(r"D:\Repos\AppB", &["assembleDebug"]));
        let d = sched.dispatch_ready(plenty_ram());
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].job_id, a.job.id);
        assert_eq!(d[1].job_id, b.job.id);

        // Queue Heavy on ProjC and Light on ProjD.
        let c = sched.submit(req(r"D:\Repos\AppC", &["clean", "assembleRelease"]));
        let d_light = sched.submit(req(r"D:\Repos\AppD", &["testDebugUnitTest"]));
        assert_eq!(c.job.weight, JobWeight::Heavy);
        assert_eq!(d_light.job.weight, JobWeight::Light);

        // Finish ProjA (used_weight drops to 2). Heavy(4) doesn't fit, Light(1) fits and runs!
        sched.complete_job(&a.job.id, JobState::Succeeded, Some(0), false, None);
        let next = sched.dispatch_ready(plenty_ram());
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].job_id, d_light.job.id);
    }

    #[test]
    fn low_ram_dynamically_caps_concurrency_to_one_lane() {
        let mut cfg = QueueConfig::default();
        cfg.max_lanes = 2;
        let mut sched = Scheduler::new(cfg, low_ram().total_ram_mb);
        let _a = sched.submit(req(r"D:\Repos\AppA", &["assembleDebug"]));
        let _b = sched.submit(req(r"D:\Repos\AppB", &["assembleDebug"]));
        let d = sched.dispatch_ready(low_ram());
        assert_eq!(d.len(), 1, "low RAM must cap active lanes to 1");
    }

    #[test]
    fn auto_policy_uses_one_lane_on_16gb_and_two_on_32gb() {
        let cfg = QueueConfig::default();
        assert_eq!(cfg.max_lanes, 0);
        assert_eq!(cfg.resolved_max_lanes(16384), 1);
        assert_eq!(cfg.resolved_max_lanes(32768), 2);
    }
}
