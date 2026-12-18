use crate::holiday::{self, Calendar};
use crate::model::{Db, LogEntry, Plan, PlanState};
use crate::schedule;
use crate::store::Store;
use crate::webhook;
use chrono::{DateTime, Local};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

/// 启动时，早于 now-grace 的提醒视为错过并跳过，避免停机后集中补发
const MISS_GRACE_SECS: i64 = 60;

/// 待发送提醒队列容量，队列满时退回控制台而不是阻塞调度线程
const SEND_QUEUE_CAP: usize = 64;

/// 法定节假日缓存的同步间隔
const HOLIDAY_SYNC_INTERVAL: Duration = Duration::from_secs(12 * 3600);

/// 引擎与前端命令共享的节假日状态
pub struct CalendarState {
    cal: Mutex<Option<Calendar>>,
    updated: AtomicBool,
}

impl CalendarState {
    pub fn new() -> Self {
        Self {
            cal: Mutex::new(None),
            updated: AtomicBool::new(false),
        }
    }

    pub fn get(&self) -> Option<Calendar> {
        self.cal.lock().ok().and_then(|c| c.clone())
    }

    /// 更新缓存并通知引擎重新校正工作日类计划
    pub fn set(&self, cal: Calendar) {
        if let Ok(mut guard) = self.cal.lock() {
            *guard = Some(cal);
        }
        self.updated.store(true, Ordering::SeqCst);
    }
}

/// 一次待发送的提醒
struct Job {
    plan: Plan,
    occ: DateTime<Local>,
}

/// 本地提醒调度引擎
pub struct Engine {
    app: AppHandle,
    store: Arc<Store>,
    db: Db,
    hash: String,
    calendar: Arc<CalendarState>,
    tx: SyncSender<Job>,
    /// 最近一次观测到的本地时区偏移（秒），用于感知时区变化
    offset: i32,
}

/// 启动调度引擎（独立线程，随进程退出）
pub fn start(app: AppHandle, store: Arc<Store>, calendar: Arc<CalendarState>) {
    thread::spawn(move || {
        let (tx, rx) = sync_channel::<Job>(SEND_QUEUE_CAP);
        spawn_sender(app.clone(), store.clone(), rx);
        let mut engine = Engine {
            app,
            store,
            db: Db::default(),
            hash: String::new(),
            calendar,
            tx,
            offset: Local::now().offset().local_minus_utc(),
        };
        if let Err(err) = engine.reload() {
            eprintln!("读取计划文件失败: {err}");
        }
        engine.load_holiday_cache();
        engine.spawn_holiday_sync();
        engine.catch_up(Local::now());

        loop {
            thread::sleep(Duration::from_secs(1));
            if let Err(err) = engine.reload() {
                eprintln!("读取计划文件失败: {err}");
            }
            engine.tick(Local::now());
        }
    });
}

impl Engine {
    fn cal(&self) -> Option<Calendar> {
        self.calendar.get()
    }

    /// 启动时优先加载本地缓存，保证断网也可用
    fn load_holiday_cache(&mut self) {
        match self.store.read_holidays() {
            Ok(Some(cal)) if cal.count() > 0 => {
                println!(
                    "已加载法定节假日缓存 {} 条（更新于 {}）",
                    cal.count(),
                    cal.updated_at.format("%Y-%m-%d %H:%M:%S")
                );
                if let Ok(mut guard) = self.calendar.cal.lock() {
                    *guard = Some(cal);
                }
            }
            Ok(_) => {}
            Err(err) => eprintln!("读取节假日缓存失败: {err}"),
        }
    }

    /// 启动时同步一次，之后按固定间隔刷新
    fn spawn_holiday_sync(&self) {
        let store = self.store.clone();
        let calendar = self.calendar.clone();
        thread::spawn(move || loop {
            match holiday::download(holiday::DEFAULT_URL) {
                Ok(next) => {
                    if let Err(err) = store.write_holidays(&next) {
                        eprintln!("保存节假日缓存失败: {err}");
                    }
                    println!("已同步法定节假日 {} 条", next.count());
                    calendar.set(next);
                }
                Err(err) => {
                    if calendar.get().is_some() {
                        eprintln!("同步法定节假日失败，继续使用本地缓存: {err}");
                    } else {
                        eprintln!("同步法定节假日失败，工作日将仅按周一至周五判断: {err}");
                    }
                }
            }
            thread::sleep(HOLIDAY_SYNC_INTERVAL);
        });
    }

    /// 文件内容变化时重新加载，支持运行中新增/修改/删除计划
    fn reload(&mut self) -> Result<(), String> {
        let (db, hash) = self.store.read()?;
        if hash == self.hash {
            return Ok(());
        }
        self.db = db;
        self.hash = hash;
        Ok(())
    }

    /// 启动时跳过已经过期的提醒
    fn catch_up(&mut self, now: DateTime<Local>) {
        let cal = self.cal();
        let threshold = now - chrono::Duration::seconds(MISS_GRACE_SECS);
        let mut states: HashMap<String, PlanState> = HashMap::new();
        let mut missed: Vec<LogEntry> = Vec::new();

        for i in 0..self.db.plans.len() {
            let mut p = self.db.plans[i].clone();
            if !p.enabled || p.finished {
                continue;
            }
            let mut skipped = 0;
            while !p.finished && skipped < 100000 {
                let occ = schedule::occurrence(&p);
                if occ >= threshold {
                    break;
                }
                missed.push(LogEntry {
                    time: Local::now(),
                    plan_id: p.id.clone(),
                    title: p.title.clone(),
                    version: p.version,
                    version_count: p.version_count,
                    occur_time: occ,
                    channel: "missed".to_string(),
                    ok: true,
                    error: String::new(),
                    missed: true,
                });
                if let Err(err) = schedule::advance_one(&mut p, cal.as_ref()) {
                    eprintln!("计划 {} 计算下一次提醒失败: {err}", p.id);
                    break;
                }
                skipped += 1;
            }
            if skipped > 0 {
                println!("[跳过] 计划「{}」有 {} 次历史提醒已过期", p.title, skipped);
                states.insert(p.id.clone(), p.state());
                self.db.plans[i] = p;
            }
        }

        if !missed.is_empty() {
            if let Err(err) = self.store.append_logs(&missed) {
                eprintln!("写入日志失败: {err}");
            }
        }
        self.save_states(states);
        self.emit_changed();
    }

    /// 检查并触发到期的提醒
    fn tick(&mut self, now: DateTime<Local>) {
        if self.calendar.updated.swap(false, Ordering::SeqCst) {
            self.reschedule_all();
        }

        let offset = now.offset().local_minus_utc();
        if offset != self.offset {
            self.offset = offset;
            println!(
                "[时区] 检测到本地时区偏移变为 UTC{:+}，已重新校正工作日计划（已保存的提醒按原时刻保留）",
                offset / 3600
            );
            self.reschedule_all();
        }

        let cal = self.cal();
        let mut states: HashMap<String, PlanState> = HashMap::new();
        let mut jobs: Vec<Job> = Vec::new();
        let mut changed = false;

        for i in 0..self.db.plans.len() {
            let mut p: Plan = self.db.plans[i].clone();
            if !p.enabled || p.finished {
                continue;
            }
            let mut fired = 0;
            while !p.finished && fired < 1000 {
                let occ = schedule::occurrence(&p);
                if occ > now {
                    break;
                }
                jobs.push(Job {
                    plan: p.clone(),
                    occ,
                });
                if let Err(err) = schedule::advance_one(&mut p, cal.as_ref()) {
                    eprintln!("计划 {} 计算下一次提醒失败: {err}", p.id);
                    p.finished = true;
                    states.insert(p.id.clone(), p.state());
                    self.db.plans[i] = p.clone();
                    changed = true;
                    break;
                }
                states.insert(p.id.clone(), p.state());
                self.db.plans[i] = p.clone();
                fired += 1;
                changed = true;
            }
        }

        if changed {
            // 先落盘再发送：即便进程在发送途中崩溃，重启后也不会重复提醒
            self.save_states(states);
            self.emit_changed();
            for job in jobs {
                self.enqueue(job);
            }
        }
    }

    /// 节假日数据更新后，修正所有工作日类计划的未来主提醒
    fn reschedule_all(&mut self) {
        let cal = self.cal();
        let mut states: HashMap<String, PlanState> = HashMap::new();
        for i in 0..self.db.plans.len() {
            let mut p = self.db.plans[i].clone();
            if !p.enabled || p.finished {
                continue;
            }
            let before = p.main_time;
            schedule::reschedule(&mut p, cal.as_ref());
            if p.main_time != before {
                println!(
                    "[调整] 计划「{}」因节假日变更，主提醒由 {} 顺延到 {}",
                    p.title,
                    before.format("%Y-%m-%d %H:%M"),
                    p.main_time.format("%Y-%m-%d %H:%M")
                );
                states.insert(p.id.clone(), p.state());
                self.db.plans[i] = p;
            }
        }
        self.save_states(states);
        self.emit_changed();
    }

    /// 交给独立发送线程；队列满时不阻塞调度，退回控制台并记录
    fn enqueue(&self, job: Job) {
        match self.tx.try_send(job) {
            Ok(()) => {}
            Err(TrySendError::Full(job)) => {
                eprintln!("发送队列已满，提醒「{}」退回控制台输出", job.plan.title);
                let mut entry = base_entry(&job.plan, job.occ);
                entry.ok = false;
                entry.error = "发送队列已满，已退回控制台".to_string();
                print_reminder(job.occ, &job.plan, &version_suffix(&job.plan));
                if let Err(err) = self.store.append_logs(std::slice::from_ref(&entry)) {
                    eprintln!("        写入日志失败: {err}");
                }
            }
            Err(TrySendError::Disconnected(job)) => {
                eprintln!("通知发送线程已退出，提醒「{}」未发送", job.plan.title);
            }
        }
    }

    /// 将调度状态回写到本地文件（重新读取后按 ID 合并，避免覆盖其他修改）
    fn save_states(&mut self, states: HashMap<String, PlanState>) {
        if states.is_empty() {
            return;
        }
        match self.store.mutate(|db| {
            let mut changed = false;
            for plan in db.plans.iter_mut() {
                if let Some(state) = states.get(&plan.id) {
                    plan.apply_state(*state);
                    changed = true;
                }
            }
            changed
        }) {
            Ok(hash) => {
                if !hash.is_empty() {
                    self.hash = hash;
                }
            }
            Err(err) => eprintln!("保存提醒状态失败: {err}"),
        }
    }

    fn emit_changed(&self) {
        let _ = self.app.emit("data-changed", ());
    }
}

/// 独立的通知发送线程，网络请求不再阻塞调度循环
fn spawn_sender(app: AppHandle, store: Arc<Store>, rx: Receiver<Job>) {
    thread::spawn(move || {
        while let Ok(job) = rx.recv() {
            deliver(&app, &store, job);
        }
    });
}

fn version_suffix(p: &Plan) -> String {
    if p.version_count > 0 {
        format!("（第 {} 次重复）", p.version_count)
    } else {
        String::new()
    }
}

fn base_entry(p: &Plan, occ: DateTime<Local>) -> LogEntry {
    LogEntry {
        time: Local::now(),
        plan_id: p.id.clone(),
        title: p.title.clone(),
        version: p.version,
        version_count: p.version_count,
        occur_time: occ,
        channel: "console".to_string(),
        ok: true,
        error: String::new(),
        missed: false,
    }
}

/// 输出提醒：优先发送 Webhook，未配置时优先使用系统通知，失败再退回控制台
fn deliver(app: &AppHandle, store: &Store, job: Job) {
    let p = job.plan;
    let occ = job.occ;
    let suffix = version_suffix(&p);
    let mut entry = base_entry(&p, occ);

    if !p.webhook.is_empty() {
        print_reminder(occ, &p, &suffix);
        entry.channel = "webhook".to_string();
        let msg = webhook::Message {
            plan_id: p.id.clone(),
            title: p.title.clone(),
            content: p.content.clone(),
            time: occ,
            version: p.version,
            version_count: p.version_count,
        };
        if let Err(err) = webhook::send(&p.webhook, &p.webhook_content, &msg) {
            entry.ok = false;
            entry.error = err.clone();
            eprintln!("        Webhook 发送失败: {err}");
        }
    } else {
        let title = format!("{}{}", p.title, suffix);
        let mut builder = app.notification().builder().title(title);
        if !p.content.is_empty() {
            builder = builder.body(p.content.clone());
        }
        match builder.show() {
            Ok(()) => {
                entry.channel = "system".to_string();
            }
            Err(err) => {
                // 系统通知不可用时退回控制台输出
                entry.channel = "console".to_string();
                print_reminder(occ, &p, &suffix);
                eprintln!("        系统通知发送失败，已退回控制台: {err}");
            }
        }
    }

    if let Err(err) = store.append_logs(std::slice::from_ref(&entry)) {
        eprintln!("        写入日志失败: {err}");
    }
}

fn print_reminder(occ: DateTime<Local>, p: &Plan, suffix: &str) {
    println!(
        "[{}] 【提醒】{}{}",
        occ.format("%Y-%m-%d %H:%M:%S"),
        p.title,
        suffix
    );
    if !p.content.is_empty() {
        println!("        {}", p.content);
    }
}
