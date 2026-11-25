import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { escapeAttr, escapeHtml, qs } from "../../core/Dom.ts";
import {
  PIPELINE_EDGES,
  PIPELINE_NODES,
  resolvePipelineNode,
} from "../../domain/pipelineModel.ts";
import type { PipelineNodeId, ProcessTrace, SimulationScenario } from "../../domain/types.ts";
import { runSimulationScenario } from "../ui/actions.ts";
import {
  formatLatencyMs,
  healthDotClass,
  pipelineNodeIcon,
  scenarioLabelKey,
  spriteIcon,
  traceStatusBadgeClass,
} from "../ui/icons.ts";
import {
  handleTileControlAction,
  renderRestoreBar,
  renderTileDismissButton,
} from "../ui/tileControls.ts";
import { PipelineCanvas } from "./PipelineCanvas.ts";

const PIPELINE_PREFIX = "pipeline:";
const RECENT_FLOWS_TILE_ID = "pipeline:recent-flows";

const SCENARIO_OPTIONS: readonly Exclude<SimulationScenario, "clear">[] = [
  "happy_payment",
  "spoof_blocked",
  "enrollment",
  "bank_decline",
];

function extractNodeSequence(trace: ProcessTrace | null): readonly PipelineNodeId[] {
  if (trace === null) {
    return PIPELINE_NODES.map((node) => node.id);
  }

  const visited: PipelineNodeId[] = [];
  for (const hop of trace.hops) {
    const resolved = resolvePipelineNode(hop.node, hop.service, hop.operation);
    if (resolved !== null && visited[visited.length - 1] !== resolved) {
      visited.push(resolved);
    }
  }

  if (visited.length >= 2) {
    return visited;
  }

  return PIPELINE_NODES.map((node) => node.id);
}

function resolveTraceOutcomeStatus(trace: ProcessTrace | null): "ok" | "warn" | "error" {
  if (trace === null) {
    return "ok";
  }

  const combined = `${trace.status} ${trace.outcome ?? ""}`.toLowerCase();
  if (
    combined.includes("error") ||
    combined.includes("fail") ||
    combined.includes("spoof") ||
    combined.includes("decline") ||
    combined.includes("blocked")
  ) {
    return "error";
  }
  if (combined.includes("warn") || combined.includes("ambiguous")) {
    return "warn";
  }
  return "ok";
}

function protocolForNode(nodeId: PipelineNodeId): string {
  const incoming = PIPELINE_EDGES.find((edge) => edge.to === nodeId);
  if (incoming !== undefined) {
    return incoming.protocol;
  }
  const outgoing = PIPELINE_EDGES.find((edge) => edge.from === nodeId);
  return outgoing?.protocol ?? "HTTPS mTLS";
}

export class PipelineView extends Component<HTMLElement> {
  readonly #ctx: AppContext;

  #canvas: PipelineCanvas | null = null;
  #selectedScenario: Exclude<SimulationScenario, "clear"> = "happy_payment";
  #activeTraceId: string | null = null;
  #busy = false;
  #animating = false;

  public constructor(root: HTMLElement, ctx: AppContext) {
    super(root);
    this.#ctx = ctx;
  }

  protected override onMount(): void {
    this.on(this.root, "change", (event) => {
      const target = event.target instanceof HTMLSelectElement ? event.target : null;
      if (target !== null && target.dataset["role"] === "scenario-select") {
        const val = target.value as Exclude<SimulationScenario, "clear">;
        if (SCENARIO_OPTIONS.includes(val)) {
          this.#selectedScenario = val;
        }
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

      const action = actionEl.dataset["action"];
      switch (action) {
        case "simulate":
          void this.#handleSimulate(this.#selectedScenario);
          break;
        case "clear-sim":
          void this.#handleSimulate("clear");
          break;
        case "animate":
          this.#handleToggleAnimate();
          break;
        case "open-service": {
          const service = actionEl.dataset["service"];
          if (service !== undefined && service.length > 0) {
            this.#ctx.store.openServiceInTerminal(service);
          }
          break;
        }
        case "select-flow": {
          const reqId = actionEl.dataset["requestId"];
          if (reqId !== undefined && reqId.length > 0) {
            this.#activeTraceId = reqId;
            this.#ctx.store.set("selectedTraceId", reqId);
            this.#updateFlowsList();
            this.#animateTraceById(reqId);
          }
          break;
        }
        case "open-waterfall": {
          event.stopPropagation();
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

    this.own(
      this.#ctx.bus.on("pipeline:animate", ({ requestId }) => {
        if (requestId !== null) {
          this.#activeTraceId = requestId;
        }
        requestAnimationFrame(() => {
          this.#canvas?.recompute();
          this.#animateTraceById(this.#activeTraceId);
        });
      }),
    );

    this.own(
      this.#ctx.bus.on("simulation:triggered", ({ requestId }) => {
        this.#activeTraceId = requestId;
        if (this.#ctx.store.get("activeView") === "pipeline") {
          this.#updateMetricsAndFlows();
          requestAnimationFrame(() => {
            this.#canvas?.recompute();
            this.#animateTraceById(requestId);
          });
        }
      }),
    );

    this.own(
      this.#ctx.store.subscribe("activeView", (view) => {
        if (view === "pipeline") {
          this.#updateMetricsAndFlows();
          requestAnimationFrame(() => {
            this.#canvas?.recompute();
          });
        }
      }),
    );

    this.own(
      this.#ctx.store.subscribe("nodeMetrics", () => {
        if (this.#ctx.store.get("activeView") === "pipeline") {
          this.#updateCardMetrics();
        }
      }),
    );

    this.own(
      this.#ctx.store.subscribe("traces", () => {
        if (this.#ctx.store.get("activeView") === "pipeline") {
          this.#updateFlowsList();
        }
      }),
    );

    this.own(
      this.#ctx.i18n.subscribe(() => {
        this.#renderFull();
      }),
    );

    this.own(
      this.#ctx.layout.subscribe(() => {
        this.#syncLayoutPanels();
      }),
    );

    this.#renderFull();
  }

  protected override onDestroy(): void {
    this.#canvas?.destroy();
    this.#canvas = null;
  }

  async #handleSimulate(scenario: SimulationScenario): Promise<void> {
    if (this.#busy) {
      return;
    }

    this.#busy = true;
    this.#syncToolbarButtons();

    try {
      const requestId = await runSimulationScenario(this.#ctx, scenario);
      this.#updateMetricsAndFlows();
      if (requestId !== null) {
        this.#activeTraceId = requestId;
        requestAnimationFrame(() => {
          this.#canvas?.recompute();
          this.#animateTraceById(requestId);
        });
      } else {
        this.#canvas?.stopAnimation();
      }
    } finally {
      this.#busy = false;
      this.#syncToolbarButtons();
    }
  }

  #handleToggleAnimate(): void {
    if (this.#canvas === null) {
      return;
    }

    if (this.#canvas.isAnimating) {
      this.#canvas.stopAnimation();
      return;
    }

    this.#animateTraceById(this.#activeTraceId);
  }

  #animateTraceById(requestId: string | null): void {
    if (this.#canvas === null) {
      return;
    }

    const traces = this.#ctx.store.get("traces");
    const targetTrace =
      (requestId !== null ? traces.find((t) => t.request_id === requestId) : undefined) ??
      traces[0] ??
      null;

    const sequence = extractNodeSequence(targetTrace);
    const status = resolveTraceOutcomeStatus(targetTrace);
    this.#canvas.animateFlow(sequence, status);
  }

  #renderFull(): void {
    this.#canvas?.destroy();
    this.#canvas = null;

    const { i18n, store } = this.#ctx;
    const nodeMetrics = store.get("nodeMetrics");

    const scenarioOptionsHtml = SCENARIO_OPTIONS.map((scenario) => {
      const selectedAttr = scenario === this.#selectedScenario ? " selected" : "";
      return `<option value="${escapeAttr(scenario)}"${selectedAttr}>${escapeHtml(i18n.t(scenarioLabelKey(scenario)))}</option>`;
    }).join("");

    const cardsHtml = PIPELINE_NODES.map((node) => {
      const metrics = nodeMetrics[node.id];
      const dotClass = healthDotClass(metrics.status);
      const proto = protocolForNode(node.id);
      return `
        <article
          class="pipeline-card pipeline-card--r${node.row}-c${node.col} tile tile--interactive"
          data-node-id="${escapeAttr(node.id)}"
          data-action="open-service"
          data-service="${escapeAttr(node.filterService)}"
          role="button"
          tabindex="0"
        >
          <div class="pipeline-card__top">
            <span class="pipeline-card__step">${escapeHtml(node.step)}</span>
            <span class="pipeline-card__icon">${spriteIcon(pipelineNodeIcon(node.icon), "icon--md")}</span>
            <span class="${dotClass}" data-metric-dot="${escapeAttr(node.id)}" aria-hidden="true"></span>
          </div>

          <div class="pipeline-card__body">
            <h3 class="pipeline-card__title">${escapeHtml(i18n.t(node.titleKey))}</h3>
            <p class="pipeline-card__role">${escapeHtml(i18n.t(node.subtitleKey))}</p>
            <span class="pipeline-card__proto">${escapeHtml(proto)}</span>
          </div>

          <div class="pipeline-card__metrics">
            <div class="pipeline-card__metric-group">
              <span class="pipeline-card__events" data-metric-count="${escapeAttr(node.id)}">${metrics.count} ${escapeHtml(i18n.t("pipeline.requests"))}</span>
            </div>
            <span class="pipeline-card__latency" data-metric-latency="${escapeAttr(node.id)}">${escapeHtml(formatLatencyMs(metrics.lastLatencyMs))}</span>
          </div>
        </article>
      `;
    }).join("");

    this.root.innerHTML = `
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${escapeHtml(i18n.t("pipeline.title"))}</h1>
          <p class="view-header__subtitle">${escapeHtml(i18n.t("pipeline.subtitle"))}</p>
        </div>
      </header>

      <div data-role="pipeline-restore"></div>

      <div class="pipeline-toolbar">
        <div class="pipeline-toolbar__group">
          <label class="pipeline-toolbar__label" for="pipeline-scenario-select">${escapeHtml(i18n.t("nav.sectionActions"))}</label>
          <select id="pipeline-scenario-select" class="pipeline-toolbar__select" data-role="scenario-select">
            ${scenarioOptionsHtml}
          </select>
          <button type="button" class="btn btn--gold" data-action="simulate" data-role="btn-simulate">
            ${spriteIcon("i-zap", "icon--sm")}
            <span>${escapeHtml(i18n.t("nav.quickSimulate"))}</span>
          </button>
        </div>

        <div class="pipeline-toolbar__group">
          <button type="button" class="btn btn--primary" data-action="animate" data-role="btn-animate">
            ${spriteIcon("i-play", "icon--sm")}
            <span data-role="animate-label">${escapeHtml(i18n.t("pipeline.animateFlow"))}</span>
          </button>
          <button type="button" class="btn btn--ghost" data-action="clear-sim" data-role="btn-clear">
            ${spriteIcon("i-trash", "icon--sm")}
            <span>${escapeHtml(i18n.t("scenario.clear"))}</span>
          </button>
        </div>
      </div>

      <section class="pipeline-stage">
        <div class="pipeline-stage__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${escapeHtml(i18n.t("pipeline.title"))}</span>
            <h2 class="panel__title">${escapeHtml(i18n.t("pipeline.liveFlow"))}</h2>
          </div>
          <div class="flex-row flex-wrap gap-3">
            <span class="badge badge--neutral"><span class="live-dot live-dot--idle"></span>${escapeHtml(i18n.t("pipeline.legendIdle"))}</span>
            <span class="badge badge--ok"><span class="live-dot"></span>${escapeHtml(i18n.t("pipeline.legendOk"))}</span>
            <span class="badge badge--warn"><span class="live-dot live-dot--warn"></span>${escapeHtml(i18n.t("pipeline.legendWarn"))}</span>
            <span class="badge badge--error"><span class="live-dot live-dot--error"></span>${escapeHtml(i18n.t("pipeline.legendError"))}</span>
          </div>
        </div>

        <div class="pipeline-stage__canvas" data-role="pipeline-canvas">
          <svg class="pipeline-svg-overlay" data-role="pipeline-svg" aria-hidden="true"></svg>
          <div class="pipeline-rows">${cardsHtml}</div>
        </div>
      </section>

      <section class="panel" data-role="recent-flows-panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${escapeHtml(i18n.t("traces.listTitle"))}</span>
            <h2 class="panel__title">${escapeHtml(i18n.t("overview.recentTracesTitle"))}</h2>
          </div>
          <div class="panel__actions">
            ${renderTileDismissButton(RECENT_FLOWS_TILE_ID, i18n)}
          </div>
        </div>
        <div class="panel__body" data-role="recent-flows"></div>
      </section>
    `;

    const canvasEl = qs<HTMLElement>("[data-role='pipeline-canvas']", this.root);
    const svgEl = this.root.querySelector<SVGSVGElement>("[data-role='pipeline-svg']");

    if (canvasEl !== null && svgEl !== null) {
      this.#canvas = new PipelineCanvas(canvasEl, svgEl, (animating) => {
        this.#animating = animating;
        this.#syncToolbarButtons();
      });
    }

    this.#syncLayoutPanels();
    this.#updateFlowsList();
    this.#syncToolbarButtons();
  }

  #syncLayoutPanels(): void {
    const restoreHost = qs<HTMLElement>("[data-role='pipeline-restore']", this.root);
    if (restoreHost !== null) {
      restoreHost.innerHTML = renderRestoreBar(PIPELINE_PREFIX, this.#ctx.layout, this.#ctx.i18n);
    }

    const flowsPanel = qs<HTMLElement>("[data-role='recent-flows-panel']", this.root);
    if (flowsPanel !== null) {
      const hidden = this.#ctx.layout.isDismissed(RECENT_FLOWS_TILE_ID);
      flowsPanel.classList.toggle("is-hidden", hidden);
    }
  }

  #updateMetricsAndFlows(): void {
    this.#updateCardMetrics();
    this.#updateFlowsList();
  }

  #updateCardMetrics(): void {
    const nodeMetrics = this.#ctx.store.get("nodeMetrics");
    const reqLabel = this.#ctx.i18n.t("pipeline.requests");

    for (const node of PIPELINE_NODES) {
      const metrics = nodeMetrics[node.id];
      const countEl = qs<HTMLElement>(`[data-metric-count="${node.id}"]`, this.root);
      const latencyEl = qs<HTMLElement>(`[data-metric-latency="${node.id}"]`, this.root);
      const dotEl = qs<HTMLElement>(`[data-metric-dot="${node.id}"]`, this.root);

      if (countEl !== null) {
        countEl.textContent = `${metrics.count} ${reqLabel}`;
      }
      if (latencyEl !== null) {
        latencyEl.textContent = formatLatencyMs(metrics.lastLatencyMs);
      }
      if (dotEl !== null) {
        dotEl.className = healthDotClass(metrics.status);
      }
    }
  }

  #updateFlowsList(): void {
    const container = qs<HTMLElement>("[data-role='recent-flows']", this.root);
    if (container === null) {
      return;
    }

    const traces = this.#ctx.store.get("traces");
    const { i18n } = this.#ctx;

    if (traces.length === 0) {
      container.innerHTML = `
        <div class="empty-state">
          <span class="empty-state__icon">${spriteIcon("i-git-branch", "icon--md")}</span>
          <p class="empty-state__text">${escapeHtml(i18n.t("pipeline.noHops"))}</p>
        </div>
      `;
      return;
    }

    const selectedId = this.#activeTraceId ?? this.#ctx.store.get("selectedTraceId");

    container.innerHTML = `
      <div class="recent-flows-grid">
        ${traces
          .slice(0, 12)
          .map((trace) => {
            const isSelected = trace.request_id === selectedId;
            const badgeClass = traceStatusBadgeClass(trace.status, trace.outcome);
            const badgeLabel = trace.outcome ?? trace.status;
            return `
              <article
                class="flow-card tile tile--interactive${isSelected ? " is-selected" : ""}"
                data-action="select-flow"
                data-request-id="${escapeAttr(trace.request_id)}"
                role="button"
                tabindex="0"
              >
                <div class="flow-card__head">
                  <span class="flow-card__id">${escapeHtml(trace.request_id)}</span>
                  <span class="${badgeClass}">${escapeHtml(badgeLabel)}</span>
                </div>
                <div class="flow-card__summary">
                  ${escapeHtml(trace.flow_kind)} · ${escapeHtml(i18n.t("traces.hopsCount", { count: trace.hops.length }))} · ${Math.round(trace.total_duration_ms)} ms
                </div>
                <div class="flow-card__meta">
                  <span>${escapeHtml(trace.current_node)}</span>
                  <button
                    type="button"
                    class="btn btn--sm btn--ghost"
                    data-action="open-waterfall"
                    data-request-id="${escapeAttr(trace.request_id)}"
                  >
                    <span>${escapeHtml(i18n.t("overview.inspectTrace"))}</span>
                    ${spriteIcon("i-arrow-right", "icon--sm")}
                  </button>
                </div>
              </article>
            `;
          })
          .join("")}
      </div>
    `;
  }

  #syncToolbarButtons(): void {
    const simBtn = qs<HTMLButtonElement>("[data-role='btn-simulate']", this.root);
    const clearBtn = qs<HTMLButtonElement>("[data-role='btn-clear']", this.root);
    const animLabel = qs<HTMLElement>("[data-role='animate-label']", this.root);

    if (simBtn !== null) {
      simBtn.disabled = this.#busy;
    }
    if (clearBtn !== null) {
      clearBtn.disabled = this.#busy;
    }
    if (animLabel !== null) {
      animLabel.textContent = this.#ctx.i18n.t(
        this.#animating ? "pipeline.stopAnimation" : "pipeline.animateFlow",
      );
    }
  }
}
