import { ask, message } from "@tauri-apps/plugin-dialog";
import { createWebhook, deleteWebhook, listWebhooks, testWebhook } from "../api";
import { go, toast } from "../app";
import { t } from "../i18n";
import type { WebhookView } from "../types";
import { esc, icon, tileColor, truncate } from "../util";

function webhookCard(view: WebhookView, index: number): string {
  return `<article class="card webhook-card" data-id="${esc(view.webhook.id)}">
      <div class="plan-head">
        <div class="tile" style="background:${tileColor(index)}">✉</div>
        <div class="plan-main">
          <h3 class="plan-title">${esc(view.webhook.name)}</h3>
          <div class="plan-next">${esc(truncate(view.webhook.url, 56))}</div>
          <div class="plan-cycle">${esc(
            t(`被 ${view.used} 个提醒使用`, `Used by ${view.used} reminders`),
          )}</div>
        </div>
        <div class="plan-actions">
          <button data-action="test">${icon("send", 16)}<span>${esc(t("测试", "Test"))}</span></button>
          <button class="danger" data-action="delete">${icon("trash", 16)}<span>${esc(t("删除", "Delete"))}</span></button>
        </div>
      </div>
    </article>`;
}

export async function renderWebhooks(host: HTMLElement) {
  let views: WebhookView[];
  try {
    views = await listWebhooks();
  } catch (err) {
    host.innerHTML = `<div class="card error-text">${esc(String(err))}</div>`;
    return;
  }

  host.innerHTML = `
    <div class="scroll" id="webhook-scroll">
      ${
        views.length === 0
          ? `<div class="empty">
              <div class="empty-title">${esc(t("暂无 Webhook", "No webhooks yet"))}</div>
              <div class="empty-hint">${esc(
                t("点击右下角「新增 Webhook」添加可复用的通知地址", 'Click "New Webhook" at the bottom right to add one'),
              )}</div>
            </div>`
          : views.map(webhookCard).join("")
      }
    </div>
    <div class="footer">
      <button id="btn-webhook-refresh">${icon("refresh", 16)}<span>${esc(t("刷新", "Refresh"))}</span></button>
      <span class="spacer"></span>
      <button id="btn-webhook-add" class="primary">${icon("plus", 16)}<span>${esc(
        t("新增 Webhook", "New Webhook"),
      )}</span></button>
    </div>`;

  host.querySelector("#btn-webhook-refresh")!.addEventListener("click", () => void renderWebhooks(host));
  host.querySelector("#btn-webhook-add")!.addEventListener("click", () => go("webhook-add"));

  host.querySelector("#webhook-scroll")!.addEventListener("click", async (event) => {
    const btn = (event.target as HTMLElement).closest<HTMLButtonElement>("button[data-action]");
    if (!btn) return;
    const card = btn.closest<HTMLElement>(".webhook-card");
    const view = views.find((v) => v.webhook.id === card?.dataset.id);
    if (!view) return;

    try {
      if (btn.dataset.action === "test") {
        await testWebhook(view.webhook.url, view.webhook.content ?? "");
        toast(t("Webhook 测试消息已发送", "Test webhook message sent"));
      } else if (btn.dataset.action === "delete") {
        const ok = await ask(
          t(
            `确定删除「${view.webhook.name}」？使用它的提醒将保留原地址。`,
            `Delete "${view.webhook.name}"? Reminders using it keep the URL.`,
          ),
          { title: t("删除 Webhook", "Delete webhook"), kind: "warning" },
        );
        if (!ok) return;
        await deleteWebhook(view.webhook.id);
        await renderWebhooks(host);
      }
    } catch (err) {
      await message(String(err), { title: t("操作失败", "Action failed"), kind: "error" });
    }
  });
}

interface Preset {
  label: string;
  url: string;
  content: string;
}

function presets(): Preset[] {
  const text = "{{title}} {{content}} {{time}}";
  return [
    {
      label: "Bark",
      url: "https://api.day.app/你的Key",
      content: '{"title":"{{title}}","body":"{{content}} {{time}}"}',
    },
    {
      label: t("钉钉", "DingTalk"),
      url: "https://oapi.dingtalk.com/robot/send?access_token=你的Token",
      content: `{"msgtype":"text","text":{"content":"${text}"}}`,
    },
    {
      label: t("企业微信", "WeCom"),
      url: "https://qyapi.weixin.qq.com/cgi-bin/webhook/send?key=你的Key",
      content: `{"msgtype":"text","text":{"content":"${text}"}}`,
    },
    {
      label: t("飞书", "Feishu"),
      url: "https://open.feishu.cn/open-apis/bot/v2/hook/你的Token",
      content: `{"msg_type":"text","content":{"text":"${text}"}}`,
    },
  ];
}

export async function renderWebhookAdd(host: HTMLElement) {
  const items = presets();

  host.innerHTML = `
    <div class="scroll">
      <div class="card">
        <div class="card-title"><span class="dot"></span>${esc(t("Webhook 信息", "Webhook info"))}</div>
        <div class="field">
          <label class="field-label" for="w-name">${esc(t("名称 *", "Name *"))}</label>
          <div class="control">
            <input id="w-name" maxlength="40" placeholder="${esc(t("例如：团队群通知", "e.g. Team alerts"))}" />
          </div>
        </div>
        <div class="field">
          <label class="field-label" for="w-url">${esc(t("Webhook 地址 *", "Webhook URL *"))}</label>
          <div class="control">
            <input id="w-url" placeholder="https://oapi.dingtalk.com/robot/send?access_token=..." />
          </div>
        </div>
        <div class="field">
          <label class="field-label" for="w-content">${esc(t("请求体模板（JSON）", "Request body template (JSON)"))}</label>
          <div class="control">
            <textarea id="w-content" placeholder='{"title":"{{title}}","body":"{{content}} {{time}}"}'></textarea>
          </div>
        </div>
        <div class="chips" id="w-presets">
          ${items
            .map(
              (item, index) =>
                `<button type="button" class="chip" data-preset="${index}">${esc(item.label)}</button>`,
            )
            .join("")}
        </div>
      </div>
      <p class="hint">${esc(
        t(
          "点击上方标签自动填入对应平台的地址与请求体；模板支持 {{title}}、{{content}}、{{time}} 变量，留空时使用默认 JSON 结构。",
          "Click a tag to fill the URL and body template for that platform. Variables: {{title}}, {{content}}, {{time}}. Leave empty to use the default JSON payload.",
        ),
      )}</p>
    </div>
    <div class="footer">
      <span class="spacer"></span>
      <button id="w-cancel">${esc(t("取消", "Cancel"))}</button>
      <button id="w-save" class="primary">${icon("check", 16)}<span>${esc(t("保存", "Save"))}</span></button>
    </div>`;

  const nameInput = host.querySelector<HTMLInputElement>("#w-name")!;
  const urlInput = host.querySelector<HTMLInputElement>("#w-url")!;
  const contentInput = host.querySelector<HTMLTextAreaElement>("#w-content")!;

  host.querySelector("#w-presets")!.addEventListener("click", (event) => {
    const btn = (event.target as HTMLElement).closest<HTMLButtonElement>("[data-preset]");
    if (!btn) return;
    const preset = items[Number(btn.dataset.preset)];
    if (!preset) return;
    urlInput.value = preset.url;
    contentInput.value = preset.content;
    urlInput.focus();
  });

  host.querySelector("#w-cancel")!.addEventListener("click", () => go("webhooks"));

  let submitting = false;
  host.querySelector("#w-save")!.addEventListener("click", async () => {
    if (submitting) return;
    const name = nameInput.value.trim();
    const url = urlInput.value.trim();
    const content = contentInput.value.trim();

    if (!name) {
      await message(t("名称不能为空", "Name is required"), {
        title: t("无法保存", "Cannot save"),
        kind: "warning",
      });
      return;
    }
    if (!url.startsWith("http://") && !url.startsWith("https://")) {
      await message(t("Webhook 需以 http:// 或 https:// 开头", "Webhook must start with http:// or https://"), {
        title: t("无法保存", "Cannot save"),
        kind: "warning",
      });
      return;
    }
    if (content) {
      try {
        JSON.parse(content);
      } catch {
        await message(t("请求体模板不是合法 JSON", "Body template is not valid JSON"), {
          title: t("无法保存", "Cannot save"),
          kind: "warning",
        });
        return;
      }
    }

    submitting = true;
    try {
      await createWebhook(name, url, content);
      go("webhooks");
    } catch (err) {
      submitting = false;
      void message(String(err), { title: t("保存失败", "Save failed"), kind: "error" });
    }
  });
}
