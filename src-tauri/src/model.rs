use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

// 主周期类型
pub const CYCLE_WORKDAY: &str = "workday";
pub const CYCLE_SIXDAY: &str = "sixday";
pub const CYCLE_SMALL_WEEK: &str = "small_week";
pub const CYCLE_BIG_WEEK: &str = "big_week";
pub const CYCLE_YEAR: &str = "year";
pub const CYCLE_MONTH: &str = "month";
pub const CYCLE_MONTH2: &str = "month2";
pub const CYCLE_WEEK: &str = "week";
pub const CYCLE_WEEK2: &str = "week2";
pub const CYCLE_DAY: &str = "day";
pub const CYCLE_DAY2: &str = "day2";
pub const CYCLE_HOUR: &str = "hour";
pub const CYCLE_MINUTE: &str = "minute";

// 额外提醒的分钟级间隔
pub const REPEAT_MIN30: &str = "min30";
pub const REPEAT_MIN10: &str = "min10";
pub const REPEAT_MIN5: &str = "min5";

pub const ALL_CYCLES: [&str; 10] = [
    CYCLE_WORKDAY,
    CYCLE_SIXDAY,
    CYCLE_SMALL_WEEK,
    CYCLE_BIG_WEEK,
    CYCLE_YEAR,
    CYCLE_MONTH,
    CYCLE_WEEK,
    CYCLE_DAY,
    CYCLE_HOUR,
    CYCLE_MINUTE,
];

pub const ALL_REPEAT_TYPES: [&str; 5] = [
    CYCLE_HOUR,
    REPEAT_MIN30,
    REPEAT_MIN10,
    REPEAT_MIN5,
    CYCLE_MINUTE,
];

pub fn is_cycle(key: &str) -> bool {
    ALL_CYCLES.contains(&key)
}

/// 兼容历史数据中的旧间隔值
pub fn is_repeat_type(key: &str) -> bool {
    ALL_REPEAT_TYPES.contains(&key)
        || matches!(
            key,
            CYCLE_YEAR
                | CYCLE_MONTH
                | CYCLE_WEEK
                | CYCLE_DAY
                | CYCLE_MONTH2
                | CYCLE_WEEK2
                | CYCLE_DAY2
        )
}

/// 按工作日规则推进的周期（受法定节假日影响）
pub fn is_weekday_cycle(cycle: &str) -> bool {
    matches!(
        cycle,
        CYCLE_WORKDAY | CYCLE_SIXDAY | CYCLE_SMALL_WEEK | CYCLE_BIG_WEEK
    )
}

/// 提醒计划
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub content: String,
    pub enabled: bool,
    #[serde(default)]
    pub finished: bool,
    pub cycle: String,
    pub cycle_num: i64,
    pub repeat_num: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub repeat_type: String,
    pub start_time: DateTime<Local>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_time: Option<DateTime<Local>>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub webhook_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub webhook: String,
    /// Webhook 请求体模板，随提醒保存，删除 Webhook 后仍可用
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub webhook_content: String,
    /// 当前版本（主提醒）的触发时间
    pub main_time: DateTime<Local>,
    /// 主提醒版本号
    pub version: i64,
    /// 当前版本已额外提醒的次数
    pub version_count: i64,
    pub created_at: DateTime<Local>,
    pub updated_at: DateTime<Local>,
}

impl Plan {
    /// 调度状态快照，用于并发安全地回写文件
    pub fn state(&self) -> PlanState {
        PlanState {
            main_time: self.main_time,
            version: self.version,
            version_count: self.version_count,
            finished: self.finished,
            updated_at: Local::now(),
        }
    }

    pub fn apply_state(&mut self, s: PlanState) {
        self.main_time = s.main_time;
        self.version = s.version;
        self.version_count = s.version_count;
        self.finished = s.finished;
        self.updated_at = s.updated_at;
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PlanState {
    pub main_time: DateTime<Local>,
    pub version: i64,
    pub version_count: i64,
    pub finished: bool,
    pub updated_at: DateTime<Local>,
}

/// 可复用的 Webhook 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Webhook {
    pub id: String,
    pub name: String,
    pub url: String,
    /// JSON 请求体模板，支持 {{title}} / {{content}} / {{time}} 变量
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub content: String,
    pub created_at: DateTime<Local>,
    pub updated_at: DateTime<Local>,
}

/// 用户偏好设置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "zh".to_string(),
        }
    }
}

/// 本地数据文件结构
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Db {
    #[serde(default)]
    pub plans: Vec<Plan>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub webhooks: Vec<Webhook>,
}

/// 提醒日志
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub time: DateTime<Local>,
    pub plan_id: String,
    pub title: String,
    #[serde(default)]
    pub version: i64,
    #[serde(default)]
    pub version_count: i64,
    pub occur_time: DateTime<Local>,
    pub channel: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub missed: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Default for LogEntry {
    fn default() -> Self {
        Self {
            time: Local::now(),
            plan_id: String::new(),
            title: String::new(),
            version: 0,
            version_count: 0,
            occur_time: Local::now(),
            channel: "console".to_string(),
            ok: true,
            error: String::new(),
            missed: false,
        }
    }
}

/// 生成 8 位十六进制 ID，与旧版本数据格式保持一致
pub fn new_id() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let mut bytes = [0u8; 4];
    rng.fill(&mut bytes[..]);
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}
