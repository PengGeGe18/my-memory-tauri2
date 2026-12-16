use chrono::{DateTime, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

/// 苹果 iCloud 中国法定节假日日历
pub const DEFAULT_URL: &str = "https://calendars.icloud.com/holiday/cn_zh.ics";

pub const KIND_REST: &str = "休";
pub const KIND_WORK: &str = "班";

/// 法定节假日日历，key 为 yyyymmdd
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Calendar {
    #[serde(default)]
    pub source: String,
    pub updated_at: DateTime<Local>,
    #[serde(default)]
    pub entries: HashMap<String, String>,
}

impl Calendar {
    pub fn new(source: String, entries: HashMap<String, String>) -> Self {
        Self {
            source,
            updated_at: Local::now(),
            entries,
        }
    }

    pub fn count(&self) -> usize {
        self.entries.len()
    }

    /// 获取某天的类型（"休" / "班"）
    pub fn get(&self, day: NaiveDate) -> &str {
        self.entries
            .get(&day.format("%Y%m%d").to_string())
            .map(|s| s.as_str())
            .unwrap_or("")
    }

    pub fn is_rest(&self, day: NaiveDate) -> bool {
        self.get(day) == KIND_REST
    }

    pub fn is_work(&self, day: NaiveDate) -> bool {
        self.get(day) == KIND_WORK
    }
}

/// 从网络拉取并解析节假日日历
pub fn download(url: &str) -> Result<Calendar, String> {
    let url = if url.is_empty() { DEFAULT_URL } else { url };
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("Mozilla/5.0 (compatible; my-memory/0.1)")
        .build()
        .map_err(|e| format!("创建请求客户端失败: {e}"))?;
    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("请求节假日数据失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("节假日数据返回 HTTP {}", resp.status().as_u16()));
    }
    let body = resp
        .text()
        .map_err(|e| format!("读取节假日数据失败: {e}"))?;
    let entries = parse_ics(&body)?;
    if entries.is_empty() {
        return Err("节假日数据为空".to_string());
    }
    Ok(Calendar::new(url.to_string(), entries))
}

/// 解析 ICS 日历中带（休）/（班）的事件
pub fn parse_ics(text: &str) -> Result<HashMap<String, String>, String> {
    // 行折叠还原：以空格或制表符开头的行是上一行的续行
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        if raw.is_empty() {
            continue;
        }
        let first = raw.as_bytes()[0];
        if (first == b' ' || first == b'\t') && !lines.is_empty() {
            let last = lines.last_mut().unwrap();
            last.push_str(raw.trim_start_matches([' ', '\t']));
            continue;
        }
        lines.push(raw.to_string());
    }

    let mut entries = HashMap::new();
    let mut in_event = false;
    let mut summary = String::new();
    let mut start = String::new();
    let mut end = String::new();

    let mut flush = |summary: &str, start: &str, end: &str| {
        if summary.is_empty() || start.is_empty() {
            return;
        }
        let kind = if summary.contains("（休）") || summary.contains("(休)") {
            KIND_REST
        } else if summary.contains("（班）") || summary.contains("(班)") {
            KIND_WORK
        } else {
            return;
        };
        let Some(s) = parse_date(start) else { return };
        entries.insert(s.format("%Y%m%d").to_string(), kind.to_string());
        // DTEND 为结束日（不含），逐天标记区间内的日期
        if let Some(e) = parse_date(end) {
            let mut d = s + chrono::Duration::days(1);
            while d < e {
                entries.insert(d.format("%Y%m%d").to_string(), kind.to_string());
                d = d + chrono::Duration::days(1);
            }
        }
    };

    for raw in lines {
        let line = raw.trim();
        let upper = line.to_uppercase();
        if upper == "BEGIN:VEVENT" {
            in_event = true;
            summary.clear();
            start.clear();
            end.clear();
            continue;
        }
        if upper == "END:VEVENT" {
            flush(&summary, &start, &end);
            in_event = false;
            continue;
        }
        if !in_event {
            continue;
        }
        let Some((name, value)) = split_property(line) else {
            continue;
        };
        match name.to_uppercase().as_str() {
            "SUMMARY" => summary = unescape(&value),
            "DTSTART" => start = value,
            "DTEND" => end = value,
            _ => {}
        }
    }
    Ok(entries)
}

/// 拆分 "NAME;PARAM=VALUE:VALUE"
fn split_property(line: &str) -> Option<(String, String)> {
    let idx = line.find(':')?;
    let mut head = &line[..idx];
    let value = line[idx + 1..].trim().to_string();
    if let Some(i) = head.find(';') {
        head = &head[..i];
    }
    Some((head.trim().to_string(), value))
}

/// 解析 DTSTART/DTEND 中的日期，兼容 20260101 与 20260101T000000Z
fn parse_date(v: &str) -> Option<NaiveDate> {
    let v = v.trim();
    if v.len() < 8 {
        return None;
    }
    NaiveDate::parse_from_str(&v[..8], "%Y%m%d").ok()
}

fn unescape(s: &str) -> String {
    s.replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\n", " ")
        .replace("\\N", " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rest_and_work_events() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:元旦（休）\r\nDTSTART;VALUE=DATE:20260101\r\nDTEND;VALUE=DATE:20260104\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:调休（班）\r\nDTSTART;VALUE=DATE:20260104\r\nDTEND;VALUE=DATE:20260105\r\nEND:VEVENT\r\nEND:VCALENDAR";
        let entries = parse_ics(ics).unwrap();
        assert_eq!(entries.get("20260101").map(String::as_str), Some("休"));
        assert_eq!(entries.get("20260103").map(String::as_str), Some("休"));
        assert_eq!(entries.get("20260104").map(String::as_str), Some("班"));
        assert_eq!(entries.get("20260105"), None);
    }
}
