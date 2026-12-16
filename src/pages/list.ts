import { ask, message } from "@tauri-apps/plugin-dialog";
import { deletePlan, listPlans, reorderPlans, testWebhook, togglePlan } from "../api";
import { go, toast } from "../app";
import { cycleTitle, formatDateTime, t } from "../i18n";
import type { LogEntry, Plan, PlanView } from "../types";
import { esc, icon, tileColor, truncate } from "../util";

const expanded = new Set<string>();

const WEEKDAY_CYCLES = ["workday", "sixday", "small_week", "big_week"];

function isWeekdayCycle(cycle: string): boolean {
  return WEEKDAY_CYCLES.includes(cycle);
}

function statusOf(plan: Plan): { label: string; cls: string } {
  if (plan.finished) return { label: t("已结束", "Finished"), cls: "orange" };
  if (!plan.enabled) return { label: t("已停用", "Disabled"), cls: "gray" };
  return { label: t("启用中", "Active"), cls: "green" };
}

function cycleLine(plan: Plan): string {
  const name = isWeekdayCycle(plan.cycle)
    ? cycleTitle(plan.cycle)
    : `${cycleTitle(plan.cycle)} × ${Math.max(1, plan.cycleNum)}`;
  const extra =
    plan.repeatNum > 0
      ? t(
          `额外提醒 ${plan.repeatNum} 次 / ${cycleTitle(plan.repeatType)}`,
          `Extra ${plan.repeatNum} × ${cycleTitle(plan.repeatType)}`,
        )
      : t("额外提醒 无", "No extra reminders");
  let line = t(`周期  ${name}    ·    ${extra}`, `Cycle  ${name}    ·    ${extra}`);
  if (plan.webhook) line += `    ·    ${t("Webhook 已配置", "Webhook configured")}`;
  return line;
}

function occurLabel(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "—";
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(date.getMonth() + 1)}-${p(date.getDate())} ${p(date.getHours())}:${p(date.getMinutes())}`;
}

function logRow(entry: LogEntry): string {
  const status = entry.missed
    ? { label: t("已跳过", "Skipped"), cls: "muted" }
    : !entry.ok
      ? { label: t("失败", "Failed"), cls: "red" }
      : { label: t("成功", "OK"), cls: "green" };
  const channel =
    entry.channel === "webhook"
      ? "Webhook"
      : entry.channel === "system"
        ? t("系统通知", "System")
        : t("控制台", "Console");
  const error = entry.error ? `<span class="log-error">${esc(truncate(entry.error, 40))}</span>` : "";
  return `<div class="log-row">
      <span class="log-dot ${status.cls}"></span>
      <span class="log-status ${status.cls}">${esc(status.label)}</span>
      <span class="log-time">${esc(occurLabel(entry.occurTime))}</span>
      <span class="log-channel">${esc(channel)}</span>
      ${error}
    </div>`;
}

function logSection(planId: string, logs: LogEntry[]): string {
  const isExpanded = expanded.has(planId);
  const visible = isExpanded ? logs : logs.slice(0, 5);
  const rows =
    logs.length === 0
      ? `<div class="log-empty">${esc(
          t("暂无通知记录，提醒触发后会显示在这里", "No notifications yet. They appear here once triggered."),
        )}</div>`
      : visible.map(logRow).join("");
  const toggle =
    logs.length > 5
      ? `<button class="link" data-action="expand">${esc(
          isExpanded ? t("收起", "Collapse") : t(`展开全部 (${logs.length})`, `Show all (${logs.length})`),
        )}</button>`
      : "";
  return `<div class="logs">
      <div class="logs-head">
        <span>${esc(t(`通知记录 ${logs.length} 条`, `${logs.length} notifications`))}</span>
        ${toggle}
      </div>
      ${rows}
    </div>`;
}

function planCard(view: PlanView, index: number): string {
  const { plan } = view;
  const status = statusOf(plan);
  const next = plan.finished ? "—" : formatDateTime(view.nextTime);
  const toggleLabel = plan.finished
    ? t("重新启用", "Restart")
    : plan.enabled
      ? t("停用", "Pause")
      : t("启用", "Resume");
  const toggleIcon = plan.enabled && !plan.finished ? "pause" : "play";

  return `<article class="card plan-card" draggable="true" data-id="${esc(plan.id)}">
      <div class="plan-head">
        <div class="drag-handle" title="${esc(t("拖动排序", "Drag to reorder"))}">≡</div>
        <div class="tile" style="background:${tileColor(index)}">◷</div>
        <div class="plan-main">
          <h3 class="plan-title">${esc(plan.title)}</h3>
          <div class="plan-next">${esc(t("下次提醒  ", "Next  "))}${esc(next)}</div>
          <div class="plan-cycle">${esc(cycleLine(plan))}</div>
        </div>
        <div class="plan-actions">
          <span class="pill ${status.cls}"><span class="dot"></span>${esc(status.label)}</span>
          <button data-action="test">${icon("send", 16)}<span>${esc(t("测试", "Test"))}</span></button>
          <button data-action="toggle">${icon(toggleIcon, 16)}<span>${esc(toggleLabel)}</span></button>
          <button class="danger" data-action="delete">${icon("trash", 16)}<span>${esc(t("删除", "Delete"))}</span></button>
        </div>
      </div>
      <div class="divider"></div>
      ${logSection(plan.id, view.logs)}
    </article>`;
}

function emptyState(): string {
  return `<div class="empty">
      <div class="empty-title">${esc(t("暂无提醒计划", "No reminders yet"))}</div>
      <div class="empty-hint">${esc(
        t("点击右下角「新增提醒」创建第一条提醒", 'Click "New Reminder" at the bottom right to create one'),
      )}</div>
    </div>`;
}

export async function renderList(host: HTMLElement) {
  let views: PlanView[];
  try {
    views = await listPlans();
  } catch (err) {
    host.innerHTML = `<div class="card error-text">${esc(String(err))}</div>`;
    return;
  }

  host.innerHTML = `
    <div class="scroll" id="list-scroll">
      ${views.length === 0 ? emptyState() : views.map(planCard).join("")}
    </div>
    <div class="footer">
      <button id="btn-refresh">${icon("refresh", 16)}<span>${esc(t("刷新", "Refresh"))}</span></button>
      <span class="spacer"></span>
      <button id="btn-add" class="primary">${icon("plus", 16)}<span>${esc(t("新增提醒", "New Reminder"))}</span></button>
    </div>`;

  host.querySelector("#btn-refresh")!.addEventListener("click", () => void renderList(host));
  host.querySelector("#btn-add")!.addEventListener("click", () => go("create"));

  const scroll = host.querySelector<HTMLElement>("#list-scroll")!;

  scroll.addEventListener("click", async (event) => {
    const btn = (event.target as HTMLElement).closest<HTMLButtonElement>("button[data-action]");
    if (!btn) return;
    const card = btn.closest<HTMLElement>(".plan-card");
    const view = views.find((v) => v.plan.id === card?.dataset.id);
    if (!view) return;
    const { plan } = view;

    try {
      switch (btn.dataset.action) {
        case "expand": {
          if (expanded.has(plan.id)) expanded.delete(plan.id);
          else expanded.add(plan.id);
          await renderList(host);
          break;
        }
        case "toggle": {
          await togglePlan(plan.id);
          await renderList(host);
          break;
        }
        case "test": {
          if (!plan.webhook) {
            await message(t("该提醒没有配置 Webhook", "This reminder has no webhook"), {
              title: t("未配置", "Not configured"),
              kind: "info",
            });
            return;
          }
          await testWebhook(plan.webhook, plan.webhookType || "auto");
          toast(t("Webhook 测试消息已发送", "Test webhook message sent"));
          break;
        }
        case "delete": {
          const ok = await ask(
            t(`确定删除「${plan.title}」？`, `Delete "${plan.title}"?`),
            { title: t("删除提醒", "Delete reminder"), kind: "warning" },
          );
          if (!ok) return;
          await deletePlan(plan.id);
          await renderList(host);
          break;
        }
      }
    } catch (err) {
      await message(String(err), { title: t("操作失败", "Action failed"), kind: "error" });
    }
  });

  // 拖动排序
  let dragId: string | null = null;
  scroll.querySelectorAll<HTMLElement>(".plan-card").forEach((card) => {
    card.addEventListener("dragstart", () => {
      dragId = card.dataset.id ?? null;
      card.classList.add("dragging");
    });
    card.addEventListener("dragend", () => {
      card.classList.remove("dragging");
      scroll.querySelectorAll(".drag-over").forEach((el) => el.classList.remove("drag-over"));
    });
    card.addEventListener("dragover", (event) => {
      event.preventDefault();
      if (card.dataset.id !== dragId) card.classList.add("drag-over");
    });
    card.addEventListener("dragleave", () => card.classList.remove("drag-over"));
    card.addEventListener("drop", async (event) => {
      event.preventDefault();
      card.classList.remove("drag-over");
      const targetId = card.dataset.id;
      if (!dragId || !targetId || dragId === targetId) return;
      const ids = views.map((v) => v.plan.id);
      const from = ids.indexOf(dragId);
      const to = ids.indexOf(targetId);
      if (from < 0 || to < 0) return;
      ids.splice(to, 0, ids.splice(from, 1)[0]);
      try {
        await reorderPlans(ids);
        await renderList(host);
      } catch (err) {
        await message(String(err), { title: t("排序失败", "Reorder failed"), kind: "error" });
      }
    });
  });
}
