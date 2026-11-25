export type IconSizeClass = "icon--sm" | "icon--md" | "icon--lg";

const HTML_ESCAPE_MAP: Readonly<Record<string, string>> = {
  "&": "&amp;",
  "<": "&lt;",
  ">": "&gt;",
  '"': "&quot;",
  "'": "&#39;",
};

const ATTR_ESCAPE_MAP: Readonly<Record<string, string>> = {
  ...HTML_ESCAPE_MAP,
  "`": "&#96;",
};

const BYTE_UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

export function qs<T extends HTMLElement = HTMLElement>(
  selector: string,
  root: ParentNode = document,
): T | null {
  return root.querySelector<T>(selector);
}

export function qsa<T extends HTMLElement = HTMLElement>(
  selector: string,
  root: ParentNode = document,
): readonly T[] {
  return Array.from(root.querySelectorAll<T>(selector));
}

export function escapeHtml(value: string): string {
  return value.replace(/[&<>"']/g, (char) => HTML_ESCAPE_MAP[char] ?? char);
}

export function escapeAttr(value: string): string {
  return value.replace(/[&<>"'`]/g, (char) => ATTR_ESCAPE_MAP[char] ?? char);
}

export function formatShortTime(isoTimestamp: string): string {
  const trimmed = isoTimestamp.trim();
  if (trimmed.length === 0) {
    return "--:--:--";
  }

  const parsed = new Date(trimmed);
  if (!Number.isNaN(parsed.getTime())) {
    const hours = String(parsed.getHours()).padStart(2, "0");
    const minutes = String(parsed.getMinutes()).padStart(2, "0");
    const seconds = String(parsed.getSeconds()).padStart(2, "0");
    const millis = String(parsed.getMilliseconds()).padStart(3, "0");
    return `${hours}:${minutes}:${seconds}.${millis}`;
  }

  const timeMatch = /(\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?)/.exec(trimmed);
  return timeMatch?.[1] ?? trimmed;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return "0 B";
  }

  let value = bytes;
  let unitIndex = 0;

  while (value >= 1024 && unitIndex < BYTE_UNITS.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }

  const unit = BYTE_UNITS[unitIndex] ?? "B";
  if (unitIndex === 0) {
    return `${Math.round(value)} ${unit}`;
  }

  return `${value >= 100 ? value.toFixed(0) : value.toFixed(1)} ${unit}`;
}

export function iconSvg(iconId: string, sizeClass: IconSizeClass = "icon--md"): string {
  const normalizedId = iconId.startsWith("icon-") ? iconId : `icon-${iconId}`;
  return `<svg class="icon ${sizeClass}" aria-hidden="true" focusable="false"><use href="#${escapeAttr(normalizedId)}"></use></svg>`;
}
