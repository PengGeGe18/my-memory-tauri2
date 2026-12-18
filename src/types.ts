export interface Plan {
  id: string;
  title: string;
  content?: string;
  enabled: boolean;
  finished: boolean;
  cycle: string;
  cycleNum: number;
  repeatNum: number;
  repeatType?: string;
  startTime: string;
  stopTime?: string | null;
  webhookId?: string;
  webhook?: string;
  webhookContent?: string;
  mainTime: string;
  version: number;
  versionCount: number;
  createdAt: string;
  updatedAt: string;
}

export interface LogEntry {
  time: string;
  planId: string;
  title: string;
  version: number;
  versionCount: number;
  occurTime: string;
  channel: string;
  ok: boolean;
  error?: string;
  missed?: boolean;
}

export interface PlanView {
  plan: Plan;
  logs: LogEntry[];
  nextTime?: string | null;
}

export interface Webhook {
  id: string;
  name: string;
  url: string;
  content?: string;
  createdAt: string;
  updatedAt: string;
}

export interface WebhookView {
  webhook: Webhook;
  used: number;
}

export interface HolidaySummary {
  count: number;
  updatedAt?: string | null;
  synced: boolean;
}

export interface PreviewEvent {
  date: string;
  time: string;
  title: string;
  count: number;
}

export interface Settings {
  language: string;
}

export interface ImportStats {
  plans: number;
  webhooks: number;
}

export interface UpdateInfo {
  current: string;
  latest: string;
  url: string;
  notes: string;
  hasUpdate: boolean;
}

export interface NewPlanInput {
  title: string;
  content?: string;
  cycle: string;
  cycleNum: number;
  repeatNum: number;
  repeatType?: string;
  startTime: string;
  stopTime?: string | null;
  webhookId?: string | null;
}
