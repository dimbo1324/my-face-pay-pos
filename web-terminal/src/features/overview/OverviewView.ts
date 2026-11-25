import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { escapeAttr, escapeHtml, formatShortTime } from "../../core/Dom.ts";
import { LogFilterEngine } from "../../domain/logFilter.ts";
import { PIPELINE_NODES } from "../../domain/pipelineModel.ts";
import type { LogEntry } from "../../domain/types.ts";
import { runSimulationScenario } from "../ui/actions.ts";
import {
  formatLatencyMs,
  healthDotClass,
  pipelineNodeIcon,
  spriteIcon,
  traceStatusBadgeClass,
} from "../ui/icons.ts";

const MAX_RECENT_ALERTS = 10;
const MAX_RECENT_TRACES = 4;

export class OverviewView extends Component<HTMLElement> {
  readonly #ctx: AppContext;
  #simulating = false;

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
        case "open-service": {
          const service = actionEl.dataset["service"];
          if (service !== undefined && service.length > 0) {
            this.#ctx.store.openServiceInTerminal(service);
          }
          break;
        }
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
    this.own(this.#ctx.store.subscribe("nodeMetrics", rerender));
    this.own(this.#ctx.store.subscribe("errorCount", rerender));
    this.own(this.#ctx.store.subscribe("warnCount", rerender));
    this.own(this.#ctx.i18n.subscribe(() => this.#render()));

    this.#render();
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
    const { store, i18n } = this.#ctx;
    const entries = store.get("entries");
    const traces = store.get("traces");
    const files = store.get("files");
    const logLevel = store.get("logLevel");
    const errorCount = store.get("errorCount");
    const warnCount = store.get("warnCount");
    const nodeMetrics = store.get("nodeMetrics");
    const outDir = store.get("outDirectory");

    const alerts: LogEntry[] = [];
    for (let index = entries.length - 1; index >= 0 && alerts.length < MAX_RECENT_ALERTS; index -= 1) {
      const entry = entries[index];
      if (entry !== undefined && LogFilterEngine.severityRank(entry.level) >= 3) {
        alerts.push(entry);
      }
    }

    const levelSummary =
      logLevel.local === logLevel.docker
        ? logLevel.local.toUpperCase()
        : `${logLevel.local.toUpperCase()} / ${logLevel.docker.toUpperCase()}`;

    const serviceCardsHtml = PIPELINE_NODES.map((node) => {
      const metrics = nodeMetrics[node.id];
      const dotClass = healthDotClass(metrics.status);
      const chips: string[] = [];

      if (metrics.errorCount > 0) {
        chips.push(
          `<span class="badge badge--error">${metrics.errorCount} ${escapeHtml(i18n.t("pipeline.errors"))}</span>`,
        );
      }
      if (metrics.warnCount > 0) {
        chips.push(
          `<span class="badge badge--warn">${metrics.warnCount} ${escapeHtml(i18n.t("pipeline.warnings"))}</span>`,
        );
      }
      if (chips.length === 0) {
        const stateKey = metrics.status === "ok" ? "pipeline.legendOk" : "pipeline.legendIdle";
        const badgeCls = metrics.status === "ok" ? "badge--ok" : "badge--neutral";
        chips.push(`<span class="badge ${badgeCls}">${escapeHtml(i18n.t(stateKey))}</span>`);
      }

      return `
        <button
          type="button"
          class="service-card tile tile--interactive"
          data-action="open-service"
          data-service="${escapeAttr(node.filterService)}"
        >
          <div class="service-card__head">
            <div class="service-card__ident">
              <span class="service-card__icon">${spriteIcon(pipelineNodeIcon(node.icon), "icon--md")}</span>
              <div class="service-card__titles">
                <span class="service-card__name">${escapeHtml(i18n.t(node.titleKey))}</span>
                <span class="service-card__role">${escapeHtml(i18n.t(node.subtitleKey))}</span>
              </div>
            </div>
            <span class="${dotClass}" aria-hidden="true"></span>
          </div>

          <div class="service-card__metrics">
            <div class="service-card__stat">
              <span class="service-card__stat-label">${escapeHtml(i18n.t("pipeline.requests"))}</span>
              <span class="service-card__stat-val">${metrics.count}</span>
            </div>
            <div class="service-card__stat">
              <span class="service-card__stat-label">${escapeHtml(i18n.t("pipeline.latency"))}</span>
              <span class="service-card__stat-val">${escapeHtml(formatLatencyMs(metrics.lastLatencyMs))}</span>
            </div>
          </div>

          <div class="service-card__foot">
            <div class="service-card__chips">${chips.join("")}</div>
            <span class="text-mono text-muted">${escapeHtml(i18n.t("pipeline.stepLabel", { step: node.step }))}</span>
          </div>
        </button>
      `;
    }).join("");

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
                const isError = LogFilterEngine.severityRank(entry.level) >= 4;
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

      <section class="grid-kpis" aria-label="KPI summary">
        <article class="kpi-card kpi-card--teal tile">
          <div class="kpi-card__head">
            <span class="kpi-card__label">${escapeHtml(i18n.t("overview.kpiTotalEntries"))}</span>
            <span class="kpi-card__icon">${spriteIcon("i-terminal", "icon--sm")}</span>
          </div>
          <div class="kpi-card__value">${entries.length}</div>
          <div class="kpi-card__foot">
            <span class="kpi-card__meta">${escapeHtml(i18n.t("overview.entriesCount", { count: entries.length }))}</span>
          </div>
        </article>

        <article class="kpi-card kpi-card--sky tile">
          <div class="kpi-card__head">
            <span class="kpi-card__label">${escapeHtml(i18n.t("overview.kpiActiveTraces"))}</span>
            <span class="kpi-card__icon">${spriteIcon("i-activity", "icon--sm")}</span>
          </div>
          <div class="kpi-card__value">${traces.length}</div>
          <div class="kpi-card__foot">
            <span class="kpi-card__meta">${escapeHtml(i18n.t("overview.recentTracesTitle"))}</span>
          </div>
        </article>

        <article class="kpi-card kpi-card--rose tile">
          <div class="kpi-card__head">
            <span class="kpi-card__label">${escapeHtml(i18n.t("overview.kpiErrors"))}</span>
            <span class="kpi-card__icon">${spriteIcon("i-alert-triangle", "icon--sm")}</span>
          </div>
          <div class="kpi-card__value">${errorCount}</div>
          <div class="kpi-card__foot">
            <span class="kpi-card__meta">${escapeHtml(i18n.t("topbar.errors"))}</span>
          </div>
        </article>

        <article class="kpi-card kpi-card--amber tile">
          <div class="kpi-card__head">
            <span class="kpi-card__label">${escapeHtml(i18n.t("overview.kpiWarnings"))}</span>
            <span class="kpi-card__icon">${spriteIcon("i-alert-triangle", "icon--sm")}</span>
          </div>
          <div class="kpi-card__value">${warnCount}</div>
          <div class="kpi-card__foot">
            <span class="kpi-card__meta">${escapeHtml(i18n.t("topbar.warnings"))}</span>
          </div>
        </article>

        <article class="kpi-card kpi-card--teal tile">
          <div class="kpi-card__head">
            <span class="kpi-card__label">${escapeHtml(i18n.t("overview.kpiFiles"))}</span>
            <span class="kpi-card__icon">${spriteIcon("i-folder", "icon--sm")}</span>
          </div>
          <div class="kpi-card__value">${files.length}</div>
          <div class="kpi-card__foot">
            <span class="kpi-card__meta">${escapeHtml(i18n.t("overview.filesCount", { count: files.length }))}</span>
          </div>
        </article>

        <article class="kpi-card kpi-card--sky tile">
          <div class="kpi-card__head">
            <span class="kpi-card__label">${escapeHtml(i18n.t("overview.kpiLogLevel"))}</span>
            <span class="kpi-card__icon">${spriteIcon("i-sliders", "icon--sm")}</span>
          </div>
          <div class="kpi-card__value">${escapeHtml(logLevel.local.toUpperCase())}</div>
          <div class="kpi-card__foot">
            <span class="kpi-card__meta">${escapeHtml(i18n.t("settings.dockerLevel"))}: ${escapeHtml(logLevel.docker.toUpperCase())}</span>
          </div>
        </article>
      </section>

      <section class="panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${escapeHtml(i18n.t("pipeline.liveFlow"))}</span>
            <h2 class="panel__title">${escapeHtml(i18n.t("overview.servicesTitle"))}</h2>
          </div>
          <div class="panel__actions">
            <button type="button" class="btn btn--sm btn--ghost" data-action="open-pipeline">
              <span>${escapeHtml(i18n.t("overview.viewPipeline"))}</span>
              ${spriteIcon("i-arrow-right", "icon--sm")}
            </button>
          </div>
        </div>
        <div class="panel__body">
          <div class="grid-services">${serviceCardsHtml}</div>
        </div>
      </section>

      <div class="grid-two-col">
        <section class="panel">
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
            </div>
          </div>
          <div class="panel__body panel__body--flush">${alertsHtml}</div>
        </section>

        <section class="panel">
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
            </div>
          </div>
          <div class="panel__body">${recentTracesHtml}</div>
        </section>
      </div>
    `;
  }
}
