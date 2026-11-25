import { escapeAttr, escapeHtml, formatShortTime } from "../../core/Dom.ts";
import type { IconSizeClass } from "../../core/Dom.ts";
import { LogFilterEngine } from "../../domain/logFilter.ts";
import type { LogEntry, NodeHealthStatus, SimulationScenario } from "../../domain/types.ts";
import type { I18nService } from "../../i18n/I18nService.ts";
import type { TranslationKey } from "../../i18n/TranslationDictionary.ts";

export type SpriteIconId =
  | "i-terminal"
  | "i-layout-dashboard"
  | "i-git-branch"
  | "i-activity"
  | "i-sliders"
  | "i-shield"
  | "i-cpu"
  | "i-database"
  | "i-layers"
  | "i-credit-card"
  | "i-smartphone"
  | "i-radio"
  | "i-file-check"
  | "i-search"
  | "i-download"
  | "i-play"
  | "i-pause"
  | "i-plus"
  | "i-x"
  | "i-columns"
  | "i-sun"
  | "i-moon"
  | "i-power"
  | "i-refresh"
  | "i-copy"
  | "i-zap"
  | "i-bookmark"
  | "i-star"
  | "i-alert-triangle"
  | "i-check-circle"
  | "i-arrow-right"
  | "i-trash"
  | "i-folder"
  | "i-maximize"
  | "i-minimize"
  | "i-grip-vertical"
  | "i-rotate-ccw";

const PIPELINE_ICON_MAP: Readonly<Record<string, SpriteIconId>> = {
  smartphone: "i-smartphone",
  shield: "i-shield",
  share: "i-radio",
  scan: "i-cpu",
  users: "i-layers",
  database: "i-database",
  "credit-card": "i-credit-card",
  lock: "i-file-check",
};

export function spriteIcon(id: SpriteIconId, sizeClass: IconSizeClass = "icon--sm"): string {
  return `<svg class="icon ${sizeClass}" aria-hidden="true" focusable="false"><use href="#${escapeAttr(id)}"></use></svg>`;
}

export function pipelineNodeIcon(iconName: string): SpriteIconId {
  return PIPELINE_ICON_MAP[iconName] ?? "i-cpu";
}

export function healthDotClass(status: NodeHealthStatus): string {
  switch (status) {
    case "error":
      return "live-dot live-dot--error";
    case "warn":
      return "live-dot live-dot--warn";
    case "ok":
      return "live-dot";
    case "idle":
      return "live-dot live-dot--idle";
  }
}

export type StatusTone = "ok" | "warn" | "error" | "info";

const MIN_HIGHLIGHT_QUERY_LENGTH = 2;
const MAX_LOG_ROW_FIELDS = 8;

export function classifyStatusTone(status: string, outcome?: string | null): StatusTone {
  const combined = `${status} ${outcome ?? ""}`.toLowerCase();
  if (
    combined.includes("error") ||
    combined.includes("fail") ||
    combined.includes("spoof") ||
    combined.includes("decline") ||
    combined.includes("reject") ||
    combined.includes("blocked")
  ) {
    return "error";
  }
  if (combined.includes("warn") || combined.includes("ambiguous") || combined.includes("pending")) {
    return "warn";
  }
  if (
    combined.includes("ok") ||
    combined.includes("approved") ||
    combined.includes("matched") ||
    combined.includes("enrolled") ||
    combined.includes("complete") ||
    combined.includes("success")
  ) {
    return "ok";
  }
  return "info";
}

export function traceStatusBadgeClass(status: string, outcome: string | null): string {
  return `badge badge--${classifyStatusTone(status, outcome)}`;
}

export function scenarioLabelKey(scenario: SimulationScenario): TranslationKey {
  switch (scenario) {
    case "happy_payment":
      return "scenario.happyPayment";
    case "spoof_blocked":
      return "scenario.spoofBlocked";
    case "enrollment":
      return "scenario.enrollment";
    case "bank_decline":
      return "scenario.bankDecline";
    case "clear":
      return "scenario.clear";
  }
}

export function formatLatencyMs(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) {
    return "—";
  }
  return `${Math.round(ms)} ms`;
}

export function extractErrorMessage(error: unknown): string {
  if (error instanceof Error && error.message.trim().length > 0) {
    return error.message;
  }
  return String(error);
}

export interface LogRowRenderOptions {
  readonly selected: boolean;
  readonly bookmarked: boolean;
  readonly i18n: I18nService;
  readonly searchHighlight?: string;
}

function highlightMessage(rawMessage: string, query: string | undefined): string {
  const trimmed = query?.trim() ?? "";
  if (trimmed.length < MIN_HIGHLIGHT_QUERY_LENGTH || trimmed.startsWith("/")) {
    return escapeHtml(rawMessage);
  }

  const lowerMsg = rawMessage.toLowerCase();
  const lowerNeedle = trimmed.toLowerCase();
  const parts: string[] = [];
  let cursor = 0;

  while (cursor < rawMessage.length) {
    const matchIndex = lowerMsg.indexOf(lowerNeedle, cursor);
    if (matchIndex === -1) {
      parts.push(escapeHtml(rawMessage.slice(cursor)));
      break;
    }

    if (matchIndex > cursor) {
      parts.push(escapeHtml(rawMessage.slice(cursor, matchIndex)));
    }
    parts.push(
      `<mark class="log-row__hl">${escapeHtml(rawMessage.slice(matchIndex, matchIndex + trimmed.length))}</mark>`,
    );
    cursor = matchIndex + trimmed.length;
  }

  return parts.join("");
}

export function renderLogRowHtml(entry: LogEntry, options: LogRowRenderOptions): string {
  const severity = LogFilterEngine.severityCssModifier(entry.level);
  const selectedClass = options.selected ? " is-selected" : "";
  const bookmarkClass = options.bookmarked ? " is-bookmarked" : "";
  const bookmarkLabel = options.bookmarked
    ? options.i18n.t("terminal.bookmarkRemove")
    : options.i18n.t("terminal.bookmarkAdd");

  const reqHtml =
    entry.request_id !== null && entry.request_id.trim().length > 0
      ? `<button type="button" class="log-row__req" data-action="open-trace" data-request-id="${escapeAttr(entry.request_id)}" title="${escapeAttr(entry.request_id)}">${escapeHtml(entry.request_id)}</button>`
      : `<span class="log-row__req log-row__req--empty">—</span>`;

  const fieldEntries = Object.entries(entry.fields);
  const metaChips: string[] = [];

  if (entry.simulated) {
    metaChips.push(
      `<span class="badge badge--gold">${escapeHtml(options.i18n.t("terminal.simulatedBadge"))}</span>`,
    );
  }
  if (entry.duration_ms !== null) {
    metaChips.push(
      `<span class="log-field-chip"><span class="log-field-chip__key">ms</span><span class="log-field-chip__val">${escapeHtml(String(Math.round(entry.duration_ms)))}</span></span>`,
    );
  }
  if (entry.decision !== null && entry.decision.length > 0) {
    metaChips.push(
      `<span class="log-field-chip"><span class="log-field-chip__key">decision</span><span class="log-field-chip__val">${escapeHtml(entry.decision)}</span></span>`,
    );
  }
  if (entry.outcome !== null && entry.outcome.length > 0) {
    metaChips.push(
      `<span class="log-field-chip"><span class="log-field-chip__key">outcome</span><span class="log-field-chip__val">${escapeHtml(entry.outcome)}</span></span>`,
    );
  }

  for (const [key, value] of fieldEntries.slice(0, MAX_LOG_ROW_FIELDS)) {
    metaChips.push(
      `<span class="log-field-chip"><span class="log-field-chip__key">${escapeHtml(key)}=</span><span class="log-field-chip__val">${escapeHtml(value)}</span></span>`,
    );
  }

  const fieldsBlock =
    metaChips.length > 0 ? `<div class="log-row__fields">${metaChips.join("")}</div>` : "";

  return `
    <div class="log-row log-row--${severity}${selectedClass}" data-action="inspect-log" data-log-id="${entry.id}" role="listitem">
      <button
        type="button"
        class="log-row__star${bookmarkClass}"
        data-action="toggle-bookmark"
        data-log-id="${entry.id}"
        aria-label="${escapeAttr(bookmarkLabel)}"
        title="${escapeAttr(bookmarkLabel)}"
      >${spriteIcon("i-star", "icon--sm")}</button>
      <span class="log-row__ts">${escapeHtml(formatShortTime(entry.timestamp))}</span>
      <span class="log-row__level log-row__level--${severity}">${escapeHtml(entry.level.toUpperCase())}</span>
      <span class="log-row__service" title="${escapeAttr(entry.service)}">${escapeHtml(entry.service)}</span>
      ${reqHtml}
      <div class="log-row__body">
        <div class="log-row__msg">${highlightMessage(entry.message, options.searchHighlight)}</div>
        ${fieldsBlock}
      </div>
    </div>
  `;
}
