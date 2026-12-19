use chrono::{DateTime, Local};
use serde_json::json;
use std::time::Duration;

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

/// 校验请求体模板：允许为空（使用默认 JSON），非空时必须是合法 JSON
pub fn validate_template(template: &str) -> Result<(), String> {
    if template.trim().is_empty() {
        return Ok(());
    }
    serde_json::from_str::<serde_json::Value>(template)
        .map(|_| ())
        .map_err(|e| format!("请求体模板不是合法 JSON: {e}"))
}

/// 用消息内容替换模板变量，变量值按 JSON 字符串转义
pub fn render_template(template: &str, m: &Message) -> String {
    template
        .replace("{{title}}", &json_escape(&m.title))
        .replace("{{content}}", &json_escape(&m.content))
        .replace(
            "{{time}}",
            &json_escape(&m.time.format("%Y-%m-%d %H:%M:%S").to_string()),
        )
}

fn json_escape(value: &str) -> String {
    let quoted = serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string());
    quoted[1..quoted.len().saturating_sub(1)].to_string()
}

/// 发送 Webhook 通知
pub fn send(url: &str, template: &str, msg: &Message) -> Result<(), String> {
    let body = if template.trim().is_empty() {
        default_body(msg)
    } else {
        render_template(template, msg)
    };
    validate_template(&body)?;

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("创建请求客户端失败: {e}"))?;
    let resp = client
        .post(url)
        .header("Content-Type", "application/json")
        .body(body)
        .send()
        .map_err(|e| format!("请求失败: {e}"))?;

    let status = resp.status();
    let body = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(format!("HTTP {}: {}", status.as_u16(), snippet(&body)));
    }

    // 钉钉/企业微信用 errcode=0 表示成功；飞书用 code=0，Bark 用 code=200
    if let Ok(probe) = serde_json::from_str::<serde_json::Value>(&body) {
        if let Some(code) = probe.get("errcode").and_then(|v| v.as_i64()) {
            if code != 0 {
                return Err(format!("Webhook 返回错误: {}", snippet(&body)));
            }
        }
        if let Some(code) = probe.get("code").and_then(|v| v.as_i64()) {
            if code != 0 && code != 200 {
                return Err(format!("Webhook 返回错误: {}", snippet(&body)));
            }
        }
    }
    Ok(())
}

/// 未配置模板时的默认请求体
fn default_body(m: &Message) -> String {
    json!({
        "title": m.title,
        "content": m.content,
        "text": build_text(m),
        "planId": m.plan_id,
        "time": m.time.to_rfc3339(),
        "version": m.version,
        "versionCount": m.version_count
    })
    .to_string()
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
