import { message } from "@tauri-apps/plugin-dialog";
import { createPlan, listWebhooks } from "../api";
import { go } from "../app";
import { cycleChoices, repeatChoices, t } from "../i18n";
import type { NewPlanInput } from "../types";
import { esc, icon, toLocalInput } from "../util";

const WEEKDAY_CYCLES = ["workday", "sixday", "small_week", "big_week"];

export async function renderAdd(host: HTMLElement) {
  let hooks: { id: string; name: string }[] = [];
  try {
    hooks = (await listWebhooks()).map((v) => ({ id: v.webhook.id, name: v.webhook.name }));
  } catch {
    hooks = [];
  }

  const cycleOptions = cycleChoices()
    .map((c) => `<option value="${esc(c.key)}">${esc(c.title)}</option>`)
    .join("");
  const repeatOptions = repeatChoices()
    .map((c) => `<option value="${esc(c.key)}"${c.key === "minute" ? " selected" : ""}>${esc(c.title)}</option>`)
    .join("");
  const hookOptions = [`<option value="">${esc(t("不使用", "None"))}</option>`]
    .concat(hooks.map((h) => `<option value="${esc(h.id)}">${esc(h.name)}</option>`))
    .join("");

  const start = new Date(Date.now() + 60_000);

  host.innerHTML = `
    <div class="scroll">
      <div class="card">
        <div class="card-title"><span class="dot"></span>${esc(t("基本信息", "Basic info"))}</div>
        <div class="field">
          <label class="field-label" for="f-title">${esc(t("标题 *", "Title *"))}</label>
          <div class="control">
            <input id="f-title" maxlength="60" placeholder="${esc(t("例如：喝水提醒", "e.g. Drink water"))}" />
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-title"><span class="dot"></span>${esc(t("提醒周期", "Schedule"))}</div>
        <div class="grid2">
          <div class="field">
            <label class="field-label" for="f-cycle">${esc(t("周期 *", "Cycle *"))}</label>
            <div class="control">
              <select id="f-cycle">${cycleOptions}</select>
            </div>
          </div>
          <div class="field field-multiplier">
            <label class="field-label" for="f-num">${esc(t("周期倍数", "Cycle count"))}</label>
            <div class="control">
              <input id="f-num" type="number" min="1" step="1" value="1" />
            </div>
          </div>
        </div>
        <div class="field">
          <label class="field-label" for="f-start">${esc(t("开始时间 *", "Start *"))}</label>
          <div class="control">
            <input id="f-start" type="datetime-local" value="${toLocalInput(start)}" />
          </div>
        </div>
        <div class="field">
          <label class="field-label" for="f-stop">${esc(t("停止时间", "Stop"))}</label>
          <div class="control">
            <input id="f-stop" type="datetime-local" />
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-title"><span class="dot"></span>${esc(t("额外提醒", "Extra reminders"))}</div>
        <div class="grid2">
          <div class="field">
            <label class="field-label" for="f-repeat">${esc(t("额外提醒次数", "Extra reminders"))}</label>
            <div class="control">
              <input id="f-repeat" type="number" min="0" max="100" step="1" value="0" />
            </div>
          </div>
          <div class="field">
            <label class="field-label" for="f-repeat-type">${esc(t("额外提醒间隔", "Extra interval"))}</label>
            <div class="control">
              <select id="f-repeat-type">${repeatOptions}</select>
            </div>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-title"><span class="dot"></span>${esc(t("Webhook 通知", "Webhook"))}</div>
        <div class="field">
          <label class="field-label" for="f-webhook">${esc(t("选择 Webhook", "Webhook"))}</label>
          <div class="control">
            <select id="f-webhook">${hookOptions}</select>
          </div>
        </div>
      </div>

      <p class="hint">${esc(
        t(
          "周期倍数为 2 表示每 2 个周期；工作日/单休/大小周会按法定节假日自动跳过（此时不显示周期倍数）。可在「Webhook 列表」中预先添加通知地址。",
          "A cycle count of 2 means every 2 cycles; workday-based cycles skip legal holidays (cycle count is hidden). Manage endpoints in Webhooks.",
        ),
      )}</p>
    </div>

    <div class="footer">
      <span class="spacer"></span>
      <button id="btn-cancel">${esc(t("取消", "Cancel"))}</button>
      <button id="btn-create" class="primary">${icon("plus", 16)}<span>${esc(t("创建提醒", "Create"))}</span></button>
    </div>`;

  const titleInput = host.querySelector<HTMLInputElement>("#f-title")!;
  const cycleSelect = host.querySelector<HTMLSelectElement>("#f-cycle")!;
  const numInput = host.querySelector<HTMLInputElement>("#f-num")!;
  const numField = host.querySelector<HTMLElement>(".field-multiplier")!;
  const startInput = host.querySelector<HTMLInputElement>("#f-start")!;
  const stopInput = host.querySelector<HTMLInputElement>("#f-stop")!;
  const repeatInput = host.querySelector<HTMLInputElement>("#f-repeat")!;
  const repeatTypeSelect = host.querySelector<HTMLSelectElement>("#f-repeat-type")!;
  const webhookSelect = host.querySelector<HTMLSelectElement>("#f-webhook")!;

  cycleSelect.value = "workday";

  const applyCycle = () => {
    const weekday = WEEKDAY_CYCLES.includes(cycleSelect.value);
    numField.classList.toggle("hidden", weekday);
    if (weekday) numInput.value = "1";
  };
  cycleSelect.addEventListener("change", applyCycle);
  applyCycle();

  host.querySelector("#btn-cancel")!.addEventListener("click", () => go("list"));

  let submitting = false;
  host.querySelector("#btn-create")!.addEventListener("click", async () => {
    if (submitting) return;
    const title = titleInput.value.trim();
    if (!title) {
      await message(t("标题不能为空", "Title is required"), {
        title: t("无法创建", "Cannot create"),
        kind: "warning",
      });
      return;
    }
    const cycle = cycleSelect.value;
    const weekday = WEEKDAY_CYCLES.includes(cycle);
    const cycleNum = weekday ? 1 : Number.parseInt(numInput.value, 10);
    if (!weekday && (!Number.isFinite(cycleNum) || cycleNum < 1)) {
      await message(t("周期倍数必须为正整数", "Cycle count must be a positive integer"), {
        title: t("无法创建", "Cannot create"),
        kind: "warning",
      });
      return;
    }
    if (!startInput.value) {
      await message(t("请选择开始时间", "Please choose a start time"), {
        title: t("无法创建", "Cannot create"),
        kind: "warning",
      });
      return;
    }
    const repeatNum = Number.parseInt(repeatInput.value || "0", 10);
    if (!Number.isFinite(repeatNum) || repeatNum < 0 || repeatNum > 100) {
      await message(t("额外提醒次数需为 0-100", "Extra reminder count must be 0-100"), {
        title: t("无法创建", "Cannot create"),
        kind: "warning",
      });
      return;
    }

    const payload: NewPlanInput = {
      title,
      cycle,
      cycleNum,
      repeatNum,
      repeatType: repeatNum > 0 ? repeatTypeSelect.value : "",
      startTime: startInput.value,
      stopTime: stopInput.value || null,
      webhookId: webhookSelect.value || null,
    };

    submitting = true;
    try {
      await createPlan(payload);
      go("list");
    } catch (err) {
      submitting = false;
      void message(String(err), { title: t("创建失败", "Create failed"), kind: "error" });
    }
  });
}
