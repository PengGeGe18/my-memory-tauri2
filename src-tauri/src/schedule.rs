use crate::holiday::Calendar;
use crate::model::{
    is_weekday_cycle, Plan, CYCLE_BIG_WEEK, CYCLE_DAY, CYCLE_DAY2, CYCLE_HOUR, CYCLE_MINUTE,
    CYCLE_MONTH, CYCLE_MONTH2, CYCLE_SIXDAY, CYCLE_SMALL_WEEK, CYCLE_WEEK, CYCLE_WEEK2,
    CYCLE_WORKDAY, CYCLE_YEAR, REPEAT_MIN10, REPEAT_MIN30, REPEAT_MIN5,
};
use chrono::{DateTime, Datelike, Duration, Local, Months, NaiveDate, Weekday};

/// 一周最多 7 天，按天推进的上限
const MAX_DAY_STEPS: i64 = 4000;

/// 计算首个主提醒时间（不早于 startTime，且符合法定节假日与工作日规则）
pub fn first_main(p: &Plan, cal: Option<&Calendar>) -> DateTime<Local> {
    let mut cur = p.start_time;
    if is_weekday_cycle(&p.cycle) {
        let mut i = 0;
        while i < MAX_DAY_STEPS && !is_work_day(p, cur.date_naive(), cal) {
            cur = cur + Duration::days(1);
            i += 1;
        }
    }
    cur
}

/// 当前待触发的一次提醒时间（主提醒 + 已额外提醒次数 * 重复间隔）
pub fn occurrence(p: &Plan) -> DateTime<Local> {
    let mut t = p.main_time;
    for _ in 0..p.version_count.max(0) {
        t = add_cycle(t, &p.repeat_type, 1);
    }
    t
}

/// 按周期推进时间
pub fn add_cycle(t: DateTime<Local>, cycle: &str, num: i64) -> DateTime<Local> {
    let n = num.max(1);
    match cycle {
        CYCLE_YEAR => add_months(t, n * 12),
        CYCLE_MONTH => add_months(t, n),
        CYCLE_MONTH2 => add_months(t, n * 2),
        CYCLE_WEEK => t + Duration::days(n * 7),
        CYCLE_WEEK2 => t + Duration::days(n * 14),
        CYCLE_DAY => t + Duration::days(n),
        CYCLE_DAY2 => t + Duration::days(n * 2),
        CYCLE_HOUR => t + Duration::hours(n),
        CYCLE_MINUTE => t + Duration::minutes(n),
        REPEAT_MIN30 => t + Duration::minutes(n * 30),
        REPEAT_MIN10 => t + Duration::minutes(n * 10),
        REPEAT_MIN5 => t + Duration::minutes(n * 5),
        _ => t,
    }
}

fn add_months(t: DateTime<Local>, n: i64) -> DateTime<Local> {
    let months = n.unsigned_abs().min(u32::MAX as u64) as u32;
    let months = Months::new(months);
    let adjusted = t
        .checked_add_months(months)
        .unwrap_or_else(|| t + Duration::days(n.max(1) * 30));
    adjusted
}

/// 计算严格晚于 after 的下一个主提醒时间
pub fn next_main(
    p: &Plan,
    after: DateTime<Local>,
    cal: Option<&Calendar>,
) -> Result<DateTime<Local>, String> {
    let mut cur = p.main_time;

    if is_weekday_cycle(&p.cycle) {
        for _ in 0..MAX_DAY_STEPS {
            cur = cur + Duration::days(1);
            if is_work_day(p, cur.date_naive(), cal) && cur > after {
                return Ok(cur);
            }
        }
        return Err("计算下一次提醒时间失败：超出最大天数".to_string());
    }

    // 时分周期用固定步长快速跳过，避免长时间停机后大量循环
    if let Some(step) = fixed_step(&p.cycle, p.cycle_num) {
        if after > cur {
            let steps = after.signed_duration_since(cur).num_seconds() / step.num_seconds() + 1;
            cur = cur + Duration::seconds(steps * step.num_seconds());
        } else {
            cur = cur + step;
        }
        return Ok(cur);
    }

    for _ in 0..200000 {
        cur = add_cycle(cur, &p.cycle, p.cycle_num);
        if cur > after {
            return Ok(cur);
        }
    }
    Err("计算下一次提醒时间失败".to_string())
}

/// 推进一步：先补足额外提醒，再进入下一个主提醒版本
pub fn advance_one(p: &mut Plan, cal: Option<&Calendar>) -> Result<(), String> {
    if p.finished {
        return Ok(());
    }
    if p.version_count < p.repeat_num {
        p.version_count += 1;
        return Ok(());
    }

    // 下一个主提醒必须晚于刚触发的这一次提醒，避免与额外提醒时间重合
    let last = occurrence(p);
    p.version += 1;
    p.version_count = 0;

    let next = next_main(p, last, cal)?;
    p.main_time = next;
    if let Some(stop) = p.stop_time {
        if next > stop {
            p.finished = true;
        }
    }
    Ok(())
}

/// 跳过早于 after 的历史提醒，返回跳过次数
pub fn fast_forward(
    p: &mut Plan,
    after: DateTime<Local>,
    cal: Option<&Calendar>,
) -> Result<i64, String> {
    let mut n = 0;
    while !p.finished && n < 1_000_000 {
        if occurrence(p) >= after {
            return Ok(n);
        }
        advance_one(p, cal)?;
        n += 1;
    }
    Ok(n)
}

/// 遍历 [from, to] 区间内的提醒时间；f 返回 false 时提前结束
pub fn iterate<F>(
    p: &Plan,
    from: DateTime<Local>,
    to: DateTime<Local>,
    cal: Option<&Calendar>,
    max_steps: i64,
    mut f: F,
) where
    F: FnMut(DateTime<Local>) -> bool,
{
    let mut c = p.clone();
    if c.finished || c.main_time.timestamp() == 0 || to < from {
        return;
    }
    let limit = if max_steps <= 0 { 1_000_000 } else { max_steps };
    let mut i = 0;
    while i < limit && !c.finished {
        let occ = occurrence(&c);
        if occ > to {
            return;
        }
        if occ >= from && !f(occ) {
            return;
        }
        if advance_one(&mut c, cal).is_err() {
            return;
        }
        i += 1;
    }
}

/// 节假日数据更新后，把落在休息日的主提醒顺延到下一个工作日
pub fn reschedule(p: &mut Plan, cal: Option<&Calendar>) {
    if !is_weekday_cycle(&p.cycle) || p.finished || p.main_time.timestamp() == 0 {
        return;
    }
    let mut i = 0;
    while i < MAX_DAY_STEPS && !is_work_day(p, p.main_time.date_naive(), cal) {
        p.main_time = p.main_time + Duration::days(1);
        i += 1;
    }
    if let Some(stop) = p.stop_time {
        if p.main_time > stop {
            p.finished = true;
        }
    }
}

/// 判断某天是否属于该计划的工作日；法定节假日优先（休=休息，班=上班）
fn is_work_day(p: &Plan, day: NaiveDate, cal: Option<&Calendar>) -> bool {
    if let Some(cal) = cal {
        if cal.is_rest(day) {
            return false;
        }
        if cal.is_work(day) {
            return true;
        }
    }
    let wd = day.weekday();
    match p.cycle.as_str() {
        CYCLE_WORKDAY => matches!(
            wd,
            Weekday::Mon | Weekday::Tue | Weekday::Wed | Weekday::Thu | Weekday::Fri
        ),
        CYCLE_SIXDAY => !matches!(wd, Weekday::Sun),
        CYCLE_SMALL_WEEK | CYCLE_BIG_WEEK => {
            if wd == Weekday::Sun {
                return false;
            }
            if wd != Weekday::Sat {
                return true;
            }
            // 周六是否上班由「距离起始周相差几周」的奇偶决定
            let weeks = (day_number(start_of_week(day))
                - day_number(start_of_week(p.start_time.date_naive())))
                / 7;
            let even = weeks % 2 == 0;
            if p.cycle == CYCLE_SMALL_WEEK {
                even
            } else {
                !even
            }
        }
        _ => false,
    }
}

/// 返回所在周的周一
fn start_of_week(t: NaiveDate) -> NaiveDate {
    t - Duration::days(t.weekday().num_days_from_monday() as i64)
}

fn day_number(t: NaiveDate) -> i64 {
    t.num_days_from_ce() as i64
}

fn fixed_step(cycle: &str, num: i64) -> Option<Duration> {
    let n = num.max(1);
    match cycle {
        CYCLE_HOUR => Some(Duration::hours(n)),
        CYCLE_MINUTE => Some(Duration::minutes(n)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(cycle: &str, num: i64) -> Plan {
        let start = Local::now().date_naive().and_hms_opt(9, 0, 0).unwrap();
        let start = start.and_local_timezone(Local).unwrap();
        Plan {
            id: "test".into(),
            title: "test".into(),
            content: String::new(),
            enabled: true,
            finished: false,
            cycle: cycle.into(),
            cycle_num: num,
            repeat_num: 0,
            repeat_type: String::new(),
            start_time: start,
            stop_time: None,
            webhook_id: String::new(),
            webhook: String::new(),
            webhook_content: String::new(),
            main_time: start,
            version: 1,
            version_count: 0,
            created_at: start,
            updated_at: start,
        }
    }

    #[test]
    fn workday_skips_weekend() {
        // 2026-12-18 是周五，下一次主提醒应跳到周一 12-21
        let start = NaiveDate::from_ymd_opt(2026, 12, 18)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap()
            .and_local_timezone(Local)
            .unwrap();
        let mut p = plan(CYCLE_WORKDAY, 1);
        p.start_time = start;
        p.main_time = start;
        let next = next_main(&p, start, None).unwrap();
        assert_eq!(
            next.date_naive(),
            NaiveDate::from_ymd_opt(2026, 12, 21).unwrap()
        );
    }

    #[test]
    fn extra_reminders_before_next_main() {
        let mut p = plan(CYCLE_DAY, 1);
        p.repeat_num = 2;
        p.repeat_type = REPEAT_MIN30.into();
        let first = occurrence(&p);
        advance_one(&mut p, None).unwrap();
        assert_eq!(occurrence(&p), first + Duration::minutes(30));
        advance_one(&mut p, None).unwrap();
        assert_eq!(occurrence(&p), first + Duration::minutes(60));
        advance_one(&mut p, None).unwrap();
        assert_eq!(p.version_count, 0);
        assert_eq!(p.version, 2);
        assert_eq!(p.main_time, first + Duration::days(1));
    }

    #[test]
    fn fast_forward_skips_missed_occurrences() {
        let mut p = plan(CYCLE_HOUR, 1);
        let now = p.main_time + Duration::hours(5) + Duration::minutes(10);
        let skipped = fast_forward(&mut p, now, None).unwrap();
        assert_eq!(skipped, 6);
        assert!(occurrence(&p) > now);
    }
}
