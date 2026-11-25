import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { escapeAttr, escapeHtml, formatShortTime, qs, triggerDownload } from "../../core/Dom.ts";
import type { LogEntry, ProcessTrace, TerminalTabState } from "../../domain/types.ts";
import { handleLogRowAction } from "../ui/actions.ts";
import { renderLogRowHtml, spriteIcon, traceStatusBadgeClass } from "../ui/icons.ts";
import { ResizableSplit } from "../ui/ResizableSplit.ts";
import {
  handleTileControlAction,
  renderRestoreBar,
  renderSplitGutter,
  renderTileDismissButton,
} from "../ui/tileControls.ts";
import { WaterfallRenderer } from "./WaterfallRenderer.ts";

const TRACES_PREFIX = "traces:";
const SUMMARY_TILE_ID = "traces:summary";
const RELATED_LOGS_TILE_ID = "traces:related-logs";
const TRACES_SPLIT_ID = "traces-split";
const TRACES_SPLIT_FALLBACK_PCT = 34;
const MAX_TRACE_DETAIL_CACHE = 64;
const MAX_TRACE_SERVICE_CHIPS = 4;

export class TracesView extends Component<HTMLElement> {
  readonly #ctx: AppContext;

  #searchQuery = "";
  #detailCache = new Map<string, readonly LogEntry[]>();
  #fetchingTraceId: string | null = null;
  #listEl: HTMLElement | null = null;
  #detailEl: HTMLElement | null = null;
  #searchInput: HTMLInputElement | null = null;
  #splitAbort: AbortController | null = null;
  #dismissedSignature = "";

  public constructor(root: HTMLElement, ctx: AppContext) {
    super(root);
    this.#ctx = ctx;
  }

  protected override onMount(): void {
    this.on(this.root, "input", (event) => {
      const target = event.target;
      if (target instanceof HTMLInputElement && target.dataset["role"] === "trace-search") {
        this.#searchQuery = target.value;
        this.#renderListOnly();
      }
    });

    this.on(this.root, "click", (event) => {
      const target = event.target instanceof Element ? event.target : null;
      const actionEl = target?.closest<HTMLElement>("[data-action]");
      if (actionEl === null || actionEl === undefined) {
        return;
      }

      if (handleTileControlAction(actionEl, event, this.#ctx.layout)) {
        return;
      }

      if (
        handleLogRowAction(actionEl, event, this.#ctx.store, (reqId) => {
          this.#ctx.store.set("selectedTraceId", reqId);
        })
      ) {
        return;
      }

      const action = actionEl.dataset["action"];
      switch (action) {
        case "select-trace": {
          const reqId = actionEl.dataset["requestId"];
          if (reqId !== undefined && reqId.length > 0) {
            this.#ctx.store.set("selectedTraceId", reqId);
            void this.#ensureTraceEntries(reqId);
          }
          break;
        }
        case "open-trace-logs": {
          const reqId = actionEl.dataset["requestId"];
          if (reqId !== undefined && reqId.length > 0) {
            this.#ctx.store.openTraceInTerminal(reqId);
          }
          break;
        }
        case "replay-pipeline": {
          const reqId = actionEl.dataset["requestId"];
          if (reqId !== undefined && reqId.length > 0) {
            this.#ctx.store.setActiveView("pipeline");
            this.#ctx.bus.emit("pipeline:animate", { requestId: reqId });
          }
          break;
        }
        case "export-trace": {
          const reqId = actionEl.dataset["requestId"];
          if (reqId !== undefined && reqId.length > 0) {
            this.#exportTraceJsonl(reqId);
          }
          break;
        }
        case "filter-hop-service": {
          const service = actionEl.dataset["service"];
          if (service !== undefined && service.length > 0) {
            this.#ctx.store.openServiceInTerminal(service);
          }
          break;
        }
        default:
          break;
      }
    });

    this.own(
      this.#ctx.store.subscribe("traces", () => {
        if (this.#ctx.store.get("activeView") === "traces") {
          this.#renderListOnly();
          this.#renderDetailOnly();
        }
      }),
    );

    this.own(
      this.#ctx.store.subscribe("selectedTraceId", (reqId) => {
        if (this.#ctx.store.get("activeView") === "traces") {
          this.#renderListOnly();
          this.#renderDetailOnly();
          if (reqId !== null) {
            void this.#ensureTraceEntries(reqId);
          }
        }
      }),
    );

    this.own(
      this.#ctx.store.subscribe("entries", () => {
        if (this.#ctx.store.get("activeView") === "traces") {
          this.#renderDetailOnly();
        }
      }),
    );

    this.own(
      this.#ctx.store.subscribe("bookmarks", () => {
        if (this.#ctx.store.get("activeView") === "traces") {
          this.#renderDetailOnly();
        }
      }),
    );

    this.own(
      this.#ctx.store.subscribe("activeView", (view) => {
        if (view === "traces") {
          this.#renderListOnly();
          this.#renderDetailOnly();
          const selected = this.#ctx.store.get("selectedTraceId");
          if (selected !== null) {
            void this.#ensureTraceEntries(selected);
          }
        }
      }),
    );

    this.own(
      this.#ctx.i18n.subscribe(() => {
        this.#renderShell();
        this.#renderListOnly();
        this.#renderDetailOnly();
      }),
    );

    this.own(
      this.#ctx.bus.on("simulation:cleared", () => {
        this.#detailCache.clear();
        if (this.#ctx.store.get("activeView") === "traces") {
          this.#renderListOnly();
          this.#renderDetailOnly();
        }
      }),
    );

    this.own(
      this.#ctx.layout.subscribe(() => {
        const nextSig = this.#computeDismissedSignature();
        if (nextSig !== this.#dismissedSignature) {
          this.#dismissedSignature = nextSig;
          if (this.#ctx.store.get("activeView") === "traces") {
            this.#renderDetailOnly();
          }
        }
      }),
    );

    this.#dismissedSignature = this.#computeDismissedSignature();
    this.#renderShell();
    this.#renderListOnly();
    this.#renderDetailOnly();
  }

  protected override onDestroy(): void {
    this.#detailCache.clear();
    this.#splitAbort?.abort();
    this.#splitAbort = null;
  }

  #computeDismissedSignature(): string {
    const { layout } = this.#ctx;
    return `${layout.isDismissed(SUMMARY_TILE_ID) ? "1" : "0"}:${layout.isDismissed(RELATED_LOGS_TILE_ID) ? "1" : "0"}`;
  }

  #renderShell(): void {
    this.#splitAbort?.abort();
    this.#splitAbort = null;

    const { i18n, layout } = this.#ctx;

    this.root.innerHTML = `
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${escapeHtml(i18n.t("traces.title"))}</h1>
          <p class="view-header__subtitle">${escapeHtml(i18n.t("traces.subtitle"))}</p>
        </div>
      </header>

      <div class="traces-layout split-resizable" data-role="traces-split">
        <aside class="panel traces-list-panel">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${escapeHtml(i18n.t("drawer.fieldRequestId"))}</span>
              <h2 class="panel__title">${escapeHtml(i18n.t("traces.listTitle"))}</h2>
            </div>
          </div>
          <div class="traces-list-search">
            <input
              type="search"
              data-role="trace-search"
              placeholder="${escapeAttr(i18n.t("terminal.requestIdPlaceholder"))}"
              value="${escapeAttr(this.#searchQuery)}"
              autocomplete="off"
              spellcheck="false"
            />
          </div>
          <div class="traces-list" data-role="traces-list"></div>
        </aside>

        ${renderSplitGutter(i18n)}

        <section class="traces-detail" data-role="traces-detail"></section>
      </div>
    `;

    this.#listEl = qs<HTMLElement>("[data-role='traces-list']", this.root);
    this.#detailEl = qs<HTMLElement>("[data-role='traces-detail']", this.root);
    this.#searchInput = qs<HTMLInputElement>("[data-role='trace-search']", this.root);
    if (this.#searchInput !== null) {
      this.#searchInput.value = this.#searchQuery;
    }

    const splitEl = qs<HTMLElement>("[data-role='traces-split']", this.root);
    if (splitEl !== null) {
      this.#splitAbort = new AbortController();
      ResizableSplit.attach(
        splitEl,
        TRACES_SPLIT_ID,
        layout,
        TRACES_SPLIT_FALLBACK_PCT,
        this.#splitAbort.signal,
      );
    }
  }

  #renderListOnly(): void {
    if (this.#listEl === null) {
      return;
    }

    const { store, i18n } = this.#ctx;
    const allTraces = store.get("traces");
    const selectedId = store.get("selectedTraceId");
    const needle = this.#searchQuery.trim().toLowerCase();

    const filtered =
      needle.length === 0
        ? allTraces
        : allTraces.filter((trace) => {
            const haystack =
              `${trace.request_id} ${trace.flow_kind} ${trace.status} ${trace.outcome ?? ""} ${trace.current_node}`.toLowerCase();
            return haystack.includes(needle);
          });

    if (filtered.length === 0) {
      this.#listEl.innerHTML = `
        <div class="empty-state">
          <span class="empty-state__icon">${spriteIcon("i-activity", "icon--md")}</span>
          <p class="empty-state__text">${escapeHtml(i18n.t("traces.emptyList"))}</p>
        </div>
      `;
      return;
    }

    this.#listEl.innerHTML = filtered
      .map((trace) => {
        const isSelected = trace.request_id === selectedId;
        const badgeClass = traceStatusBadgeClass(trace.status, trace.outcome);
        const outcomeLabel = trace.outcome ?? trace.status;

        const serviceChips = Array.from(new Set(trace.hops.map((hop) => hop.service)))
          .slice(0, MAX_TRACE_SERVICE_CHIPS)
          .map((svc) => `<span class="badge badge--neutral">${escapeHtml(svc)}</span>`)
          .join("");

        return `
          <article
            class="trace-card${isSelected ? " is-selected" : ""}"
            data-action="select-trace"
            data-request-id="${escapeAttr(trace.request_id)}"
            role="button"
            tabindex="0"
          >
            <div class="trace-card__head">
              <span class="trace-card__id">${escapeHtml(trace.request_id)}</span>
              <span class="${badgeClass}">${escapeHtml(outcomeLabel)}</span>
            </div>
            <div class="trace-card__services">
              <span class="badge badge--info">${escapeHtml(trace.flow_kind)}</span>
              ${serviceChips}
            </div>
            <div class="trace-card__meta">
              <span>${escapeHtml(i18n.t("traces.hopsCount", { count: trace.hops.length }))}</span>
              <span>${Math.round(trace.total_duration_ms)} ms</span>
            </div>
          </article>
        `;
      })
      .join("");
  }

  #renderDetailOnly(): void {
    if (this.#detailEl === null) {
      return;
    }

    const { store, i18n } = this.#ctx;
    const trace = store.getSelectedTrace();

    if (trace === null) {
      this.#detailEl.innerHTML = `
        <div class="panel">
          <div class="panel__body">
            <div class="empty-state">
              <span class="empty-state__icon">${spriteIcon("i-activity", "icon--md")}</span>
              <p class="empty-state__title">${escapeHtml(i18n.t("traces.detailTitle"))}</p>
              <p class="empty-state__text">${escapeHtml(i18n.t("traces.selectHint"))}</p>
            </div>
          </div>
        </div>
      `;
      return;
    }

    const correlatedEntries = this.#getCorrelatedEntries(trace);
    const bookmarks = store.get("bookmarks");
    const selectedLogId = store.get("selectedLogId");
    const badgeClass = traceStatusBadgeClass(trace.status, trace.outcome);

    const logsHtml =
      correlatedEntries.length === 0
        ? `
          <div class="empty-state">
            <p class="empty-state__text">${escapeHtml(i18n.t("traces.noRelatedLogs"))}</p>
          </div>
        `
        : correlatedEntries
            .map((entry) =>
              renderLogRowHtml(entry, {
                selected: entry.id === selectedLogId,
                bookmarked: bookmarks.has(entry.id),
                i18n,
              }),
            )
            .join("");

    const { layout } = this.#ctx;
    const showSummary = !layout.isDismissed(SUMMARY_TILE_ID);
    const showRelatedLogs = !layout.isDismissed(RELATED_LOGS_TILE_ID);

    const summaryPanelHtml = showSummary
      ? `
        <section class="panel" data-tile-id="${escapeAttr(SUMMARY_TILE_ID)}">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${escapeHtml(trace.flow_kind.toUpperCase())}</span>
              <h2 class="panel__title">${escapeHtml(trace.request_id)}</h2>
            </div>
            <div class="panel__actions">
              <button
                type="button"
                class="btn btn--sm btn--primary"
                data-action="replay-pipeline"
                data-request-id="${escapeAttr(trace.request_id)}"
              >
                ${spriteIcon("i-play", "icon--sm")}
                <span>${escapeHtml(i18n.t("traces.replayInPipeline"))}</span>
              </button>
              <button
                type="button"
                class="btn btn--sm"
                data-action="open-trace-logs"
                data-request-id="${escapeAttr(trace.request_id)}"
              >
                ${spriteIcon("i-terminal", "icon--sm")}
                <span>${escapeHtml(i18n.t("traces.openLogs"))}</span>
              </button>
              <button
                type="button"
                class="btn btn--sm"
                data-action="export-trace"
                data-request-id="${escapeAttr(trace.request_id)}"
              >
                ${spriteIcon("i-download", "icon--sm")}
                <span>${escapeHtml(i18n.t("terminal.exportJsonl"))}</span>
              </button>
              ${renderTileDismissButton(SUMMARY_TILE_ID, i18n)}
            </div>
          </div>
          <div class="panel__body">
            <div class="trace-summary-grid">
              <div class="trace-summary-cell">
                <span class="trace-summary-cell__label">${escapeHtml(i18n.t("traces.outcome"))}</span>
                <span class="trace-summary-cell__value"><span class="${badgeClass}">${escapeHtml(trace.outcome ?? trace.status)}</span></span>
              </div>
              <div class="trace-summary-cell">
                <span class="trace-summary-cell__label">${escapeHtml(i18n.t("traces.duration"))}</span>
                <span class="trace-summary-cell__value">${Math.round(trace.total_duration_ms)} ms</span>
              </div>
              <div class="trace-summary-cell">
                <span class="trace-summary-cell__label">${escapeHtml(i18n.t("traces.currentNode"))}</span>
                <span class="trace-summary-cell__value">${escapeHtml(trace.current_node)}</span>
              </div>
              <div class="trace-summary-cell">
                <span class="trace-summary-cell__label">${escapeHtml(i18n.t("traces.startedAt"))}</span>
                <span class="trace-summary-cell__value">${escapeHtml(formatShortTime(trace.started_at))}</span>
              </div>
            </div>
          </div>
        </section>
      `
      : "";

    const relatedLogsPanelHtml = showRelatedLogs
      ? `
        <section class="panel" data-tile-id="${escapeAttr(RELATED_LOGS_TILE_ID)}">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${escapeHtml(i18n.t("traces.relatedLogsTitle"))}</span>
              <h2 class="panel__title">${escapeHtml(i18n.t("traces.relatedLogsTitle"))}</h2>
            </div>
            <div class="panel__actions">
              <span class="badge badge--neutral">${correlatedEntries.length}</span>
              ${renderTileDismissButton(RELATED_LOGS_TILE_ID, i18n)}
            </div>
          </div>
          <div class="panel__body panel__body--flush">
            <div role="list">${logsHtml}</div>
          </div>
        </section>
      `
      : "";

    this.#detailEl.innerHTML = `
      ${renderRestoreBar(TRACES_PREFIX, layout, i18n)}
      ${summaryPanelHtml}

      <section class="panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${escapeHtml(i18n.t("traces.detailTitle"))}</span>
            <h2 class="panel__title">${escapeHtml(i18n.t("traces.timelineTitle"))}</h2>
          </div>
          <span class="badge badge--info">${escapeHtml(i18n.t("traces.hopsCount", { count: trace.hops.length }))}</span>
        </div>
        <div class="panel__body">
          ${WaterfallRenderer.render(trace, i18n)}
        </div>
      </section>

      ${relatedLogsPanelHtml}
    `;
  }

  #getCorrelatedEntries(trace: ProcessTrace): readonly LogEntry[] {
    const fromStore = this.#ctx.store
      .get("entries")
      .filter((entry) => entry.request_id === trace.request_id);
    if (fromStore.length > 0) {
      return fromStore;
    }

    const cached = this.#detailCache.get(trace.request_id);
    if (cached !== undefined) {
      this.#detailCache.delete(trace.request_id);
      this.#detailCache.set(trace.request_id, cached);
      return cached;
    }

    return [];
  }

  #cacheTraceDetail(requestId: string, entries: readonly LogEntry[]): void {
    this.#detailCache.delete(requestId);
    while (this.#detailCache.size >= MAX_TRACE_DETAIL_CACHE) {
      const oldestKey = this.#detailCache.keys().next().value;
      if (oldestKey === undefined) {
        break;
      }
      this.#detailCache.delete(oldestKey);
    }
    this.#detailCache.set(requestId, entries);
  }

  async #ensureTraceEntries(requestId: string): Promise<void> {
    const hasInStore = this.#ctx.store
      .get("entries")
      .some((entry) => entry.request_id === requestId);
    if (hasInStore || this.#detailCache.has(requestId) || this.#fetchingTraceId === requestId) {
      return;
    }

    this.#fetchingTraceId = requestId;
    try {
      const detail = await this.#ctx.api.getTraceDetail(requestId, this.#ctx.signal);
      this.#cacheTraceDetail(requestId, detail.entries);
      if (this.#ctx.store.get("selectedTraceId") === requestId) {
        this.#renderDetailOnly();
      }
    } catch {
      // Trace may have been evicted or API temporarily unreachable; keep UI responsive
    } finally {
      if (this.#fetchingTraceId === requestId) {
        this.#fetchingTraceId = null;
      }
    }
  }

  #exportTraceJsonl(requestId: string): void {
    const syntheticTab: TerminalTabState = {
      id: "trace-export",
      title: requestId,
      category: "all",
      service: "",
      level: "ALL",
      search: "",
      requestId,
      file: "",
      paused: false,
      autoScroll: false,
      bookmarksOnly: false,
      bufferedCount: 0,
    };

    const url = this.#ctx.api.buildExportUrl("jsonl", syntheticTab);
    triggerDownload(url, `trace-${requestId}.jsonl`);
  }
}
