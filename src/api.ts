import { invoke } from "@tauri-apps/api/core";
import type {
  HolidaySummary,
  ImportStats,
  NewPlanInput,
  Plan,
  PlanView,
  PreviewEvent,
  Settings,
  Webhook,
  WebhookView,
} from "./types";

export const listPlans = () => invoke<PlanView[]>("list_plans");

export const createPlan = (input: NewPlanInput) => invoke<Plan>("create_plan", { input });

export const togglePlan = (id: string) => invoke<void>("toggle_plan", { id });

export const deletePlan = (id: string) => invoke<void>("delete_plan", { id });

export const reorderPlans = (ids: string[]) => invoke<void>("reorder_plans", { ids });

export const testWebhook = (url: string, kind: string) =>
  invoke<void>("test_webhook", { url, kind });

export const listWebhooks = () => invoke<WebhookView[]>("list_webhooks");

export const createWebhook = (name: string, url: string, kind: string) =>
  invoke<Webhook>("create_webhook", { name, url, kind });

export const deleteWebhook = (id: string) => invoke<void>("delete_webhook", { id });

export const getSettings = () => invoke<Settings>("get_settings");

export const setLanguage = (language: string) =>
  invoke<Settings>("set_language", { language });

export const holidaySummary = () => invoke<HolidaySummary>("holiday_summary");

export const holidayEntries = () =>
  invoke<Record<string, string>>("holiday_entries");

export const syncHolidays = () => invoke<HolidaySummary>("sync_holidays");

export const previewEvents = (days: number) =>
  invoke<PreviewEvent[]>("preview_events", { days });

export const dataDir = () => invoke<string>("data_dir");

export const exportBackup = (path: string) => invoke<void>("export_backup", { path });

export const importBackup = (path: string) =>
  invoke<ImportStats>("import_backup", { path });
