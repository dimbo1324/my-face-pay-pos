import type { AppContext } from "../../app/AppContext.ts";
import { Component } from "../../core/Component.ts";
import { qs, qsa } from "../../core/Dom.ts";
import type { ConnectionState } from "../../domain/types.ts";
import { isSupportedLocale } from "../../i18n/languages.ts";
import { toggleRuntimeCapture } from "../ui/actions.ts";

export class TopBar extends Component<HTMLElement> {
  readonly #ctx: AppContext;

  #connBadge: HTMLElement | null = null;
  #connDot: HTMLElement | null = null;
  #connText: HTMLElement | null = null;
  #runtimeBtn: HTMLButtonElement | null = null;
  #runtimeLabel: HTMLElement | null = null;
  #themeBtn: HTMLButtonElement | null = null;
  #themeIconUse: SVGUseElement | null = null;
  #themeLabel: HTMLElement | null = null;
  #brandSub: HTMLElement | null = null;
  #langButtons: readonly HTMLButtonElement[] = [];
  #runtimeBusy = false;

  public constructor(root: HTMLElement, ctx: AppContext) {
    super(root);
    this.#ctx = ctx;
  }

  protected override onMount(): void {
    this.#connBadge = qs<HTMLElement>("#conn-badge", this.root);
    this.#connDot = this.#connBadge?.querySelector<HTMLElement>(".live-dot") ?? null;
    this.#connText = qs<HTMLElement>("#conn-text", this.root);
    this.#runtimeBtn = qs<HTMLButtonElement>("#btn-runtime", this.root);
    this.#runtimeLabel = qs<HTMLElement>("#runtime-label", this.root);
    this.#themeBtn = qs<HTMLButtonElement>("#btn-theme", this.root);
    this.#themeIconUse = this.root.querySelector<SVGUseElement>("#theme-icon-use");
    this.#themeLabel = qs<HTMLElement>("#theme-label", this.root);
    this.#brandSub = qs<HTMLElement>(".brand__sub", this.root);
    this.#langButtons = qsa<HTMLButtonElement>("[data-lang]", this.root);

    if (this.#runtimeBtn !== null) {
      this.on(this.#runtimeBtn, "click", () => {
        void this.#handleToggleRuntime();
      });
    }

    if (this.#themeBtn !== null) {
      this.on(this.#themeBtn, "click", () => {
        this.#ctx.theme.toggle();
      });
    }

    this.on(this.root, "click", (event) => {
      const target = event.target instanceof Element ? event.target : null;
      const langButton = target?.closest<HTMLButtonElement>("[data-lang]");
      if (langButton === null || langButton === undefined) {
        return;
      }

      const rawLang = langButton.dataset["lang"];
      if (rawLang !== undefined && isSupportedLocale(rawLang)) {
        this.#ctx.i18n.setLocale(rawLang);
      }
    });

    this.own(this.#ctx.store.subscribe("connection", () => this.#renderConnection()));
    this.own(this.#ctx.store.subscribe("runtimeEnabled", () => this.#renderRuntime()));
    this.own(this.#ctx.theme.subscribe(() => this.#renderTheme()));
    this.own(
      this.#ctx.i18n.subscribe(() => {
        this.#renderAll();
      }),
    );

    this.#renderAll();
  }

  async #handleToggleRuntime(): Promise<void> {
    if (this.#runtimeBusy) {
      return;
    }

    this.#runtimeBusy = true;
    if (this.#runtimeBtn !== null) {
      this.#runtimeBtn.disabled = true;
    }

    try {
      await toggleRuntimeCapture(this.#ctx);
    } finally {
      this.#runtimeBusy = false;
      if (this.#runtimeBtn !== null) {
        this.#runtimeBtn.disabled = false;
      }
    }
  }

  #renderAll(): void {
    this.#renderBrandSubtitle();
    this.#renderConnection();
    this.#renderRuntime();
    this.#renderTheme();
    this.#renderLanguageButtons();
  }

  #renderBrandSubtitle(): void {
    if (this.#brandSub !== null) {
      this.#brandSub.textContent = this.#ctx.i18n.t("nav.brandSubtitle");
    }
  }

  #renderConnection(): void {
    const state: ConnectionState = this.#ctx.store.get("connection");

    if (this.#connBadge !== null) {
      this.#connBadge.classList.toggle("is-live", state === "live");
      this.#connBadge.classList.toggle("is-paused", state === "paused" || state === "polling");
      this.#connBadge.classList.toggle("is-error", state === "offline");
    }

    if (this.#connDot !== null) {
      this.#connDot.className =
        state === "live"
          ? "live-dot"
          : state === "offline"
            ? "live-dot live-dot--error"
            : state === "paused"
              ? "live-dot live-dot--idle"
              : "live-dot live-dot--warn";
    }

    if (this.#connText !== null) {
      switch (state) {
        case "live":
          this.#connText.textContent = this.#ctx.i18n.t("topbar.statusLive");
          break;
        case "polling":
          this.#connText.textContent = this.#ctx.i18n.t("topbar.statusPolling");
          break;
        case "paused":
          this.#connText.textContent = this.#ctx.i18n.t("topbar.statusPaused");
          break;
        case "offline":
          this.#connText.textContent = this.#ctx.i18n.t("topbar.statusOffline");
          break;
      }
    }
  }

  #renderRuntime(): void {
    const enabled = this.#ctx.store.get("runtimeEnabled");

    if (this.#runtimeBtn !== null) {
      this.#runtimeBtn.classList.toggle("is-enabled", enabled);
      this.#runtimeBtn.classList.toggle("is-disabled", !enabled);
      this.#runtimeBtn.setAttribute("aria-pressed", enabled ? "true" : "false");
    }

    if (this.#runtimeLabel !== null) {
      this.#runtimeLabel.textContent = this.#ctx.i18n.t(
        enabled ? "topbar.runtimeOn" : "topbar.runtimeOff",
      );
    }
  }

  #renderTheme(): void {
    const isDark = this.#ctx.theme.theme === "dark";

    if (this.#themeIconUse !== null) {
      this.#themeIconUse.setAttribute("href", isDark ? "#i-sun" : "#i-moon");
    }

    if (this.#themeLabel !== null) {
      this.#themeLabel.textContent = this.#ctx.i18n.t(
        isDark ? "topbar.themeDark" : "topbar.themeLight",
      );
    }

    if (this.#themeBtn !== null) {
      const label = this.#ctx.i18n.t("topbar.themeToggle");
      this.#themeBtn.setAttribute("aria-label", label);
      this.#themeBtn.setAttribute("title", label);
    }
  }

  #renderLanguageButtons(): void {
    const activeLocale = this.#ctx.i18n.locale;
    for (const button of this.#langButtons) {
      const isActive = button.dataset["lang"] === activeLocale;
      button.classList.toggle("is-active", isActive);
      button.setAttribute("aria-pressed", isActive ? "true" : "false");
    }
  }
}
