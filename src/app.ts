import { listen } from "@tauri-apps/api/event";
import { getSettings } from "./api";
import { setLang, t } from "./i18n";
import { esc, icon } from "./util";
import { renderAdd } from "./pages/add";
import { renderList } from "./pages/list";
import { renderPreview } from "./pages/preview";
import { renderSettings } from "./pages/settings";
import { renderWebhookAdd, renderWebhooks } from "./pages/webhooks";

export type Page = "list" | "create" | "preview" | "webhooks" | "webhook-add" | "settings";

export const state: { page: Page; lang: string } = { page: "list", lang: "zh" };

const NAV = [
  { page: "list" as Page, icon: "list", zh: "提醒列表", en: "Reminders" },
  { page: "preview" as Page, icon: "calendar", zh: "预览", en: "Preview" },
  { page: "webhooks" as Page, icon: "send", zh: "Webhook 列表", en: "Webhooks" },
];

const TITLES: Record<Page, [string, string]> = {
  list: ["提醒列表", "Reminders"],
  create: ["新增提醒", "New Reminder"],
  preview: ["预览", "Preview"],
  webhooks: ["Webhook 列表", "Webhooks"],
  "webhook-add": ["新增 Webhook", "New Webhook"],
  settings: ["设置", "Settings"],
};

const SUBTITLES: Record<Page, [string, string]> = {
  list: ["管理您的定时提醒任务", "Manage your scheduled reminders"],
  create: ["创建一个新的定时提醒任务", "Create a new scheduled reminder"],
  preview: ["查看未来的触发日期", "See upcoming trigger dates"],
  webhooks: ["集中管理 Webhook 通知地址", "Manage webhook endpoints"],
  "webhook-add": ["添加一个可复用的 Webhook", "Add a reusable webhook"],
  settings: ["调整语言与节假日", "Language and holidays"],
};

let toastTimer = 0;

/** 轻量提示，用于操作成功反馈 */
export function toast(text: string) {
  const el = document.getElementById("toast");
  if (!el) return;
  el.textContent = text;
  el.classList.remove("hidden");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => el.classList.add("hidden"), 2200);
}

export function go(page: Page) {
  state.page = page;
  renderNav();
  void renderPage();
}

export function refresh() {
  void renderPage();
}

function navActive(page: Page): boolean {
  switch (page) {
    case "list":
      return state.page === "list" || state.page === "create";
    case "webhooks":
      return state.page === "webhooks" || state.page === "webhook-add";
    default:
      return state.page === page;
  }
}

function renderNav() {
  const nav = document.getElementById("nav")!;
  nav.innerHTML = NAV.map(
    (item) => `
      <button class="nav-item${navActive(item.page) ? " active" : ""}" data-page="${item.page}">
        ${icon(item.icon, 19)}
        <span>${esc(t(item.zh, item.en))}</span>
      </button>`,
  ).join("");

  const footer = document.getElementById("sidebar-footer")!;
  footer.innerHTML = `
    <button class="nav-item${navActive("settings") ? " active" : ""}" data-page="settings">
      ${icon("settings", 19)}
      <span>${esc(t("设置", "Settings"))}</span>
    </button>`;
}

async function renderPage() {
  const host = document.getElementById("page")!;
  document.getElementById("page-title")!.textContent = t(...TITLES[state.page]);
  document.getElementById("page-subtitle")!.textContent = t(...SUBTITLES[state.page]);
  host.replaceChildren();
  try {
    switch (state.page) {
      case "create":
        await renderAdd(host);
        break;
      case "preview":
        await renderPreview(host);
        break;
      case "webhooks":
        await renderWebhooks(host);
        break;
      case "webhook-add":
        await renderWebhookAdd(host);
        break;
      case "settings":
        await renderSettings(host);
        break;
      default:
        await renderList(host);
    }
  } catch (err) {
    host.innerHTML = `<div class="card error-text">${esc(String(err))}</div>`;
  }
}

export async function boot() {
  try {
    const settings = await getSettings();
    state.lang = settings.language === "en" ? "en" : "zh";
  } catch {
    state.lang = "zh";
  }
  setLang(state.lang);
  document.documentElement.lang = state.lang;

  renderNav();
  document.getElementById("nav")!.addEventListener("click", (event) => {
    const btn = (event.target as HTMLElement).closest<HTMLElement>("[data-page]");
    if (btn?.dataset.page) go(btn.dataset.page as Page);
  });
  document.getElementById("sidebar-footer")!.addEventListener("click", (event) => {
    const btn = (event.target as HTMLElement).closest<HTMLElement>("[data-page]");
    if (btn?.dataset.page) go(btn.dataset.page as Page);
  });

  await renderPage();

  // 引擎触发提醒后刷新列表
  await listen("data-changed", () => {
    if (state.page === "list") void renderPage();
  });
}
