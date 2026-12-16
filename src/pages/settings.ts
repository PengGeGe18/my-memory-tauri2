import { ask, message, open, save } from "@tauri-apps/plugin-dialog";
import { dataDir, exportBackup, holidaySummary, importBackup, setLanguage, syncHolidays } from "../api";
import { refresh, toast } from "../app";
import { formatShort, getLang, setLang, t } from "../i18n";
import { esc, icon } from "../util";

export async function renderSettings(host: HTMLElement) {
  let dir = "";
  let summaryLabel = t("法定节假日：未同步", "Holidays: not synced");
  try {
    const [path, summary] = await Promise.all([dataDir(), holidaySummary()]);
    dir = path;
    if (summary.synced) {
      summaryLabel = t(
        `法定节假日：${summary.count} 条（更新于 ${formatShort(summary.updatedAt)}）`,
        `Holidays: ${summary.count} (updated ${formatShort(summary.updatedAt)})`,
      );
    }
  } catch (err) {
    host.innerHTML = `<div class="card error-text">${esc(String(err))}</div>`;
    return;
  }

  const isEnglish = getLang() === "en";

  host.innerHTML = `
    <div class="scroll">
      <div class="card">
        <div class="card-title"><span class="dot"></span>${esc(t("界面语言", "Language"))}</div>
        <div class="field">
          <label class="field-label" for="s-lang">${esc(t("语言", "Language"))}</label>
          <div class="control">
            <select id="s-lang">
              <option value="zh"${isEnglish ? "" : " selected"}>中文</option>
              <option value="en"${isEnglish ? " selected" : ""}>English</option>
            </select>
          </div>
        </div>
        <p class="hint">${esc(
          t(
            "保存后界面会立即切换语言，并写入本地设置，下次启动自动生效。",
            "The interface switches immediately after saving and the choice is stored for next launch.",
          ),
        )}</p>
      </div>

      <div class="card">
        <div class="card-title"><span class="dot"></span>${esc(t("数据位置", "Data location"))}</div>
        <div class="field">
          <label class="field-label">${esc(t("保存路径", "Save path"))}</label>
          <div class="control"><div class="path-box">${esc(dir)}</div></div>
        </div>
        <p class="hint">${esc(
          t(
            "提醒、Webhook、通知记录与节假日缓存都保存在该目录，路径固定不可修改。",
            "Reminders, webhooks, notification logs and holiday cache are stored here. The path is read-only.",
          ),
        )}</p>
      </div>

      <div class="card">
        <div class="card-title"><span class="dot"></span>${esc(t("节假日", "Holidays"))}</div>
        <div class="field">
          <label class="field-label">${esc(t("同步状态", "Status"))}</label>
          <div class="control row-between">
            <span class="secondary-text" id="holiday-label">${esc(summaryLabel)}</span>
            <button id="btn-sync">${icon("refresh", 16)}<span>${esc(t("同步节假日", "Sync holidays"))}</span></button>
          </div>
        </div>
        <p class="hint">${esc(
          t(
            "从苹果 iCloud 同步法定节假日，用于工作日、单休与大小周的日期判断；数据缓存在本地，断网仍可用。",
            "Sync legal holidays from Apple iCloud for workday-based cycles. Data is cached locally and works offline.",
          ),
        )}</p>
      </div>

      <div class="card">
        <div class="card-title"><span class="dot"></span>${esc(t("数据备份", "Backup"))}</div>
        <div class="actions-row">
          <button id="btn-export">${icon("export", 16)}<span>${esc(t("导出数据", "Export"))}</span></button>
          <button id="btn-import">${icon("import", 16)}<span>${esc(t("导入数据", "Import"))}</span></button>
        </div>
        <p class="hint">${esc(
          t(
            "导出会将全部提醒与 Webhook 配置写成一个 JSON 文件；导入会用备份内容覆盖当前数据。",
            "Export writes all reminders and webhooks into one JSON file. Import overwrites current data.",
          ),
        )}</p>
      </div>
    </div>

    <div class="footer">
      <span class="spacer"></span>
      <button id="btn-save-lang" class="primary">${icon("check", 16)}<span>${esc(t("保存", "Save"))}</span></button>
    </div>`;

  host.querySelector("#btn-save-lang")!.addEventListener("click", async () => {
    const next = host.querySelector<HTMLSelectElement>("#s-lang")!.value === "en" ? "en" : "zh";
    try {
      await setLanguage(next);
      setLang(next);
      document.documentElement.lang = next;
      toast(t("设置已保存", "Settings saved"));
      refresh();
    } catch (err) {
      await message(String(err), { title: t("保存失败", "Save failed"), kind: "error" });
    }
  });

  const syncBtn = host.querySelector<HTMLButtonElement>("#btn-sync")!;
  syncBtn.addEventListener("click", async () => {
    syncBtn.disabled = true;
    try {
      const summary = await syncHolidays();
      toast(t(`已同步 ${summary.count} 条法定节假日`, `Synced ${summary.count} holidays`));
      refresh();
    } catch (err) {
      syncBtn.disabled = false;
      await message(String(err), { title: t("同步失败", "Sync failed"), kind: "error" });
    }
  });

  host.querySelector("#btn-export")!.addEventListener("click", async () => {
    try {
      const path = await save({
        title: t("导出数据", "Export data"),
        defaultPath: "my-memory-backup.json",
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!path) return;
      await exportBackup(path);
      toast(t("导出成功", "Exported"));
    } catch (err) {
      await message(String(err), { title: t("导出失败", "Export failed"), kind: "error" });
    }
  });

  host.querySelector("#btn-import")!.addEventListener("click", async () => {
    try {
      const picked = await open({
        title: t("导入数据", "Import data"),
        multiple: false,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      const path = Array.isArray(picked) ? picked[0] : picked;
      if (!path) return;
      const ok = await ask(
        t("将用备份内容覆盖当前提醒与 Webhook 数据，确定继续？", "Replace current reminders and webhooks with the backup?"),
        { title: t("导入数据", "Import data"), kind: "warning" },
      );
      if (!ok) return;
      const stats = await importBackup(path);
      toast(t(`已导入 ${stats.plans} 条提醒、${stats.webhooks} 个 Webhook`, `Imported ${stats.plans} reminders, ${stats.webhooks} webhooks`));
      refresh();
    } catch (err) {
      await message(String(err), { title: t("导入失败", "Import failed"), kind: "error" });
    }
  });
}
