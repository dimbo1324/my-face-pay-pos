import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { escapeAttr, escapeHtml, formatShortTime, qs } from "../../core/Dom.ts";
import { LogFilterEngine, SEVERITY_RANK } from "../../domain/logFilter.ts";
import type { LogEntry } from "../../domain/types.ts";
import { DEFAULT_SPLIT_PCT } from "../../services/LayoutPreferences.ts";
import { runSimulationScenario } from "../ui/actions.ts";
import type { SpriteIconId } from "../ui/icons.ts";
import { spriteIcon, traceStatusBadgeClass } from "../ui/icons.ts";
import { ResizableSplit } from "../ui/ResizableSplit.ts";
import {
  handleTileControlAction,
  renderRestoreBar,
  renderSplitGutter,
  renderTileControls,
  renderTileDismissButton,
} from "../ui/tileControls.ts";

const MAX_RECENT_ALERTS = 10;
const MAX_RECENT_TRACES = 6;
const OVERVIEW_PREFIX = "overview:";
const ALERTS_TILE_ID = "overview:panel-alerts";
const FLOWS_TILE_ID = "overview:panel-flows";
const OVERVIEW_SPLIT_ID = "overview-bottom";

interface KpiCardSpec {
  readonly id: string;
  readonly tone: "teal" | "sky" | "rose" | "amber";
  readonly label: string;
  readonly icon: SpriteIconId;
  readonly value: string;
  readonly meta: string;
}

export class OverviewView extends Component<HTMLElement> {
  readonly #ctx: AppContext;
  #simulating = false;
  #splitAbort: AbortController | null = null;

  public constructor(root: HTMLElement, ctx: AppContext) {
    super(root);
    this.#ctx = ctx;
  }

  protected override onMount(): void {
    this.on(this.root, "click", (event) => {
      const target = event.target instanceof Element ? event.target : null;
      const actionEl = target?.closest<HTMLElement>("[data-action]");
      if (actionEl === null || actionEl === undefined) {
        return;
      }

      if (handleTileControlAction(actionEl, event, this.#ctx.layout)) {
        return;
      }

      const action = actionEl.dataset["action"];
      switch (action) {
        case "simulate-happy":
          void this.#handleSimulate();
          break;
        case "open-terminal":
          this.#ctx.store.setActiveView("terminal");
          break;
        case "open-pipeline":
          this.#ctx.store.setActiveView("pipeline");
          break;
        case "open-traces":
          this.#ctx.store.setActiveView("traces");
          break;
        case "inspect-log": {
          const rawId = actionEl.dataset["logId"];
          const id = rawId !== undefined ? Number(rawId) : Number.NaN;
          if (Number.isFinite(id)) {
            this.#ctx.store.openLogInspector(id);
          }
          break;
        }
        case "open-trace": {
          const reqId = actionEl.dataset["requestId"];
          if (reqId !== undefined && reqId.length > 0) {
            this.#ctx.store.openTrace(reqId);
          }
          break;
        }
        default:
          break;
      }
    });

    const rerender = (): void => {
      if (this.#ctx.store.get("activeView") === "overview") {
        this.#render();
      }
    };

    this.own(this.#ctx.store.subscribe("activeView", rerender));
    this.own(this.#ctx.store.subscribe("entries", rerender));
    this.own(this.#ctx.store.subscribe("traces", rerender));
    this.own(this.#ctx.store.subscribe("files", rerender));
    this.own(this.#ctx.store.subscribe("logLevel", rerender));
    this.own(this.#ctx.store.subscribe("errorCount", rerender));
    this.own(this.#ctx.store.subscribe("warnCount", rerender));
    this.own(this.#ctx.layout.subscribe(rerender));
    this.own(this.#ctx.i18n.subscribe(() => this.#render()));

    this.#render();
  }

  protected override onDestroy(): void {
    this.#splitAbort?.abort();
    this.#splitAbort = null;
  }

  async #handleSimulate(): Promise<void> {
    if (this.#simulating) {
      return;
    }

    this.#simulating = true;
    this.#render();

    try {
      await runSimulationScenario(this.#ctx, "happy_payment");
    } finally {
      this.#simulating = false;
      this.#render();
    }
  }

  #render(): void {
    this.#splitAbort?.abort();
    this.#splitAbort = null;

    const { store, i18n, layout } = this.#ctx;
    const entries = store.get("entries");
    const traces = store.get("traces");
    const files = store.get("files");
    const logLevel = store.get("logLevel");
    const errorCount = store.get("errorCount");
    const warnCount = store.get("warnCount");
    const outDir = store.get("outDirectory");

    const alerts: LogEntry[] = [];
    for (let index = entries.length - 1; index >= 0 && alerts.length < MAX_RECENT_ALERTS; index -= 1) {
      const entry = entries[index];
      if (entry !== undefined && LogFilterEngine.severityRank(entry.level) >= SEVERITY_RANK.WARN) {
        alerts.push(entry);
      }
    }

    const levelSummary =
      logLevel.local === logLevel.docker
        ? logLevel.local.toUpperCase()
        : `${logLevel.local.toUpperCase()} / ${logLevel.docker.toUpperCase()}`;

    const kpiSpecs: readonly KpiCardSpec[] = [
      {
        id: "overview:kpi-entries",
        tone: "teal",
        label: i18n.t("overview.kpiTotalEntries"),
        icon: "i-terminal",
        value: String(entries.length),
        meta: i18n.t("overview.entriesCount", { count: entries.length }),
      },
      {
        id: "overview:kpi-traces",
        tone: "sky",
        label: i18n.t("overview.kpiActiveTraces"),
        icon: "i-activity",
        value: String(traces.length),
        meta: i18n.t("overview.recentTracesTitle"),
      },
      {
        id: "overview:kpi-errors",
        tone: "rose",
        label: i18n.t("overview.kpiErrors"),
        icon: "i-alert-triangle",
        value: String(errorCount),
        meta: i18n.t("topbar.errors"),
      },
      {
        id: "overview:kpi-warnings",
        tone: "amber",
        label: i18n.t("overview.kpiWarnings"),
        icon: "i-alert-triangle",
        value: String(warnCount),
        meta: i18n.t("topbar.warnings"),
      },
      {
        id: "overview:kpi-files",
        tone: "teal",
        label: i18n.t("overview.kpiFiles"),
        icon: "i-folder",
        value: String(files.length),
        meta: i18n.t("overview.filesCount", { count: files.length }),
      },
      {
        id: "overview:kpi-level",
        tone: "sky",
        label: i18n.t("overview.kpiLogLevel"),
        icon: "i-sliders",
        value: logLevel.local.toUpperCase(),
        meta: `${i18n.t("settings.dockerLevel")}: ${logLevel.docker.toUpperCase()}`,
      },
    ];

    const visibleKpis = kpiSpecs.filter((spec) => !layout.isDismissed(spec.id));
    const kpiSectionHtml =
      visibleKpis.length === 0
        ? ""
        : `
          <section class="grid-kpis" aria-label="KPI summary">
            ${visibleKpis
              .map((spec) => {
                const wideClass = layout.isWideTile(spec.id) ? " tile-wide" : "";
                return `
                  <article class="kpi-card kpi-card--${spec.tone} tile${wideClass}" data-tile-id="${escapeAttr(spec.id)}">
                    <div class="kpi-card__head">
                      <span class="kpi-card__label">${escapeHtml(spec.label)}</span>
                      <div class="flex-row gap-2">
                        <span class="kpi-card__icon">${spriteIcon(spec.icon, "icon--sm")}</span>
                        ${renderTileControls(spec.id, layout, i18n, { resizable: true })}
                      </div>
                    </div>
                    <div class="kpi-card__value">${escapeHtml(spec.value)}</div>
                    <div class="kpi-card__foot">
                      <span class="kpi-card__meta">${escapeHtml(spec.meta)}</span>
                    </div>
                  </article>
                `;
              })
              .join("")}
          </section>
        `;

    const alertsHtml =
      alerts.length === 0
        ? `
          <div class="empty-state">
            <span class="empty-state__icon">${spriteIcon("i-check-circle", "icon--md")}</span>
            <p class="empty-state__title">${escapeHtml(i18n.t("terminal.emptyTitle"))}</p>
          </div>
        `
        : `
          <div class="alert-list">
            ${alerts
              .map((entry) => {
                const isError = LogFilterEngine.severityRank(entry.level) >= SEVERITY_RANK.ERROR;
                const rowClass = isError ? "alert-row--error" : "alert-row--warn";
                const badgeClass = isError ? "badge--error" : "badge--warn";
                return `
                  <div
                    class="alert-row ${rowClass}"
                    data-action="inspect-log"
                    data-log-id="${entry.id}"
                    role="button"
                    tabindex="0"
                  >
                    <div class="alert-row__main">
                      <div class="alert-row__meta">
                        <span class="badge ${badgeClass}">${escapeHtml(entry.level.toUpperCase())}</span>
                        <span>${escapeHtml(formatShortTime(entry.timestamp))}</span>
                        <span>${escapeHtml(entry.service)}</span>
                        ${
                          entry.request_id !== null
                            ? `<span class="text-accent">${escapeHtml(entry.request_id)}</span>`
                            : ""
                        }
                      </div>
                      <div class="alert-row__msg">${escapeHtml(entry.message)}</div>
                    </div>
                  </div>
                `;
              })
              .join("")}
          </div>
        `;

    const recentTracesHtml =
      traces.length === 0
        ? `
          <div class="empty-state">
            <span class="empty-state__icon">${spriteIcon("i-activity", "icon--md")}</span>
            <p class="empty-state__text">${escapeHtml(i18n.t("overview.recentTracesEmpty"))}</p>
          </div>
        `
        : `
          <div class="recent-flows-grid">
            ${traces
              .slice(0, MAX_RECENT_TRACES)
              .map((trace) => {
                const badgeClass = traceStatusBadgeClass(trace.status, trace.outcome);
                const label = trace.outcome ?? trace.status;
                return `
                  <div
                    class="flow-card tile tile--interactive"
                    data-action="open-trace"
                    data-request-id="${escapeAttr(trace.request_id)}"
                    role="button"
                    tabindex="0"
                  >
                    <div class="flow-card__head">
                      <span class="flow-card__id">${escapeHtml(trace.request_id)}</span>
                      <span class="${badgeClass}">${escapeHtml(label)}</span>
                    </div>
                    <div class="flow-card__summary">${escapeHtml(trace.flow_kind)} · ${escapeHtml(trace.current_node)}</div>
                    <div class="flow-card__meta">
                      <span>${escapeHtml(i18n.t("traces.hopsCount", { count: trace.hops.length }))}</span>
                      <span>${Math.round(trace.total_duration_ms)} ms</span>
                    </div>
                  </div>
                `;
              })
              .join("")}
          </div>
        `;

    const showAlerts = !layout.isDismissed(ALERTS_TILE_ID);
    const showFlows = !layout.isDismissed(FLOWS_TILE_ID);

    const alertsPanelHtml = `
      <section class="panel" data-tile-id="${escapeAttr(ALERTS_TILE_ID)}">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${escapeHtml(i18n.t("topbar.warnings"))} / ${escapeHtml(i18n.t("topbar.errors"))}</span>
            <h2 class="panel__title">${escapeHtml(i18n.t("topbar.warnings"))} &amp; ${escapeHtml(i18n.t("topbar.errors"))}</h2>
          </div>
          <div class="panel__actions">
            <button type="button" class="btn btn--sm btn--ghost" data-action="open-terminal">
              <span>${escapeHtml(i18n.t("overview.openInTerminal"))}</span>
              ${spriteIcon("i-arrow-right", "icon--sm")}
            </button>
            ${renderTileDismissButton(ALERTS_TILE_ID, i18n)}
          </div>
        </div>
        <div class="panel__body panel__body--flush">${alertsHtml}</div>
      </section>
    `;

    const flowsPanelHtml = `
      <section class="panel" data-tile-id="${escapeAttr(FLOWS_TILE_ID)}">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${escapeHtml(i18n.t("traces.listTitle"))}</span>
            <h2 class="panel__title">${escapeHtml(i18n.t("overview.recentTracesTitle"))}</h2>
          </div>
          <div class="panel__actions">
            <button type="button" class="btn btn--sm btn--ghost" data-action="open-traces">
              <span>${escapeHtml(i18n.t("overview.viewAllTraces"))}</span>
              ${spriteIcon("i-arrow-right", "icon--sm")}
            </button>
            ${renderTileDismissButton(FLOWS_TILE_ID, i18n)}
          </div>
        </div>
        <div class="panel__body">${recentTracesHtml}</div>
      </section>
    `;

    let bottomHtml = "";
    if (showAlerts && showFlows) {
      bottomHtml = `
        <div class="split-resizable" data-role="overview-split">
          ${alertsPanelHtml}
          ${renderSplitGutter(i18n)}
          ${flowsPanelHtml}
        </div>
      `;
    } else if (showAlerts) {
      bottomHtml = alertsPanelHtml;
    } else if (showFlows) {
      bottomHtml = flowsPanelHtml;
    }

    this.root.innerHTML = `
      <header class="overview-hero">
        <div class="overview-hero__copy">
          <h1 class="overview-hero__title">${escapeHtml(i18n.t("overview.title"))}</h1>
          <p class="overview-hero__desc">${escapeHtml(i18n.t("overview.subtitle"))}</p>
          <div class="overview-hero__meta">
            <span class="badge badge--info">${escapeHtml(i18n.t("settings.outDirLabel"))}: ${escapeHtml(outDir)}</span>
            <span class="badge badge--neutral">${escapeHtml(i18n.t("overview.kpiLogLevel"))}: ${escapeHtml(levelSummary)}</span>
          </div>
        </div>
        <div class="overview-hero__actions">
          <button type="button" class="btn btn--gold" data-action="simulate-happy" ${this.#simulating ? "disabled" : ""}>
            ${spriteIcon("i-zap", "icon--sm")}
            <span>${escapeHtml(i18n.t("nav.quickSimulate"))}</span>
          </button>
          <button type="button" class="btn btn--primary" data-action="open-terminal">
            ${spriteIcon("i-terminal", "icon--sm")}
            <span>${escapeHtml(i18n.t("overview.openInTerminal"))}</span>
          </button>
          <button type="button" class="btn" data-action="open-pipeline">
            ${spriteIcon("i-git-branch", "icon--sm")}
            <span>${escapeHtml(i18n.t("overview.viewPipeline"))}</span>
          </button>
        </div>
      </header>

      ${renderRestoreBar(OVERVIEW_PREFIX, layout, i18n)}
      ${kpiSectionHtml}
      ${bottomHtml}
    `;

    const splitEl = qs<HTMLElement>("[data-role='overview-split']", this.root);
    if (splitEl !== null) {
      this.#splitAbort = new AbortController();
      ResizableSplit.attach(
        splitEl,
        OVERVIEW_SPLIT_ID,
        layout,
        DEFAULT_SPLIT_PCT,
        this.#splitAbort.signal,
      );
    }
  }
}
