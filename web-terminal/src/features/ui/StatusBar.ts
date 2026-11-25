import { Component } from "../../core/Component.ts";
import { qs } from "../../core/Dom.ts";
import type { I18nService } from "../../i18n/I18nService.ts";
import type { TerminalStore } from "../../services/TerminalStore.ts";

const CLOCK_TICK_INTERVAL_MS = 1000;

function formatUtcClock(date: Date): string {
  const hours = String(date.getUTCHours()).padStart(2, "0");
  const minutes = String(date.getUTCMinutes()).padStart(2, "0");
  const seconds = String(date.getUTCSeconds()).padStart(2, "0");
  return `${hours}:${minutes}:${seconds} UTC`;
}

export class StatusBar extends Component<HTMLElement> {
  readonly #store: TerminalStore;
  readonly #i18n: I18nService;

  #entriesEl: HTMLElement | null = null;
  #tracesEl: HTMLElement | null = null;
  #outDirEl: HTMLElement | null = null;
  #clockEl: HTMLElement | null = null;

  public constructor(root: HTMLElement, store: TerminalStore, i18n: I18nService) {
    super(root);
    this.#store = store;
    this.#i18n = i18n;
  }

  protected override onMount(): void {
    this.#entriesEl = qs<HTMLElement>("#status-entries", this.root);
    this.#tracesEl = qs<HTMLElement>("#status-traces", this.root);
    this.#outDirEl = qs<HTMLElement>("#status-outdir", this.root);
    this.#clockEl = qs<HTMLElement>("#status-clock", this.root);

    this.own(this.#store.subscribe("entries", () => this.#renderCounts()));
    this.own(this.#store.subscribe("traces", () => this.#renderCounts()));
    this.own(this.#store.subscribe("outDirectory", () => this.#renderOutDir()));
    this.own(this.#i18n.subscribe(() => this.#renderCounts()));

    const clockTimer = setInterval(() => {
      this.#renderClock();
    }, CLOCK_TICK_INTERVAL_MS);
    this.own(() => clearInterval(clockTimer));

    this.#renderCounts();
    this.#renderOutDir();
    this.#renderClock();
  }

  #renderCounts(): void {
    const entriesCount = this.#store.get("entries").length;
    const tracesCount = this.#store.get("traces").length;

    if (this.#entriesEl !== null) {
      this.#entriesEl.textContent = `${entriesCount} ${this.#i18n.t("topbar.entries")}`;
    }

    if (this.#tracesEl !== null) {
      this.#tracesEl.textContent = `${tracesCount} ${this.#i18n.t("topbar.traces")}`;
    }
  }

  #renderOutDir(): void {
    if (this.#outDirEl === null) {
      return;
    }

    const rawDir = this.#store.get("outDirectory").trim();
    const displayDir = rawDir.length === 0 ? "out/" : rawDir.endsWith("/") ? rawDir : `${rawDir}/`;
    this.#outDirEl.textContent = displayDir;
    this.#outDirEl.title = displayDir;
  }

  #renderClock(): void {
    if (this.#clockEl !== null) {
      this.#clockEl.textContent = formatUtcClock(new Date());
    }
  }
}
