import { escapeAttr, escapeHtml } from "../../core/Dom.ts";
import type { I18nService } from "../../i18n/I18nService.ts";
import type { LayoutPreferences } from "../../services/LayoutPreferences.ts";
import { spriteIcon } from "./icons.ts";

export function renderTileDismissButton(tileId: string, i18n: I18nService): string {
  const label = i18n.t("layout.closeTile");
  return `
    <button
      type="button"
      class="tile-ctrl-btn tile-ctrl-btn--close"
      data-action="dismiss-tile"
      data-tile-id="${escapeAttr(tileId)}"
      aria-label="${escapeAttr(label)}"
      title="${escapeAttr(label)}"
    >${spriteIcon("i-x", "icon--sm")}</button>
  `;
}

export function renderTileResizeButton(
  tileId: string,
  layout: LayoutPreferences,
  i18n: I18nService,
): string {
  const isWide = layout.isWideTile(tileId);
  const label = i18n.t(isWide ? "layout.shrinkTile" : "layout.widenTile");
  return `
    <button
      type="button"
      class="tile-ctrl-btn${isWide ? " is-active" : ""}"
      data-action="toggle-wide-tile"
      data-tile-id="${escapeAttr(tileId)}"
      aria-pressed="${isWide ? "true" : "false"}"
      aria-label="${escapeAttr(label)}"
      title="${escapeAttr(label)}"
    >${spriteIcon(isWide ? "i-minimize" : "i-maximize", "icon--sm")}</button>
  `;
}

export function renderTileControls(
  tileId: string,
  layout: LayoutPreferences,
  i18n: I18nService,
  options?: { readonly resizable?: boolean },
): string {
  const resizeHtml =
    options?.resizable === true ? renderTileResizeButton(tileId, layout, i18n) : "";
  return `<div class="tile-controls">${resizeHtml}${renderTileDismissButton(tileId, i18n)}</div>`;
}

export function renderRestoreBar(
  prefix: string,
  layout: LayoutPreferences,
  i18n: I18nService,
): string {
  const hiddenCount = layout.hiddenCountForPrefix(prefix);
  if (hiddenCount <= 0) {
    return "";
  }

  return `
    <div class="restore-bar" role="status" aria-live="polite">
      <div class="restore-bar__info">
        <span>${escapeHtml(i18n.t("layout.hiddenCount", { count: hiddenCount }))}</span>
      </div>
      <div class="restore-bar__actions">
        <button
          type="button"
          class="btn btn--sm btn--ghost"
          data-action="restore-tiles"
          data-restore-prefix="${escapeAttr(prefix)}"
        >
          ${spriteIcon("i-rotate-ccw", "icon--sm")}
          <span>${escapeHtml(i18n.t("layout.restoreTiles"))}</span>
        </button>
      </div>
    </div>
  `;
}

export function renderSplitGutter(i18n: I18nService): string {
  const label = i18n.t("layout.dragToResize");
  return `
    <div
      class="split-gutter"
      data-split-gutter
      role="separator"
      aria-orientation="vertical"
      aria-label="${escapeAttr(label)}"
      title="${escapeAttr(label)}"
      tabindex="0"
    ></div>
  `;
}

export function handleTileControlAction(
  actionEl: HTMLElement,
  event: Event,
  layout: LayoutPreferences,
): boolean {
  const action = actionEl.dataset["action"];
  if (action === "dismiss-tile") {
    event.stopPropagation();
    const tileId = actionEl.dataset["tileId"];
    if (tileId !== undefined && tileId.length > 0) {
      layout.dismissTile(tileId);
    }
    return true;
  }

  if (action === "toggle-wide-tile") {
    event.stopPropagation();
    const tileId = actionEl.dataset["tileId"];
    if (tileId !== undefined && tileId.length > 0) {
      layout.toggleWideTile(tileId);
    }
    return true;
  }

  if (action === "restore-tiles") {
    event.stopPropagation();
    const prefix = actionEl.dataset["restorePrefix"];
    if (prefix !== undefined && prefix.length > 0) {
      layout.restoreByPrefix(prefix);
    }
    return true;
  }

  return false;
}
