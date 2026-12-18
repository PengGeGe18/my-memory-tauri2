use crate::engine::CalendarState;
use crate::holiday::{self, Calendar};
use crate::model::{
    is_cycle, is_repeat_type, is_weekday_cycle, new_id, Db, LogEntry, Plan, Settings, Webhook,
};
use crate::schedule;
use crate::store::Store;
use crate::webhook;
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// 应用共享状态
pub struct AppState {
    pub store: Arc<Store>,
    pub calendar: Arc<CalendarState>,
    pub dir: String,
}

/// 提醒列表视图：计划 + 通知记录 + 下次提醒时间
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanView {
    pub plan: Plan,
    pub logs: Vec<LogEntry>,
    pub next_time: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookView {
    pub webhook: Webhook,
    pub used: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HolidaySummary {
    pub count: usize,
    pub updated_at: Option<String>,
    pub synced: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewEvent {
    pub date: String,
    pub time: String,
    pub title: String,
    pub count: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportStats {
    pub plans: usize,
    pub webhooks: usize,
}

/// 新增提醒的输入
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPlanInput {
    pub title: String,
    #[serde(default)]
    pub content: String,
    pub cycle: String,
    #[serde(default = "one")]
    pub cycle_num: i64,
    #[serde(default)]
    pub repeat_num: i64,
    #[serde(default)]
    pub repeat_type: String,
    pub start_time: String,
    #[serde(default)]
    pub stop_time: Option<String>,
    #[serde(default)]
    pub webhook_id: Option<String>,
}

fn one() -> i64 {
    1
}

/// 解析前端传入的本地时间，支持 RFC3339、日期时间与纯日期
fn parse_local_time(value: &str) -> Result<DateTime<Local>, String> {
    let value = value.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(value) {
        return Ok(dt.with_timezone(&Local));
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(value, fmt) {
            return naive
                .and_local_timezone(Local)
                .single()
                .ok_or_else(|| "本地时间解析失败".to_string());
        }
    }
    if let Ok(day) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return day
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_local_timezone(Local)
            .single()
            .ok_or_else(|| "本地时间解析失败".to_string());
    }
    Err(format!("无法解析时间「{value}」"))
}

fn find_webhook(db: &Db, id: &str) -> Option<Webhook> {
    db.webhooks.iter().find(|w| w.id == id).cloned()
}

/// 提醒列表：附带每个提醒的通知记录（按触发时间倒序）
#[tauri::command]
pub fn list_plans(state: tauri::State<'_, AppState>) -> Result<Vec<PlanView>, String> {
    let (db, _) = state.store.read()?;
    let mut logs_by_plan: HashMap<String, Vec<LogEntry>> = HashMap::new();
    for entry in state.store.tail_logs(0) {
        logs_by_plan
            .entry(entry.plan_id.clone())
            .or_default()
            .push(entry);
    }
    for list in logs_by_plan.values_mut() {
        list.sort_by(|a, b| b.occur_time.cmp(&a.occur_time));
    }

    Ok(db
        .plans
        .into_iter()
        .map(|plan| {
            let next_time = if !plan.finished {
                Some(schedule::occurrence(&plan).to_rfc3339())
            } else {
                None
            };
            let logs = logs_by_plan.remove(&plan.id).unwrap_or_default();
            PlanView {
                plan,
                logs,
                next_time,
            }
        })
        .collect())
}

/// 创建提醒
#[tauri::command]
pub fn create_plan(state: tauri::State<'_, AppState>, input: NewPlanInput) -> Result<Plan, String> {
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err("标题不能为空".to_string());
    }
    if !is_cycle(&input.cycle) {
        return Err(format!("不支持的周期「{}」", input.cycle));
    }

    let mut cycle_num = input.cycle_num;
    if is_weekday_cycle(&input.cycle) {
        cycle_num = 1;
    } else if cycle_num < 1 {
        return Err("周期倍数必须为正整数".to_string());
    }

    if !(0..=100).contains(&input.repeat_num) {
        return Err("额外提醒次数需为 0-100".to_string());
    }
    if input.repeat_num > 0 && !is_repeat_type(&input.repeat_type) {
        return Err("请选择合法的额外提醒间隔".to_string());
    }

    let start_time = parse_local_time(&input.start_time)?;
    let stop_time = match input.stop_time.as_deref() {
        Some(s) if !s.trim().is_empty() => {
            let t = parse_local_time(s)?;
            if t <= start_time {
                return Err("停止时间必须晚于开始时间".to_string());
            }
            Some(t)
        }
        _ => None,
    };

    let (db, _) = state.store.read()?;
    let hook = match input.webhook_id.as_deref() {
        Some(id) if !id.is_empty() => {
            Some(find_webhook(&db, id).ok_or_else(|| format!("未找到 Webhook {id}"))?)
        }
        _ => None,
    };

    let now = Local::now();
    let mut plan = Plan {
        id: new_id(),
        title,
        content: input.content.trim().to_string(),
        enabled: true,
        finished: false,
        cycle: input.cycle,
        cycle_num,
        repeat_num: input.repeat_num,
        repeat_type: if input.repeat_num > 0 {
            input.repeat_type
        } else {
            String::new()
        },
        start_time,
        stop_time,
        webhook_id: String::new(),
        webhook: String::new(),
        webhook_content: String::new(),
        main_time: start_time,
        version: 1,
        version_count: 0,
        created_at: now,
        updated_at: now,
    };
    if let Some(hook) = &hook {
        plan.webhook_id = hook.id.clone();
        plan.webhook = hook.url.clone();
        plan.webhook_content = hook.content.clone();
    }

    let cal: Option<Calendar> = state.calendar.get();
    plan.main_time = schedule::first_main(&plan, cal.as_ref());
    schedule::fast_forward(&mut plan, now - chrono::Duration::seconds(60), cal.as_ref())?;

    let mut output = plan.clone();
    state.store.mutate(|db| {
        // 理论上 ID 冲突概率极低，冲突时重新生成
        while db.plans.iter().any(|p| p.id == output.id) {
            output.id = new_id();
            plan.id = output.id.clone();
        }
        db.plans.push(plan.clone());
        true
    })?;

    Ok(output)
}

/// 启用 / 停用提醒
#[tauri::command]
pub fn toggle_plan(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let cal: Option<Calendar> = state.calendar.get();
    let now = Local::now();
    let mut found = false;
    state.store.mutate(|db| {
        for plan in db.plans.iter_mut() {
            if plan.id != id {
                continue;
            }
            found = true;
            if plan.finished {
                // 已结束的提醒：重新启用并跳到下一次有效时间
                plan.enabled = true;
                plan.finished = false;
                let _ =
                    schedule::fast_forward(plan, now - chrono::Duration::seconds(60), cal.as_ref());
            } else {
                plan.enabled = !plan.enabled;
                if plan.enabled {
                    plan.finished = false;
                    let _ = schedule::fast_forward(
                        plan,
                        now - chrono::Duration::seconds(60),
                        cal.as_ref(),
                    );
                }
            }
            plan.updated_at = now;
            return true;
        }
        false
    })?;
    if !found {
        return Err(format!("未找到提醒 {id}"));
    }
    Ok(())
}

/// 删除提醒
#[tauri::command]
pub fn delete_plan(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let mut found = false;
    state.store.mutate(|db| {
        let before = db.plans.len();
        db.plans.retain(|p| p.id != id);
        found = db.plans.len() != before;
        found
    })?;
    if !found {
        return Err(format!("未找到提醒 {id}"));
    }
    Ok(())
}

/// 按给定顺序持久化提醒排序
#[tauri::command]
pub fn reorder_plans(state: tauri::State<'_, AppState>, ids: Vec<String>) -> Result<(), String> {
    let order: HashMap<&str, usize> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    state.store.mutate(|db| {
        db.plans
            .sort_by_key(|p| order.get(p.id.as_str()).copied().unwrap_or(usize::MAX));
        true
    })?;
    Ok(())
}

/// 测试 Webhook 地址
#[tauri::command]
pub async fn test_webhook(url: String, content: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        webhook::send(
            &url,
            &content,
            &webhook::Message::simple("测试提醒", "这是一条 Webhook 测试消息"),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Webhook 列表，附带被多少个提醒使用
#[tauri::command]
pub fn list_webhooks(state: tauri::State<'_, AppState>) -> Result<Vec<WebhookView>, String> {
    let (db, _) = state.store.read()?;
    Ok(db
        .webhooks
        .iter()
        .map(|w| WebhookView {
            webhook: w.clone(),
            used: db.plans.iter().filter(|p| p.webhook_id == w.id).count(),
        })
        .collect())
}

/// 新增 Webhook
#[tauri::command]
pub fn create_webhook(
    state: tauri::State<'_, AppState>,
    name: String,
    url: String,
    content: String,
) -> Result<Webhook, String> {
    let name = name.trim().to_string();
    let url = url.trim().to_string();
    let content = content.trim().to_string();
    if name.is_empty() {
        return Err("名称不能为空".to_string());
    }
    if !webhook::valid_url(&url) {
        return Err("Webhook 需为合法的 http:// 或 https:// 地址".to_string());
    }
    webhook::validate_template(&content)?;

    let (db, _) = state.store.read()?;
    if db.webhooks.iter().any(|w| w.name == name) {
        return Err(format!("名称「{name}」已存在"));
    }

    let now = Local::now();
    let hook = Webhook {
        id: new_id(),
        name,
        url,
        content,
        created_at: now,
        updated_at: now,
    };
    let saved = hook.clone();
    state.store.mutate(|db| {
        db.webhooks.push(hook);
        true
    })?;
    Ok(saved)
}

/// 删除 Webhook，使用它的提醒保留原地址
#[tauri::command]
pub fn delete_webhook(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let mut found = false;
    state.store.mutate(|db| {
        let before = db.webhooks.len();
        db.webhooks.retain(|w| w.id != id);
        found = db.webhooks.len() != before;
        for plan in db.plans.iter_mut() {
            if plan.webhook_id == id {
                plan.webhook_id.clear();
            }
        }
        found
    })?;
    if !found {
        return Err(format!("未找到 Webhook {id}"));
    }
    Ok(())
}

/// 读取语言设置
#[tauri::command]
pub fn get_settings(state: tauri::State<'_, AppState>) -> Settings {
    state.store.read_settings()
}

/// 保存语言设置
#[tauri::command]
pub fn set_language(
    state: tauri::State<'_, AppState>,
    language: String,
) -> Result<Settings, String> {
    let language = if language == "en" { "en" } else { "zh" };
    let settings = Settings {
        language: language.to_string(),
    };
    state.store.write_settings(&settings)?;
    Ok(settings)
}

/// 节假日缓存摘要
#[tauri::command]
pub fn holiday_summary(state: tauri::State<'_, AppState>) -> Result<HolidaySummary, String> {
    let cal = state.store.read_holidays()?;
    Ok(match cal {
        Some(cal) if cal.count() > 0 => HolidaySummary {
            count: cal.count(),
            updated_at: Some(cal.updated_at.to_rfc3339()),
            synced: true,
        },
        _ => HolidaySummary {
            count: 0,
            updated_at: None,
            synced: false,
        },
    })
}

/// 节假日条目（key 为 yyyymmdd），用于日历着色
#[tauri::command]
pub fn holiday_entries(
    state: tauri::State<'_, AppState>,
) -> Result<HashMap<String, String>, String> {
    Ok(state
        .store
        .read_holidays()?
        .map(|c| c.entries)
        .unwrap_or_default())
}

/// 从苹果 iCloud 同步法定节假日
#[tauri::command]
pub async fn sync_holidays(state: tauri::State<'_, AppState>) -> Result<HolidaySummary, String> {
    let store = state.store.clone();
    let calendar = state.calendar.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let cal = holiday::download(holiday::DEFAULT_URL)?;
        store.write_holidays(&cal)?;
        let summary = HolidaySummary {
            count: cal.count(),
            updated_at: Some(cal.updated_at.to_rfc3339()),
            synced: true,
        };
        calendar.set(cal);
        Ok(summary)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 预览接下来 days 天内的提醒，同一天同一提醒合并计数
#[tauri::command]
pub fn preview_events(
    state: tauri::State<'_, AppState>,
    days: i64,
) -> Result<Vec<PreviewEvent>, String> {
    let (db, _) = state.store.read()?;
    let cal: Option<Calendar> = state.calendar.get();
    let now = Local::now();
    let to = now + chrono::Duration::days(days.clamp(1, 400));

    let mut events: HashMap<(String, String), PreviewEvent> = HashMap::new();
    for plan in &db.plans {
        if !plan.enabled || plan.finished {
            continue;
        }
        schedule::iterate(plan, now, to, cal.as_ref(), 200_000, |t| {
            let date = t.format("%Y-%m-%d").to_string();
            let key = (date.clone(), plan.id.clone());
            match events.get_mut(&key) {
                Some(event) => event.count += 1,
                None => {
                    events.insert(
                        key,
                        PreviewEvent {
                            date,
                            time: t.format("%H:%M").to_string(),
                            title: plan.title.clone(),
                            count: 1,
                        },
                    );
                }
            }
            true
        });
    }

    let mut out: Vec<PreviewEvent> = events.into_values().collect();
    out.sort_by(|a, b| {
        (&a.date, &a.time, &a.title, a.count).cmp(&(&b.date, &b.time, &b.title, b.count))
    });
    Ok(out)
}

/// 数据目录
#[tauri::command]
pub fn data_dir(state: tauri::State<'_, AppState>) -> String {
    state.dir.clone()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupFile {
    version: u32,
    exported_at: DateTime<Local>,
    plans: Vec<Plan>,
    webhooks: Vec<Webhook>,
}

/// 导入兼容旧版备份：忽略 version / exportedAt 等元信息
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupIn {
    #[serde(default)]
    plans: Vec<Plan>,
    #[serde(default)]
    webhooks: Vec<Webhook>,
}

/// 导出提醒与 Webhook 配置
#[tauri::command]
pub fn export_backup(state: tauri::State<'_, AppState>, path: String) -> Result<(), String> {
    let (db, _) = state.store.read()?;
    let backup = BackupFile {
        version: 1,
        exported_at: Local::now(),
        plans: db.plans,
        webhooks: db.webhooks,
    };
    let bytes = serde_json::to_vec_pretty(&backup).map_err(|e| format!("序列化备份失败: {e}"))?;
    std::fs::write(&path, bytes).map_err(|e| format!("写入备份文件失败: {e}"))
}

/// 导入备份文件大小上限
const MAX_BACKUP_BYTES: u64 = 10 * 1024 * 1024;

/// 导入前校验结构与关键字段，避免损坏文件覆盖现有数据
fn validate_backup(backup: &BackupIn) -> Result<(), String> {
    if backup.plans.len() > 5000 {
        return Err("备份中的提醒数量超过 5000 条".to_string());
    }
    if backup.webhooks.len() > 1000 {
        return Err("备份中的 Webhook 数量超过 1000 条".to_string());
    }

    let mut plan_ids = std::collections::HashSet::new();
    for p in &backup.plans {
        if p.id.trim().is_empty() {
            return Err("备份中存在空的提醒 ID".to_string());
        }
        if !plan_ids.insert(p.id.as_str()) {
            return Err(format!("备份中存在重复的提醒 ID「{}」", p.id));
        }
        if !is_cycle(&p.cycle) {
            return Err(format!("提醒「{}」的周期「{}」不受支持", p.title, p.cycle));
        }
        if !p.webhook.is_empty() && !webhook::valid_url(&p.webhook) {
            return Err(format!("提醒「{}」的 Webhook 地址无效", p.title));
        }
        webhook::validate_template(&p.webhook_content)?;
    }

    let mut hook_ids = std::collections::HashSet::new();
    for w in &backup.webhooks {
        if w.id.trim().is_empty() {
            return Err("备份中存在空的 Webhook ID".to_string());
        }
        if !hook_ids.insert(w.id.as_str()) {
            return Err(format!("备份中存在重复的 Webhook ID「{}」", w.id));
        }
        if !webhook::valid_url(&w.url) {
            return Err(format!("Webhook「{}」的地址无效", w.name));
        }
        webhook::validate_template(&w.content)?;
    }
    Ok(())
}

/// 导入备份并覆盖当前数据
#[tauri::command]
pub fn import_backup(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<ImportStats, String> {
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > MAX_BACKUP_BYTES {
            return Err("备份文件超过 10MB，已拒绝导入".to_string());
        }
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("读取备份文件失败: {e}"))?;
    if bytes.len() as u64 > MAX_BACKUP_BYTES {
        return Err("备份文件超过 10MB，已拒绝导入".to_string());
    }
    let backup: BackupIn =
        serde_json::from_slice(&bytes).map_err(|e| format!("解析备份文件失败: {e}"))?;
    validate_backup(&backup)?;

    let stats = ImportStats {
        plans: backup.plans.len(),
        webhooks: backup.webhooks.len(),
    };
    let plans = backup.plans;
    let webhooks = backup.webhooks;
    state.store.mutate(|db| {
        db.plans = plans;
        db.webhooks = webhooks;
        true
    })?;
    Ok(stats)
}

/// 应用版本号
#[tauri::command]
pub fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// 更新检查结果
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub url: String,
    pub notes: String,
    pub has_update: bool,
}

/// 更新来源：GitHub 最新 Release
const UPDATE_API: &str = "https://api.github.com/repos/PengGeGe18/my-memory-tauri2/releases/latest";

/// 检查是否有新版本
#[tauri::command]
pub async fn check_update() -> Result<UpdateInfo, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("my-memory")
        .build()
        .map_err(|e| format!("创建请求客户端失败: {e}"))?;
    let resp = client
        .get(UPDATE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("检查更新失败: {e}"))?;
    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err("仓库尚未发布任何版本".to_string());
    }
    if !status.is_success() {
        return Err(format!("检查更新失败: HTTP {}", status.as_u16()));
    }
    let data: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("解析更新信息失败: {e}"))?;
    let latest = data
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim_start_matches('v')
        .to_string();
    if latest.is_empty() {
        return Err("更新信息缺少版本号".to_string());
    }
    let url = data
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let notes = data
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(1000)
        .collect::<String>();
    let current = env!("CARGO_PKG_VERSION").to_string();
    Ok(UpdateInfo {
        has_update: version_gt(&latest, &current),
        current,
        latest,
        url,
        notes,
    })
}

/// 按数字段比较版本号，忽略预发布后缀
fn version_gt(latest: &str, current: &str) -> bool {
    fn parts(v: &str) -> Vec<u64> {
        v.split('.')
            .map(|s| {
                s.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0)
            })
            .collect()
    }
    parts(latest) > parts(current)
}

/// 用系统默认浏览器打开链接
#[tauri::command]
pub fn open_url(app: tauri::AppHandle, url: String) -> Result<(), String> {
    if !webhook::valid_url(&url) {
        return Err("链接无效".to_string());
    }
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| format!("打开链接失败: {e}"))
}

/// 当前平台是否支持开机自启
#[tauri::command]
pub fn autostart_supported() -> bool {
    cfg!(desktop)
}

/// 读取开机自启状态
#[tauri::command]
pub fn get_autostart(app: tauri::AppHandle) -> Result<bool, String> {
    #[cfg(desktop)]
    {
        use tauri_plugin_autostart::ManagerExt;
        app.autolaunch()
            .is_enabled()
            .map_err(|e| format!("读取开机自启状态失败: {e}"))
    }
    #[cfg(mobile)]
    {
        let _ = app;
        Err("当前平台不支持开机自启".to_string())
    }
}

/// 开启 / 关闭开机自启
#[tauri::command]
pub fn set_autostart(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    #[cfg(desktop)]
    {
        use tauri_plugin_autostart::ManagerExt;
        let manager = app.autolaunch();
        let result = if enabled {
            manager.enable()
        } else {
            manager.disable()
        };
        result.map_err(|e| format!("设置开机自启失败: {e}"))
    }
    #[cfg(mobile)]
    {
        let _ = (app, enabled);
        Err("当前平台不支持开机自启".to_string())
    }
}
