import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { escapeAttr, escapeHtml } from "../../core/Dom.ts";
import { PIPELINE_NODES } from "../../domain/pipelineModel.ts";
import {
  formatLatencyMs,
  healthDotClass,
  pipelineNodeIcon,
  spriteIcon,
} from "../ui/icons.ts";
import {
  handleTileControlAction,
  renderRestoreBar,
  renderTileControls,
} from "../ui/tileControls.ts";

const SERVICES_PREFIX = "services:";

export class ServicesView extends Component<HTMLElement> {
  readonly #ctx: AppContext;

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
      if (action === "open-service") {
        const service = actionEl.dataset["service"];
        if (service !== undefined && service.length > 0) {
          this.#ctx.store.openServiceInTerminal(service);
        }
      } else if (action === "open-pipeline") {
        this.#ctx.store.setActiveView("pipeline");
      }
    });

    this.on(this.root, "keydown", (event) => {
      if (event.key !== "Enter" && event.key !== " ") {
        return;
      }
      const target = event.target instanceof HTMLElement ? event.target : null;
      if (target === null || target.tagName === "BUTTON") {
        return;
      }
      if (target.dataset["action"] === "open-service") {
        event.preventDefault();
        const service = target.dataset["service"];
        if (service !== undefined && service.length > 0) {
          this.#ctx.store.openServiceInTerminal(service);
        }
      }
    });

    const rerender = (): void => {
      if (this.#ctx.store.get("activeView") === "services") {
        this.#render();
      }
    };

    this.own(this.#ctx.store.subscribe("activeView", rerender));
    this.own(this.#ctx.store.subscribe("nodeMetrics", rerender));
    this.own(this.#ctx.store.subscribe("services", rerender));
    this.own(this.#ctx.layout.subscribe(rerender));
    this.own(this.#ctx.i18n.subscribe(() => this.#render()));

    this.#render();
  }

  #render(): void {
    const { store, i18n, layout } = this.#ctx;
    const nodeMetrics = store.get("nodeMetrics");

    const visibleNodes = PIPELINE_NODES.filter(
      (node) => !layout.isDismissed(`${SERVICES_PREFIX}${node.id}`),
    );

    const cardsHtml =
      visibleNodes.length === 0
        ? `
          <div class="panel">
            <div class="panel__body">
              <div class="empty-state">
                <span class="empty-state__icon">${spriteIcon("i-layers", "icon--md")}</span>
                <p class="empty-state__text">${escapeHtml(i18n.t("overview.servicesEmpty"))}</p>
              </div>
            </div>
          </div>
        `
        : `
          <div class="grid-services">
            ${visibleNodes
              .map((node) => {
                const tileId = `${SERVICES_PREFIX}${node.id}`;
                const wideClass = layout.isWideTile(tileId) ? " tile-wide" : "";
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
                  const stateKey =
                    metrics.status === "ok" ? "pipeline.legendOk" : "pipeline.legendIdle";
                  const badgeCls = metrics.status === "ok" ? "badge--ok" : "badge--neutral";
                  chips.push(`<span class="badge ${badgeCls}">${escapeHtml(i18n.t(stateKey))}</span>`);
                }

                return `
                  <article
                    class="service-card tile tile--interactive${wideClass}"
                    data-tile-id="${escapeAttr(tileId)}"
                    data-action="open-service"
                    data-service="${escapeAttr(node.filterService)}"
                    role="button"
                    tabindex="0"
                  >
                    <div class="service-card__head">
                      <div class="service-card__ident">
                        <span class="service-card__icon">${spriteIcon(pipelineNodeIcon(node.icon), "icon--md")}</span>
                        <div class="service-card__titles">
                          <span class="service-card__name">${escapeHtml(i18n.t(node.titleKey))}</span>
                          <span class="service-card__role">${escapeHtml(i18n.t(node.subtitleKey))}</span>
                        </div>
                      </div>
                      <div class="flex-row gap-2">
                        <span class="${dotClass}" aria-hidden="true"></span>
                        ${renderTileControls(tileId, layout, i18n, { resizable: true })}
                      </div>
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
                  </article>
                `;
              })
              .join("")}
          </div>
        `;

    this.root.innerHTML = `
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${escapeHtml(i18n.t("services.title"))}</h1>
          <p class="view-header__subtitle">${escapeHtml(i18n.t("services.subtitle"))}</p>
        </div>
        <div class="view-header__actions">
          <button type="button" class="btn btn--sm" data-action="open-pipeline">
            ${spriteIcon("i-git-branch", "icon--sm")}
            <span>${escapeHtml(i18n.t("overview.viewPipeline"))}</span>
          </button>
        </div>
      </header>

      ${renderRestoreBar(SERVICES_PREFIX, layout, i18n)}
      ${cardsHtml}
    `;
  }
}
