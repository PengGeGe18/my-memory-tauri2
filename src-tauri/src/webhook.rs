use chrono::{DateTime, Local};
use serde_json::json;
use std::time::Duration;

pub const TYPE_AUTO: &str = "auto";
pub const TYPE_GENERIC: &str = "generic";
pub const TYPE_DINGTALK: &str = "dingtalk";
pub const TYPE_WECOM: &str = "wecom";
pub const TYPE_FEISHU: &str = "feishu";

/// 提醒消息
#[derive(Debug, Clone)]
pub struct Message {
    pub plan_id: String,
    pub title: String,
    pub content: String,
    pub time: DateTime<Local>,
    pub version: i64,
    pub version_count: i64,
}

impl Message {
    pub fn simple(title: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            plan_id: String::new(),
            title: title.into(),
            content: content.into(),
            time: Local::now(),
            version: 0,
            version_count: 0,
        }
    }
}

pub fn valid_type(kind: &str) -> bool {
    matches!(
        kind,
        TYPE_AUTO | TYPE_GENERIC | TYPE_DINGTALK | TYPE_WECOM | TYPE_FEISHU
    )
}

/// 校验 Webhook 地址：仅允许 http/https，且必须包含主机名
pub fn valid_url(url: &str) -> bool {
    let lower = url.trim().to_lowercase();
    let rest = match lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    {
        Some(rest) => rest,
        None => return false,
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && !host.contains(char::is_whitespace)
}

/// 根据地址自动识别 Webhook 类型
pub fn detect(url: &str) -> &'static str {
    let lower = url.to_lowercase();
    if lower.contains("dingtalk") {
        return TYPE_DINGTALK;
    }
    if lower.contains("qyapi.weixin.qq.com") || lower.contains("wecom") {
        return TYPE_WECOM;
    }
    if lower.contains("feishu") || lower.contains("larksuite") {
        return TYPE_FEISHU;
    }
    TYPE_GENERIC
}

/// 发送 Webhook 通知
pub fn send(url: &str, kind: &str, msg: &Message) -> Result<(), String> {
    let kind = if kind.is_empty() || kind == TYPE_AUTO {
        detect(url)
    } else {
        kind
    };
    let payload = build_payload(kind, msg);

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("创建请求客户端失败: {e}"))?;
    let resp = client
        .post(url)
        .header("Content-Type", "application/json")
        .body(payload)
        .send()
        .map_err(|e| format!("请求失败: {e}"))?;

    let status = resp.status();
    let body = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(format!("HTTP {}: {}", status.as_u16(), snippet(&body)));
    }

    // 钉钉/企业微信/飞书成功时返回 errcode/code = 0，非 0 视为失败
    if let Ok(probe) = serde_json::from_str::<serde_json::Value>(&body) {
        for key in ["errcode", "code"] {
            if let Some(code) = probe.get(key).and_then(|v| v.as_i64()) {
                if code != 0 {
                    return Err(format!("Webhook 返回错误: {}", snippet(&body)));
                }
            }
        }
    }
    Ok(())
}

fn build_payload(kind: &str, m: &Message) -> String {
    let text = build_text(m);
    match kind {
        TYPE_DINGTALK | TYPE_WECOM => json!({
            "msgtype": "text",
            "text": { "content": text }
        })
        .to_string(),
        TYPE_FEISHU => json!({
            "msg_type": "text",
            "content": { "text": text }
        })
        .to_string(),
        _ => json!({
            "title": m.title,
            "content": m.content,
            "text": text,
            "planId": m.plan_id,
            "time": m.time.to_rfc3339(),
            "version": m.version,
            "versionCount": m.version_count
        })
        .to_string(),
    }
}

fn build_text(m: &Message) -> String {
    let mut lines = vec![m.title.clone()];
    if !m.content.is_empty() {
        lines.push(m.content.clone());
    }
    lines.push(format!("提醒时间: {}", m.time.format("%Y-%m-%d %H:%M:%S")));
    if m.version_count > 0 {
        lines.push(format!("第 {} 次重复提醒", m.version_count));
    }
    lines.join("\n")
}

fn snippet(body: &str) -> String {
    let s = body.trim();
    let chars: Vec<char> = s.chars().collect();
    if chars.len() > 200 {
        format!("{}...", chars[..200].iter().collect::<String>())
    } else {
        s.to_string()
    }
}
