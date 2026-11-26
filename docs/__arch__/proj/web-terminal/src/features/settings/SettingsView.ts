import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { escapeAttr, escapeHtml } from "../../core/Dom.ts";
import type { LogLevelName, LogLevelScope, LogLevelView } from "../../domain/types.ts";
import type { TranslationKey } from "../../i18n/TranslationDictionary.ts";
import { toggleRuntimeCapture } from "../ui/actions.ts";
import { extractErrorMessage, spriteIcon } from "../ui/icons.ts";
import {
  handleTileControlAction,
  renderRestoreBar,
  renderTileDismissButton,
} from "../ui/tileControls.ts";

const SETTINGS_PREFIX = "settings:";
const CAPTURE_TILE_ID = "settings:capture";
const LOG_LEVEL_TILE_ID = "settings:log-level";
const PARSERS_TILE_ID = "settings:parsers";

interface LevelCardSpec {
  readonly level: LogLevelName;
  readonly titleKey: TranslationKey;
  readonly descKey: TranslationKey;
}

const LEVEL_SPECS: readonly LevelCardSpec[] = [
  { level: "off", titleKey: "level.off", descKey: "level.offDesc" },
  { level: "important", titleKey: "level.important", descKey: "level.importantDesc" },
  { level: "all", titleKey: "level.all", descKey: "level.allDesc" },
] as const;

const SCOPES: readonly { readonly scope: LogLevelScope; readonly labelKey: TranslationKey }[] = [
  { scope: "both", labelKey: "settings.scopeBoth" },
  { scope: "local", labelKey: "settings.scopeLocal" },
  { scope: "docker", labelKey: "settings.scopeDocker" },
] as const;

function isLogLevelName(value: string): value is LogLevelName {
  return value === "off" || value === "important" || value === "all";
}

function isLogLevelScope(value: string): value is LogLevelScope {
  return value === "both" || value === "local" || value === "docker";
}

export function resolveActiveLevelForScope(
  logLevel: LogLevelView,
  scope: LogLevelScope,
): string | null {
  const localLower = logLevel.local.toLowerCase();
  const dockerLower = logLevel.docker.toLowerCase();
  if (scope === "docker") {
    return dockerLower;
  }
  if (scope === "local") {
    return localLower;
  }
  return localLower === dockerLower ? localLower : null;
}

export class SettingsView extends Component<HTMLElement> {
  readonly #ctx: AppContext;
  #scope: LogLevelScope = "both";
  #busy = false;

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
        case "toggle-runtime":
          void this.#handleRuntimeToggle();
          break;
        case "set-scope": {
          const scope = actionEl.dataset["scope"];
          if (scope !== undefined && isLogLevelScope(scope)) {
            this.#scope = scope;
            this.#render();
          }
          break;
        }
        case "set-level": {
          const level = actionEl.dataset["level"];
          if (level !== undefined && isLogLevelName(level)) {
            void this.#handleSetLogLevel(level);
          }
          break;
        }
        case "refresh-all":
          void this.#ctx.stream.refreshAll();
          break;
        default:
          break;
      }
    });

    const rerender = (): void => {
      if (this.#ctx.store.get("activeView") === "settings") {
        this.#render();
      }
    };

    this.own(this.#ctx.store.subscribe("activeView", rerender));
    this.own(this.#ctx.store.subscribe("runtimeEnabled", rerender));
    this.own(this.#ctx.store.subscribe("logLevel", rerender));
    this.own(this.#ctx.store.subscribe("parsers", rerender));
    this.own(this.#ctx.layout.subscribe(rerender));
    this.own(this.#ctx.i18n.subscribe(() => this.#render()));

    this.#render();
  }

  async #handleRuntimeToggle(): Promise<void> {
    if (this.#busy) {
      return;
    }

    this.#busy = true;
    this.#render();
    try {
      await toggleRuntimeCapture(this.#ctx);
    } finally {
      this.#busy = false;
      this.#render();
    }
  }

  async #handleSetLogLevel(level: LogLevelName): Promise<void> {
    if (this.#busy) {
      return;
    }

    this.#busy = true;
    this.#render();

    try {
      const updated = await this.#ctx.api.setLogLevel(level, this.#scope, this.#ctx.signal);
      this.#ctx.store.setLogLevel(updated);
      this.#ctx.toast.show(
        this.#ctx.i18n.t("toast.logLevelUpdated", {
          local: updated.local,
          docker: updated.docker,
        }),
        "ok",
      );
    } catch (error) {
      this.#ctx.toast.show(
        this.#ctx.i18n.t("toast.logLevelError", { message: extractErrorMessage(error) }),
        "error",
      );
    } finally {
      this.#busy = false;
      this.#render();
    }
  }

  #render(): void {
    const { store, i18n, layout } = this.#ctx;
    const runtimeEnabled = store.get("runtimeEnabled");
    const logLevel = store.get("logLevel");
    const parsers = store.get("parsers");

    const activeLevelForScope = resolveActiveLevelForScope(logLevel, this.#scope);

    const scopeButtonsHtml = SCOPES.map(({ scope, labelKey }) => {
      const isActive = this.#scope === scope;
      return `
        <button
          type="button"
          class="segmented__btn${isActive ? " is-active" : ""}"
          data-action="set-scope"
          data-scope="${escapeAttr(scope)}"
          aria-pressed="${isActive ? "true" : "false"}"
        >${escapeHtml(i18n.t(labelKey))}</button>
      `;
    }).join("");

    const levelCardsHtml = LEVEL_SPECS.map((spec) => {
      const isActive = activeLevelForScope === spec.level;
      return `
        <button
          type="button"
          class="level-card tile tile--interactive${isActive ? " is-active" : ""}"
          data-action="set-level"
          data-level="${escapeAttr(spec.level)}"
          ${this.#busy ? "disabled" : ""}
        >
          <div class="level-card__head">
            <span class="level-card__name">${escapeHtml(i18n.t(spec.titleKey))}</span>
            ${
              isActive
                ? `<span class="badge badge--ok">${escapeHtml(i18n.t("pipeline.legendOk"))}</span>`
                : `<span class="badge badge--neutral">${escapeHtml(spec.level)}</span>`
            }
          </div>
          <p class="level-card__desc">${escapeHtml(i18n.t(spec.descKey))}</p>
        </button>
      `;
    }).join("");

    const visibleParsers = parsers.filter(
      (parser) => !layout.isDismissed(`${SETTINGS_PREFIX}parser:${parser.format_id}`),
    );

    const parsersHtml =
      visibleParsers.length === 0
        ? `<p class="text-muted">—</p>`
        : `
          <div class="parser-list">
            ${visibleParsers
              .map((parser) => {
                const parserTileId = `${SETTINGS_PREFIX}parser:${parser.format_id}`;
                return `
                  <article class="parser-card tile" data-tile-id="${escapeAttr(parserTileId)}">
                    <div class="parser-card__head">
                      <span class="parser-card__name">${escapeHtml(parser.format_id)}</span>
                      <div class="flex-row gap-2">
                        <span class="badge badge--info">LogLineParser</span>
                        ${renderTileDismissButton(parserTileId, i18n)}
                      </div>
                    </div>
                    <p class="parser-card__desc">${escapeHtml(parser.description)}</p>
                  </article>
                `;
              })
              .join("")}
          </div>
        `;

    const capturePanelHtml = layout.isDismissed(CAPTURE_TILE_ID)
      ? ""
      : `
        <section class="panel" data-tile-id="${escapeAttr(CAPTURE_TILE_ID)}">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${escapeHtml(i18n.t("nav.settings"))}</span>
              <h2 class="panel__title">${escapeHtml(i18n.t("settings.captureTitle"))}</h2>
            </div>
            <div class="panel__actions">
              <span class="badge ${runtimeEnabled ? "badge--live" : "badge--warn"}">
                ${escapeHtml(i18n.t(runtimeEnabled ? "settings.captureEnabled" : "settings.captureDisabled"))}
              </span>
              ${renderTileDismissButton(CAPTURE_TILE_ID, i18n)}
            </div>
          </div>
          <div class="panel__body">
            <div class="runtime-control">
              <div class="runtime-control__copy">
                <span class="runtime-control__title">${escapeHtml(i18n.t(runtimeEnabled ? "settings.captureEnabled" : "settings.captureDisabled"))}</span>
                <p class="runtime-control__desc">${escapeHtml(i18n.t("settings.captureDesc"))}</p>
              </div>
              <button
                type="button"
                class="btn ${runtimeEnabled ? "btn--danger" : "btn--primary"}"
                data-action="toggle-runtime"
                ${this.#busy ? "disabled" : ""}
              >
                ${spriteIcon("i-power", "icon--sm")}
                <span>${escapeHtml(i18n.t(runtimeEnabled ? "terminal.pause" : "terminal.resume"))}</span>
              </button>
            </div>
          </div>
        </section>
      `;

    const logLevelPanelHtml = layout.isDismissed(LOG_LEVEL_TILE_ID)
      ? ""
      : `
        <section class="panel" data-tile-id="${escapeAttr(LOG_LEVEL_TILE_ID)}">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${escapeHtml(i18n.t("overview.kpiLogLevel"))}</span>
              <h2 class="panel__title">${escapeHtml(i18n.t("settings.logLevelTitle"))}</h2>
              <p class="panel__subtitle">${escapeHtml(i18n.t("settings.logLevelDesc"))}</p>
            </div>
            <div class="panel__actions">
              <div class="segmented" role="group">${scopeButtonsHtml}</div>
              ${renderTileDismissButton(LOG_LEVEL_TILE_ID, i18n)}
            </div>
          </div>
          <div class="panel__body">
            <div class="level-cards">${levelCardsHtml}</div>
          </div>
          <div class="panel__foot">
            <span class="text-mono">${escapeHtml(i18n.t("settings.localLevel"))}: <strong>${escapeHtml(logLevel.local)}</strong> (${escapeHtml(i18n.t("settings.sourceLabel", { source: logLevel.local_source }))})</span>
            <span class="text-mono">${escapeHtml(i18n.t("settings.dockerLevel"))}: <strong>${escapeHtml(logLevel.docker)}</strong> (${escapeHtml(i18n.t("settings.sourceLabel", { source: logLevel.docker_source }))})</span>
          </div>
        </section>
      `;

    const parsersPanelHtml = layout.isDismissed(PARSERS_TILE_ID)
      ? ""
      : `
        <section class="panel" data-tile-id="${escapeAttr(PARSERS_TILE_ID)}">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${escapeHtml(i18n.t("drawer.fieldFormat"))}</span>
              <h2 class="panel__title">${escapeHtml(i18n.t("settings.parsersTitle"))}</h2>
              <p class="panel__subtitle">${escapeHtml(i18n.t("settings.parsersDesc"))}</p>
            </div>
            <div class="panel__actions">
              <span class="badge badge--info">${visibleParsers.length}</span>
              ${renderTileDismissButton(PARSERS_TILE_ID, i18n)}
            </div>
          </div>
          <div class="panel__body">${parsersHtml}</div>
        </section>
      `;

    const leftStackHtml =
      capturePanelHtml.length > 0 || logLevelPanelHtml.length > 0
        ? `<div class="settings-stack">${capturePanelHtml}${logLevelPanelHtml}</div>`
        : "";

    const bodyGridHtml =
      leftStackHtml.length > 0 && parsersPanelHtml.length > 0
        ? `<div class="settings-grid">${leftStackHtml}${parsersPanelHtml}</div>`
        : `${leftStackHtml}${parsersPanelHtml}`;

    this.root.innerHTML = `
      <header class="view-header">
        <div class="view-header__copy">
          <h1 class="view-header__title">${escapeHtml(i18n.t("settings.title"))}</h1>
          <p class="view-header__subtitle">${escapeHtml(i18n.t("settings.subtitle"))}</p>
        </div>
        <div class="view-header__actions">
          <button type="button" class="btn btn--sm" data-action="refresh-all">
            ${spriteIcon("i-refresh", "icon--sm")}
            <span>${escapeHtml(i18n.t("topbar.refresh"))}</span>
          </button>
        </div>
      </header>

      ${renderRestoreBar(SETTINGS_PREFIX, layout, i18n)}
      ${bodyGridHtml}
    `;
  }
}
