import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { escapeAttr, escapeHtml, formatBytes, formatShortTime } from "../../core/Dom.ts";
import type { LogLevelName, LogLevelScope } from "../../domain/types.ts";
import type { TranslationKey } from "../../i18n/TranslationDictionary.ts";
import { toggleRuntimeCapture } from "../ui/actions.ts";
import { extractErrorMessage, spriteIcon } from "../ui/icons.ts";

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
        case "open-file": {
          const filePath = actionEl.dataset["filePath"];
          if (filePath !== undefined && filePath.length > 0) {
            this.#ctx.store.openFileInTerminal(filePath);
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
    this.own(this.#ctx.store.subscribe("files", rerender));
    this.own(this.#ctx.store.subscribe("outDirectory", rerender));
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
    const { store, i18n } = this.#ctx;
    const runtimeEnabled = store.get("runtimeEnabled");
    const logLevel = store.get("logLevel");
    const parsers = store.get("parsers");
    const files = store.get("files");
    const outDir = store.get("outDirectory");

    const activeLevelForScope =
      this.#scope === "docker"
        ? logLevel.docker.toLowerCase()
        : logLevel.local.toLowerCase();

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

    const parsersHtml =
      parsers.length === 0
        ? `<p class="text-muted">—</p>`
        : `
          <div class="parser-list">
            ${parsers
              .map(
                (parser) => `
                  <article class="parser-card tile">
                    <div class="parser-card__head">
                      <span class="parser-card__name">${escapeHtml(parser.format_id)}</span>
                      <span class="badge badge--info">LogLineParser</span>
                    </div>
                    <p class="parser-card__desc">${escapeHtml(parser.description)}</p>
                  </article>
                `,
              )
              .join("")}
          </div>
        `;

    const filesTableHtml =
      files.length === 0
        ? `
          <div class="empty-state">
            <span class="empty-state__icon">${spriteIcon("i-folder", "icon--md")}</span>
            <p class="empty-state__text">${escapeHtml(i18n.t("settings.filesEmpty"))}</p>
          </div>
        `
        : `
          <div class="files-table-wrap">
            <table class="files-table">
              <thead>
                <tr>
                  <th>${escapeHtml(i18n.t("settings.filePath"))}</th>
                  <th>${escapeHtml(i18n.t("settings.fileCategory"))}</th>
                  <th>${escapeHtml(i18n.t("settings.fileService"))}</th>
                  <th>${escapeHtml(i18n.t("settings.fileLines"))}</th>
                  <th>${escapeHtml(i18n.t("settings.fileSize"))}</th>
                  <th>${escapeHtml(i18n.t("traces.updatedAt"))}</th>
                  <th>${escapeHtml(i18n.t("settings.fileAction"))}</th>
                </tr>
              </thead>
              <tbody>
                ${files
                  .map(
                    (file) => `
                      <tr data-action="open-file" data-file-path="${escapeAttr(file.relative_path)}">
                        <td class="file-path">${escapeHtml(file.relative_path)}</td>
                        <td><span class="badge badge--info">${escapeHtml(file.category)}</span></td>
                        <td class="text-mono">${escapeHtml(file.service)}</td>
                        <td class="text-mono">${file.line_count}</td>
                        <td class="text-mono">${escapeHtml(formatBytes(file.size_bytes))}</td>
                        <td class="text-mono">${escapeHtml(formatShortTime(file.modified_at))}</td>
                        <td>
                          <button
                            type="button"
                            class="btn btn--sm btn--ghost"
                            data-action="open-file"
                            data-file-path="${escapeAttr(file.relative_path)}"
                          >
                            <span>${escapeHtml(i18n.t("settings.openFile"))}</span>
                            ${spriteIcon("i-arrow-right", "icon--sm")}
                          </button>
                        </td>
                      </tr>
                    `,
                  )
                  .join("")}
              </tbody>
            </table>
          </div>
        `;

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

      <div class="settings-grid">
        <div class="settings-stack">
          <section class="panel">
            <div class="panel__head">
              <div class="panel__head-copy">
                <span class="panel__eyebrow">${escapeHtml(i18n.t("nav.settings"))}</span>
                <h2 class="panel__title">${escapeHtml(i18n.t("settings.captureTitle"))}</h2>
              </div>
              <span class="badge ${runtimeEnabled ? "badge--live" : "badge--warn"}">
                ${escapeHtml(i18n.t(runtimeEnabled ? "settings.captureEnabled" : "settings.captureDisabled"))}
              </span>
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

          <section class="panel">
            <div class="panel__head">
              <div class="panel__head-copy">
                <span class="panel__eyebrow">${escapeHtml(i18n.t("overview.kpiLogLevel"))}</span>
                <h2 class="panel__title">${escapeHtml(i18n.t("settings.logLevelTitle"))}</h2>
                <p class="panel__subtitle">${escapeHtml(i18n.t("settings.logLevelDesc"))}</p>
              </div>
              <div class="segmented" role="group">${scopeButtonsHtml}</div>
            </div>
            <div class="panel__body">
              <div class="level-cards">${levelCardsHtml}</div>
            </div>
            <div class="panel__foot">
              <span class="text-mono">${escapeHtml(i18n.t("settings.localLevel"))}: <strong>${escapeHtml(logLevel.local)}</strong> (${escapeHtml(i18n.t("settings.sourceLabel", { source: logLevel.local_source }))})</span>
              <span class="text-mono">${escapeHtml(i18n.t("settings.dockerLevel"))}: <strong>${escapeHtml(logLevel.docker)}</strong> (${escapeHtml(i18n.t("settings.sourceLabel", { source: logLevel.docker_source }))})</span>
            </div>
          </section>
        </div>

        <section class="panel">
          <div class="panel__head">
            <div class="panel__head-copy">
              <span class="panel__eyebrow">${escapeHtml(i18n.t("drawer.fieldFormat"))}</span>
              <h2 class="panel__title">${escapeHtml(i18n.t("settings.parsersTitle"))}</h2>
              <p class="panel__subtitle">${escapeHtml(i18n.t("settings.parsersDesc"))}</p>
            </div>
            <span class="badge badge--info">${parsers.length}</span>
          </div>
          <div class="panel__body">${parsersHtml}</div>
        </section>
      </div>

      <section class="panel">
        <div class="panel__head">
          <div class="panel__head-copy">
            <span class="panel__eyebrow">${escapeHtml(outDir)}</span>
            <h2 class="panel__title">${escapeHtml(i18n.t("settings.filesTitle"))}</h2>
            <p class="panel__subtitle">${escapeHtml(i18n.t("settings.filesDesc"))}</p>
          </div>
          <span class="badge badge--neutral">${escapeHtml(i18n.t("overview.filesCount", { count: files.length }))}</span>
        </div>
        <div class="panel__body panel__body--flush">${filesTableHtml}</div>
      </section>
    `;
  }
}
