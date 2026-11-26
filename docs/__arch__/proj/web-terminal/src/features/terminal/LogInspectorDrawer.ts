import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { escapeAttr, escapeHtml, qs } from "../../core/Dom.ts";
import { LogFilterEngine } from "../../domain/logFilter.ts";
import type { LogEntry } from "../../domain/types.ts";
import { spriteIcon } from "../ui/icons.ts";

const JSON_TOKEN_PATTERN =
  /"(?:\\u[0-9a-fA-F]{4}|\\[^u]|[^\\"])*"(?:\s*:)?|\b(?:true|false|null)\b|-?\d+(?:\.\d*)?(?:[eE][+-]?\d+)?/g;

export function formatHighlightedJson(entry: LogEntry): string {
  const raw = JSON.stringify(entry, null, 2);
  return raw.replace(JSON_TOKEN_PATTERN, (match) => {
    if (match.startsWith('"')) {
      const escaped = escapeHtml(match);
      if (match.endsWith(":")) {
        return `<span class="json-key">${escaped}</span>`;
      }
      return `<span class="json-str">${escaped}</span>`;
    }
    if (match === "true" || match === "false") {
      return `<span class="json-bool">${match}</span>`;
    }
    if (match === "null") {
      return `<span class="json-null">${match}</span>`;
    }
    return `<span class="json-num">${match}</span>`;
  });
}

export class LogInspectorDrawer extends Component<HTMLElement> {
  readonly #ctx: AppContext;
  readonly #backdrop: HTMLElement | null;

  #titleEl: HTMLElement | null = null;
  #eyebrowEl: HTMLElement | null = null;
  #closeBtn: HTMLButtonElement | null = null;
  #bodyEl: HTMLElement | null = null;

  public constructor(root: HTMLElement, backdrop: HTMLElement | null, ctx: AppContext) {
    super(root);
    this.#backdrop = backdrop;
    this.#ctx = ctx;
  }

  protected override onMount(): void {
    this.#titleEl = qs<HTMLElement>("#inspector-title", this.root);
    this.#eyebrowEl = qs<HTMLElement>(".eyebrow", this.root);
    this.#closeBtn = qs<HTMLButtonElement>("#inspector-close", this.root);
    this.#bodyEl = qs<HTMLElement>("#inspector-body", this.root);

    if (this.#closeBtn !== null) {
      this.on(this.#closeBtn, "click", () => {
        this.#ctx.store.closeInspector();
      });
    }

    if (this.#backdrop !== null) {
      this.on(this.#backdrop, "click", () => {
        this.#ctx.store.closeInspector();
      });
    }

    this.on(document, "keydown", (event) => {
      if (event.key === "Escape" && this.#ctx.store.get("drawerOpen")) {
        this.#ctx.store.closeInspector();
      }
    });

    this.on(this.root, "click", (event) => {
      const target = event.target instanceof Element ? event.target : null;
      const actionEl = target?.closest<HTMLElement>("[data-action]");
      if (actionEl === null || actionEl === undefined) {
        return;
      }

      const entry = this.#ctx.store.getSelectedLog();
      if (entry === null) {
        return;
      }

      const action = actionEl.dataset["action"];
      switch (action) {
        case "copy-json":
          void this.#copyJson(entry);
          break;
        case "filter-trace":
          if (entry.request_id !== null) {
            this.#ctx.store.openTraceInTerminal(entry.request_id);
            this.#ctx.store.closeInspector();
          }
          break;
        case "open-waterfall":
          if (entry.request_id !== null) {
            this.#ctx.store.openTrace(entry.request_id);
            this.#ctx.store.closeInspector();
          }
          break;
        case "filter-service":
          this.#ctx.store.openServiceInTerminal(entry.service);
          this.#ctx.store.closeInspector();
          break;
        case "filter-file":
          this.#ctx.store.openFileInTerminal(entry.file_path);
          this.#ctx.store.closeInspector();
          break;
        case "toggle-bookmark":
          this.#ctx.store.toggleBookmark(entry.id);
          break;
        default:
          break;
      }
    });

    this.own(this.#ctx.store.subscribe("drawerOpen", () => this.#render()));
    this.own(this.#ctx.store.subscribe("selectedLogId", () => this.#render()));
    this.own(this.#ctx.store.subscribe("bookmarks", () => this.#render()));
    this.own(this.#ctx.i18n.subscribe(() => this.#render()));

    this.#render();
  }

  async #copyJson(entry: LogEntry): Promise<void> {
    const text = JSON.stringify(entry, null, 2);
    try {
      await navigator.clipboard.writeText(text);
      this.#ctx.toast.show(this.#ctx.i18n.t("toast.copiedJson"), "ok");
    } catch {
      this.#ctx.toast.show(this.#ctx.i18n.t("toast.copyFailed"), "error");
    }
  }

  #render(): void {
    const { store, i18n } = this.#ctx;
    const isOpen = store.get("drawerOpen");
    const entry = store.getSelectedLog();
    const visible = isOpen && entry !== null;

    this.root.classList.toggle("is-open", visible);
    this.root.setAttribute("aria-hidden", visible ? "false" : "true");

    if (this.#backdrop !== null) {
      this.#backdrop.classList.toggle("is-open", visible);
      this.#backdrop.setAttribute("aria-hidden", visible ? "false" : "true");
    }

    if (this.#eyebrowEl !== null) {
      this.#eyebrowEl.textContent = i18n.t("drawer.title");
    }

    if (this.#closeBtn !== null) {
      const closeLabel = i18n.t("drawer.close");
      this.#closeBtn.setAttribute("aria-label", closeLabel);
      this.#closeBtn.setAttribute("title", closeLabel);
    }

    if (!visible || entry === null) {
      if (this.#titleEl !== null) {
        this.#titleEl.textContent = i18n.t("drawer.title");
      }
      return;
    }

    if (this.#titleEl !== null) {
      this.#titleEl.textContent = `#${entry.id} · ${entry.service}`;
    }

    if (this.#bodyEl === null) {
      return;
    }

    const severity = LogFilterEngine.severityCssModifier(entry.level);
    const isBookmarked = store.get("bookmarks").has(entry.id);
    const fieldPairs = Object.entries(entry.fields);

    const metadataCells: Array<readonly [string, string]> = [
      [i18n.t("drawer.fieldTimestamp"), entry.timestamp],
      [i18n.t("drawer.fieldLevel"), entry.level.toUpperCase()],
      [i18n.t("drawer.fieldCategory"), entry.category],
      [i18n.t("drawer.fieldService"), entry.service],
      [i18n.t("drawer.fieldNode"), entry.node || "—"],
      [i18n.t("drawer.fieldTarget"), entry.target || "—"],
      [i18n.t("drawer.fieldRequestId"), entry.request_id ?? "—"],
      [i18n.t("drawer.fieldSpan"), entry.span ?? "—"],
      [
        i18n.t("drawer.fieldDuration"),
        entry.duration_ms !== null ? `${Math.round(entry.duration_ms)} ms` : "—",
      ],
      [i18n.t("drawer.fieldDecision"), entry.decision ?? "—"],
      [i18n.t("drawer.fieldOutcome"), entry.outcome ?? "—"],
      [i18n.t("drawer.fieldFile"), `${entry.file_path}:${entry.line_number}`],
      [i18n.t("drawer.fieldFormat"), entry.format_id],
    ];

    const fieldsHtml =
      fieldPairs.length === 0
        ? `<p class="text-muted">${escapeHtml(i18n.t("drawer.noFields"))}</p>`
        : `
          <div class="drawer__meta-grid">
            ${fieldPairs
              .map(
                ([key, value]) => `
                  <div class="drawer__meta-cell">
                    <span class="drawer__meta-key">${escapeHtml(key)}</span>
                    <span class="drawer__meta-val">${escapeHtml(value)}</span>
                  </div>
                `,
              )
              .join("")}
          </div>
        `;

    const reqButtons =
      entry.request_id !== null
        ? `
          <button type="button" class="btn btn--sm btn--primary" data-action="open-waterfall">
            ${spriteIcon("i-activity", "icon--sm")}
            <span>${escapeHtml(i18n.t("overview.inspectTrace"))}</span>
          </button>
          <button type="button" class="btn btn--sm" data-action="filter-trace">
            ${spriteIcon("i-terminal", "icon--sm")}
            <span>${escapeHtml(i18n.t("drawer.filterByTrace"))}</span>
          </button>
        `
        : "";

    this.#bodyEl.innerHTML = `
      <div class="drawer__meta-cell">
        <div class="flex-row flex-wrap gap-2">
          <span class="log-row__level log-row__level--${severity}">${escapeHtml(entry.level.toUpperCase())}</span>
          <span class="badge badge--neutral">${escapeHtml(entry.service)}</span>
          ${entry.simulated ? `<span class="badge badge--gold">${escapeHtml(i18n.t("terminal.simulatedBadge"))}</span>` : ""}
        </div>
        <div class="log-row__msg">${escapeHtml(entry.message)}</div>
      </div>

      <div class="drawer__actions">
        <button type="button" class="btn btn--sm" data-action="copy-json">
          ${spriteIcon("i-copy", "icon--sm")}
          <span>${escapeHtml(i18n.t("drawer.copyJson"))}</span>
        </button>
        ${reqButtons}
        <button type="button" class="btn btn--sm" data-action="filter-service">
          <span>${escapeHtml(i18n.t("drawer.filterByService"))}</span>
        </button>
        <button type="button" class="btn btn--sm" data-action="filter-file">
          <span>${escapeHtml(i18n.t("drawer.filterByFile"))}</span>
        </button>
        <button
          type="button"
          class="btn btn--sm${isBookmarked ? " is-active" : ""}"
          data-action="toggle-bookmark"
          aria-pressed="${isBookmarked ? "true" : "false"}"
        >
          ${spriteIcon("i-star", "icon--sm")}
          <span>${escapeHtml(i18n.t(isBookmarked ? "drawer.bookmarked" : "drawer.bookmark"))}</span>
        </button>
      </div>

      <section>
        <h3 class="panel__eyebrow">${escapeHtml(i18n.t("drawer.metadata"))}</h3>
        <div class="drawer__meta-grid">
          ${metadataCells
            .map(
              ([label, value]) => `
                <div class="drawer__meta-cell">
                  <span class="drawer__meta-key">${escapeHtml(label)}</span>
                  <span class="drawer__meta-val" title="${escapeAttr(value)}">${escapeHtml(value)}</span>
                </div>
              `,
            )
            .join("")}
        </div>
      </section>

      <section>
        <h3 class="panel__eyebrow">${escapeHtml(i18n.t("drawer.fields"))}</h3>
        ${fieldsHtml}
      </section>

      <section>
        <h3 class="panel__eyebrow">${escapeHtml(i18n.t("drawer.rawJson"))}</h3>
        <pre class="json-pre">${formatHighlightedJson(entry)}</pre>
      </section>
    `;
  }
}
