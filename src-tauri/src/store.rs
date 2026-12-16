use crate::holiday::Calendar;
use crate::model::{Db, LogEntry, Settings};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const PLANS_FILE: &str = "plans.json";
const LOGS_FILE: &str = "reminders.jsonl";
const HOLIDAYS_FILE: &str = "holidays.json";
const SETTINGS_FILE: &str = "settings.json";
const LOCK_DIR: &str = ".store.lock";

/// 每个提醒最多保留的通知记录条数
pub const MAX_LOGS_PER_PLAN: usize = 50;

/// 基于本地文件的存储，所有数据都在一个目录内
pub struct Store {
    dir: PathBuf,
}

/// 目录锁，Drop 时自动释放
struct LockGuard {
    path: PathBuf,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.path);
    }
}

impl Store {
    /// 打开（必要时创建）数据目录
    pub fn open(dir: PathBuf) -> Result<Self, String> {
        if dir.as_os_str().is_empty() {
            return Err("数据目录不能为空".to_string());
        }
        fs::create_dir_all(&dir).map_err(|e| format!("创建数据目录失败: {e}"))?;
        Ok(Self { dir })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// 读取全部计划，同时返回内容哈希用于判断文件是否被外部修改
    pub fn read(&self) -> Result<(Db, String), String> {
        let path = self.path(PLANS_FILE);
        match fs::read(&path) {
            Ok(bytes) => {
                if bytes.iter().all(|b| b.is_ascii_whitespace()) {
                    return Ok((Db::default(), hash(&bytes)));
                }
                let db: Db = serde_json::from_slice(&bytes)
                    .map_err(|e| format!("解析 {} 失败: {e}", path.display()))?;
                Ok((db, hash(&bytes)))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((Db::default(), hash(&[]))),
            Err(e) => Err(format!("读取 {} 失败: {e}", path.display())),
        }
    }

    /// 加锁读取、修改并原子写回，f 返回 true 表示有变更
    pub fn mutate<F>(&self, f: F) -> Result<String, String>
    where
        F: FnOnce(&mut Db) -> bool,
    {
        let _guard = self.lock()?;
        let (mut db, _) = self.read()?;
        if !f(&mut db) {
            return Ok(String::new());
        }
        self.write(&db)
    }

    fn write(&self, db: &Db) -> Result<String, String> {
        let bytes = serde_json::to_vec_pretty(db).map_err(|e| format!("序列化数据失败: {e}"))?;
        self.write_atomic(&self.path(PLANS_FILE), &bytes)?;
        Ok(hash(&bytes))
    }

    /// 先写临时文件再重命名，保证跨平台原子替换
    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let tmp = path.with_extension(format!(
            "{}.tmp",
            path.extension().and_then(|e| e.to_str()).unwrap_or("tmp")
        ));
        {
            let mut f = fs::File::create(&tmp).map_err(|e| format!("写入临时文件失败: {e}"))?;
            f.write_all(bytes)
                .map_err(|e| format!("写入临时文件失败: {e}"))?;
            f.sync_all().map_err(|e| format!("同步临时文件失败: {e}"))?;
        }
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("替换 {} 失败: {e}", path.display())
        })
    }

    /// 读取本地节假日缓存，不存在时返回 None
    pub fn read_holidays(&self) -> Result<Option<Calendar>, String> {
        let path = self.path(HOLIDAYS_FILE);
        match fs::read(&path) {
            Ok(bytes) => {
                let cal: Calendar = serde_json::from_slice(&bytes)
                    .map_err(|e| format!("解析节假日缓存失败: {e}"))?;
                Ok(Some(cal))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("读取节假日缓存失败: {e}")),
        }
    }

    pub fn write_holidays(&self, cal: &Calendar) -> Result<(), String> {
        let bytes =
            serde_json::to_vec_pretty(cal).map_err(|e| format!("序列化节假日缓存失败: {e}"))?;
        let _guard = self.lock()?;
        self.write_atomic(&self.path(HOLIDAYS_FILE), &bytes)
    }

    /// 读取用户设置，文件不存在或非法时返回默认中文
    pub fn read_settings(&self) -> Settings {
        let Ok(bytes) = fs::read(self.path(SETTINGS_FILE)) else {
            return Settings::default();
        };
        match serde_json::from_slice::<Settings>(&bytes) {
            Ok(s) if s.language == "zh" || s.language == "en" => s,
            _ => Settings::default(),
        }
    }

    pub fn write_settings(&self, settings: &Settings) -> Result<(), String> {
        let bytes =
            serde_json::to_vec_pretty(settings).map_err(|e| format!("序列化设置失败: {e}"))?;
        let _guard = self.lock()?;
        self.write_atomic(&self.path(SETTINGS_FILE), &bytes)
    }

    /// 读取全部日志，跳过损坏的行
    pub fn read_logs(&self) -> Vec<LogEntry> {
        let Ok(bytes) = fs::read(self.path(LOGS_FILE)) else {
            return Vec::new();
        };
        String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(|line| serde_json::from_str::<LogEntry>(line.trim()).ok())
            .collect()
    }

    /// 读取最近 limit 条日志，limit=0 表示不限制
    pub fn tail_logs(&self, limit: usize) -> Vec<LogEntry> {
        let all = self.read_logs();
        if limit > 0 && all.len() > limit {
            all[all.len() - limit..].to_vec()
        } else {
            all
        }
    }

    /// 批量追加日志，并为每个提醒只保留最新的 MAX_LOGS_PER_PLAN 条
    pub fn append_logs(&self, entries: &[LogEntry]) -> Result<(), String> {
        if entries.is_empty() {
            return Ok(());
        }
        let _guard = self.lock()?;

        let mut all = self.read_logs();
        all.extend(entries.iter().cloned());

        let mut counts: HashMap<String, usize> = HashMap::new();
        for e in &all {
            *counts.entry(e.plan_id.clone()).or_insert(0) += 1;
        }
        let mut drop_counts: HashMap<String, usize> = HashMap::new();
        for (id, c) in &counts {
            if *c > MAX_LOGS_PER_PLAN {
                drop_counts.insert(id.clone(), c - MAX_LOGS_PER_PLAN);
            }
        }

        let mut out = String::new();
        if drop_counts.is_empty() {
            for e in entries {
                out.push_str(&serde_json::to_string(e).map_err(|err| err.to_string())?);
                out.push('\n');
            }
            return self.append_text(&self.path(LOGS_FILE), &out);
        }

        for e in &all {
            if let Some(n) = drop_counts.get_mut(&e.plan_id) {
                if *n > 0 {
                    *n -= 1;
                    continue;
                }
            }
            out.push_str(&serde_json::to_string(e).map_err(|err| err.to_string())?);
            out.push('\n');
        }
        self.write_atomic(&self.path(LOGS_FILE), out.as_bytes())
    }

    fn append_text(&self, path: &Path, text: &str) -> Result<(), String> {
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| format!("打开日志文件失败: {e}"))?;
        f.write_all(text.as_bytes())
            .map_err(|e| format!("写入日志失败: {e}"))
    }

    /// 目录创建的原子性实现跨平台文件锁；异常退出遗留的锁超过 1 分钟后自动清理
    fn lock(&self) -> Result<LockGuard, String> {
        let path = self.path(LOCK_DIR);
        let deadline = SystemTime::now() + Duration::from_secs(10);
        loop {
            match fs::create_dir(&path) {
                Ok(()) => return Ok(LockGuard { path }),
                Err(_) => {
                    if let Ok(meta) = fs::metadata(&path) {
                        if let Ok(modified) = meta.modified() {
                            if SystemTime::now()
                                .duration_since(modified)
                                .map(|d| d > Duration::from_secs(60))
                                .unwrap_or(false)
                            {
                                let _ = fs::remove_dir(&path);
                                continue;
                            }
                        }
                    }
                    if SystemTime::now() > deadline {
                        return Err(format!("等待数据文件锁超时: {}", path.display()));
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
    }
}

/// 轻量 FNV-1a 哈希，仅用于判断文件是否变化
fn hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
