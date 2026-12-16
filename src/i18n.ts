let lang = "zh";

export interface Choice {
  key: string;
  title: string;
}

export const getLang = () => lang;
export const isEn = () => lang === "en";

export function setLang(next: string) {
  lang = next === "en" ? "en" : "zh";
}

/** 按当前语言返回文案 */
export const t = (zh: string, en: string) => (lang === "en" ? en : zh);

export function cycleChoices(): Choice[] {
  if (isEn()) {
    return [
      { key: "workday", title: "Workday" },
      { key: "sixday", title: "6-day week" },
      { key: "small_week", title: "Biweekly (small week)" },
      { key: "big_week", title: "Biweekly (big week)" },
      { key: "year", title: "Year" },
      { key: "month", title: "Month" },
      { key: "week", title: "Week" },
      { key: "day", title: "Day" },
      { key: "hour", title: "Hour" },
      { key: "minute", title: "Minute" },
    ];
  }
  return [
    { key: "workday", title: "工作日" },
    { key: "sixday", title: "单休（周一至周六）" },
    { key: "small_week", title: "大小周（本周小周：本周周一至周六）" },
    { key: "big_week", title: "大小周（本周大周：本周周一至周五）" },
    { key: "year", title: "年" },
    { key: "month", title: "月" },
    { key: "week", title: "周" },
    { key: "day", title: "日" },
    { key: "hour", title: "小时" },
    { key: "minute", title: "分钟" },
  ];
}

export function repeatChoices(): Choice[] {
  if (isEn()) {
    return [
      { key: "hour", title: "Hour" },
      { key: "min30", title: "30 min" },
      { key: "min10", title: "10 min" },
      { key: "min5", title: "5 min" },
      { key: "minute", title: "1 min" },
    ];
  }
  return [
    { key: "hour", title: "小时" },
    { key: "min30", title: "30分钟" },
    { key: "min10", title: "10分钟" },
    { key: "min5", title: "5分钟" },
    { key: "minute", title: "1分钟" },
  ];
}

export function webhookTypeChoices(): Choice[] {
  if (isEn()) {
    return [
      { key: "auto", title: "Auto detect" },
      { key: "generic", title: "Generic" },
      { key: "dingtalk", title: "DingTalk" },
      { key: "wecom", title: "WeCom" },
      { key: "feishu", title: "Feishu" },
    ];
  }
  return [
    { key: "auto", title: "自动识别" },
    { key: "generic", title: "通用" },
    { key: "dingtalk", title: "钉钉" },
    { key: "wecom", title: "企业微信" },
    { key: "feishu", title: "飞书" },
  ];
}

export function cycleTitle(key?: string): string {
  if (!key) return "";
  const found = cycleChoices().find((c) => c.key === key) ?? repeatChoices().find((c) => c.key === key);
  return found?.title ?? key;
}

export function webhookTypeLabel(key: string): string {
  return webhookTypeChoices().find((c) => c.key === key)?.title ?? key;
}

export function labelOf(choices: Choice[], key: string): string {
  return choices.find((c) => c.key === key)?.title ?? key;
}

const WEEKDAYS_ZH = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
const WEEKDAYS_EN = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

export function weekdayName(date: Date): string {
  return (isEn() ? WEEKDAYS_EN : WEEKDAYS_ZH)[date.getDay()];
}

/** 日历表头（周一开头） */
export function calendarWeekdays(): string[] {
  return isEn()
    ? ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
    : ["一", "二", "三", "四", "五", "六", "日"];
}

export function monthTitle(date: Date): string {
  if (isEn()) {
    return date.toLocaleString("en-US", { month: "long", year: "numeric" });
  }
  return `${date.getFullYear()} 年 ${String(date.getMonth() + 1).padStart(2, "0")} 月`;
}

const pad = (n: number) => String(n).padStart(2, "0");

/** 2026-12-15 09:00 周二 */
export function formatDateTime(iso?: string | null): string {
  if (!iso) return "—";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "—";
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(
    date.getHours(),
  )}:${pad(date.getMinutes())} ${weekdayName(date)}`;
}

/** 12-15 09:00 */
export function formatShort(iso?: string | null): string {
  if (!iso) return "—";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "—";
  return `${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(
    date.getMinutes(),
  )}`;
}

export function dateKey(date: Date): string {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}
