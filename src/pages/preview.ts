import { holidayEntries, previewEvents } from "../api";
import { calendarWeekdays, dateKey, monthTitle, t } from "../i18n";
import type { PreviewEvent } from "../types";
import { esc, icon, truncate } from "../util";

const RANGES = [7, 30, 90, 180];

function rangeLabel(days: number): string {
  switch (days) {
    case 7:
      return t("未来 1 周", "Next 7 days");
    case 30:
      return t("未来 1 月", "Next 30 days");
    case 90:
      return t("未来 3 月", "Next 90 days");
    default:
      return t("未来 6 月", "Next 6 months");
  }
}

function holidayShort(kind: string): string {
  if (kind === "班") return t("班", "W");
  return t("休", "R");
}

function isWeekend(date: Date): boolean {
  const day = date.getDay();
  return day === 0 || day === 6;
}

function dateOnly(date: Date): Date {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

function dayCell(
  date: Date,
  inRange: boolean,
  today: Date,
  grouped: Map<string, PreviewEvent[]>,
  holidays: Record<string, string>,
  titleLimit: number,
): string {
  const key = dateKey(date);
  const compact = key.replace(/-/g, "");
  const holiday = holidays[compact] ?? "";
  const rest = holiday === "休" || (!holiday && isWeekend(date));
  const work = holiday === "班";
  const events = inRange ? grouped.get(key) ?? [] : [];
  const classes = ["day-cell"];
  if (!inRange) classes.push("muted");
  else if (work) classes.push("work");
  else if (rest) classes.push("rest");

  const isToday = today.getTime() === date.getTime();
  const number = isToday
    ? `<span class="day-number today">${date.getDate()}</span>`
    : `<span class="day-number${!inRange ? " faded" : work ? " work" : rest ? " rest" : ""}">${date.getDate()}</span>`;

  const eventRows = events
    .map(
      (event) =>
        `<div class="event">${esc(event.time)} ${esc(truncate(event.title, titleLimit))}${
          event.count > 1 ? ` ×${event.count}` : ""
        }</div>`,
    )
    .join("");

  return `<div class="${classes.join(" ")}">
      <div class="day-head">${number}${holiday ? `<span class="holiday ${work ? "work" : "rest"}">${esc(holidayShort(holiday))}</span>` : ""}</div>
      ${eventRows}
    </div>`;
}

function weekView(
  now: Date,
  end: Date,
  grouped: Map<string, PreviewEvent[]>,
  holidays: Record<string, string>,
): string {
  const start = dateOnly(now);
  const names = calendarWeekdays();
  const cells = Array.from({ length: 7 }, (_, i) => {
    const day = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i);
    const inRange = day <= end;
    return `<div class="week-col">
        <div class="week-col-head">${esc(names[i])} ${String(day.getMonth() + 1).padStart(2, "0")}-${String(
          day.getDate(),
        ).padStart(2, "0")}</div>
        ${dayCell(day, inRange, start, grouped, holidays, 8)}
      </div>`;
  }).join("");

  return `<div class="card">
      <div class="card-title"><span class="dot"></span>${esc(t("未来 1 周", "Next 7 days"))}</div>
      <div class="week-grid">${cells}</div>
    </div>`;
}

function monthViews(
  now: Date,
  end: Date,
  grouped: Map<string, PreviewEvent[]>,
  holidays: Record<string, string>,
): string {
  const today = dateOnly(now);
  const endDay = dateOnly(end);
  const names = calendarWeekdays();
  const head = names.map((name) => `<div class="week-head">${esc(name)}</div>`).join("");
  const out: string[] = [];

  let cursor = new Date(today.getFullYear(), today.getMonth(), 1);
  while (cursor <= endDay) {
    const month = cursor;
    const blanks = (month.getDay() + 6) % 7;
    const daysInMonth = new Date(month.getFullYear(), month.getMonth() + 1, 0).getDate();
    const cells: string[] = [];
    for (let i = 0; i < blanks; i += 1) cells.push('<div class="day-cell blank"></div>');
    for (let day = 1; day <= daysInMonth; day += 1) {
      const date = new Date(month.getFullYear(), month.getMonth(), day);
      const inRange = date >= today && date <= endDay;
      cells.push(dayCell(date, inRange, today, grouped, holidays, 6));
    }
    out.push(`<div class="card">
        <div class="card-title"><span class="dot"></span>${esc(monthTitle(month))}</div>
        <div class="month-grid week-head-row">${head}</div>
        <div class="month-grid">${cells.join("")}</div>
      </div>`);
    cursor = new Date(month.getFullYear(), month.getMonth() + 1, 1);
  }
  return out.join("");
}

export async function renderPreview(host: HTMLElement) {
  let days = 30;

  const render = async () => {
    let events: PreviewEvent[] = [];
    let holidays: Record<string, string> = {};
    try {
      [events, holidays] = await Promise.all([previewEvents(days), holidayEntries()]);
    } catch (err) {
      host.innerHTML = `<div class="card error-text">${esc(String(err))}</div>`;
      return;
    }

    const grouped = new Map<string, PreviewEvent[]>();
    for (const event of events) {
      const list = grouped.get(event.date);
      if (list) list.push(event);
      else grouped.set(event.date, [event]);
    }

    const now = new Date();
    const end = new Date(now.getFullYear(), now.getMonth(), now.getDate() + days);
    const body = days <= 7 ? weekView(now, end, grouped, holidays) : monthViews(now, end, grouped, holidays);
    const empty =
      events.length === 0
        ? `<div class="empty-hint" style="margin-bottom:12px">${esc(
            t("所选范围内没有已启用的提醒。", "No active reminders in this range."),
          )}</div>`
        : "";

    host.innerHTML = `
      <div class="toolbar-row">
        <div class="legend">
          <span class="legend-item"><span class="legend-dot event"></span>${esc(t("提醒", "Reminder"))}</span>
          <span class="legend-item"><span class="legend-dot rest"></span>${esc(t("法定休息（休）", "Holiday (Rest)"))}</span>
          <span class="legend-item"><span class="legend-dot work"></span>${esc(t("调休上班（班）", "Adjusted workday"))}</span>
        </div>
        <span class="spacer"></span>
        <div class="segmented">
          ${RANGES.map(
            (option) =>
              `<button data-days="${option}" class="${option === days ? "active" : ""}">${esc(
                rangeLabel(option),
              )}</button>`,
          ).join("")}
        </div>
        <button id="btn-preview-refresh">${icon("refresh", 16)}<span>${esc(t("刷新", "Refresh"))}</span></button>
      </div>
      <div class="scroll">
        ${empty}
        ${body}
      </div>`;

    host.querySelectorAll<HTMLButtonElement>(".segmented button").forEach((btn) => {
      btn.addEventListener("click", () => {
        const next = Number(btn.dataset.days);
        if (Number.isFinite(next) && next !== days) {
          days = next;
          void render();
        }
      });
    });
    host.querySelector("#btn-preview-refresh")!.addEventListener("click", () => void render());
  };

  await render();
}
