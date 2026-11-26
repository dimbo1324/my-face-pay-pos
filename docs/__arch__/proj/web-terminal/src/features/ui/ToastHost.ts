import { Component } from "../../core/Component.ts";
import { escapeHtml } from "../../core/Dom.ts";
import { spriteIcon } from "./icons.ts";
import type { SpriteIconId } from "./icons.ts";
import type { ToastItem, ToastKind, ToastService } from "./ToastService.ts";

const MAX_VISIBLE_TOASTS = 5;
const LEAVE_ANIMATION_MS = 180;

function iconForToastKind(kind: ToastKind): SpriteIconId {
  switch (kind) {
    case "ok":
      return "i-check-circle";
    case "warn":
    case "error":
      return "i-alert-triangle";
    case "info":
      return "i-activity";
  }
}

export class ToastHost extends Component<HTMLElement> {
  readonly #toast: ToastService;
  readonly #nodes = new Map<number, HTMLElement>();
  readonly #timers = new Map<number, ReturnType<typeof setTimeout>>();

  public constructor(root: HTMLElement, toast: ToastService) {
    super(root);
    this.#toast = toast;
  }

  protected override onMount(): void {
    this.own(
      this.#toast.subscribe((event) => {
        if (event.type === "push") {
          this.#renderToast(event.toast);
        } else if (event.type === "dismiss") {
          this.#dismissToast(event.id);
        } else {
          this.#clearAll();
        }
      }),
    );

    this.on(this.root, "click", (event) => {
      const target = event.target instanceof Element ? event.target : null;
      const dismissBtn = target?.closest<HTMLElement>("[data-action='dismiss-toast']");
      if (dismissBtn === null || dismissBtn === undefined) {
        return;
      }

      const idRaw = dismissBtn.dataset["toastId"];
      const id = idRaw !== undefined ? Number(idRaw) : Number.NaN;
      if (Number.isFinite(id)) {
        this.#dismissToast(id);
      }
    });
  }

  protected override onDestroy(): void {
    this.#clearAll();
  }

  #renderToast(toast: ToastItem): void {
    while (this.#nodes.size >= MAX_VISIBLE_TOASTS) {
      const oldestKey = this.#nodes.keys().next().value;
      if (oldestKey === undefined) {
        break;
      }
      this.#removeImmediately(oldestKey);
    }

    const element = document.createElement("div");
    element.className = `toast toast--${toast.kind}`;
    element.setAttribute("role", toast.kind === "error" ? "alert" : "status");
    element.dataset["toastId"] = String(toast.id);
    element.innerHTML = `
      ${spriteIcon(iconForToastKind(toast.kind), "icon--sm")}
      <span>${escapeHtml(toast.message)}</span>
      <button type="button" class="btn btn--ghost btn--icon btn--sm" data-action="dismiss-toast" data-toast-id="${toast.id}" aria-label="Dismiss">
        ${spriteIcon("i-x", "icon--sm")}
      </button>
    `;

    this.root.appendChild(element);
    this.#nodes.set(toast.id, element);

    if (toast.durationMs > 0) {
      const timer = setTimeout(() => {
        this.#dismissToast(toast.id);
      }, toast.durationMs);
      this.#timers.set(toast.id, timer);
    }
  }

  #dismissToast(id: number): void {
    const timer = this.#timers.get(id);
    if (timer !== undefined) {
      clearTimeout(timer);
      this.#timers.delete(id);
    }

    const element = this.#nodes.get(id);
    if (element === undefined) {
      return;
    }

    element.classList.add("is-leaving");
    const leaveTimer = setTimeout(() => {
      this.#removeImmediately(id);
    }, LEAVE_ANIMATION_MS);
    this.#timers.set(id, leaveTimer);
  }

  #removeImmediately(id: number): void {
    const timer = this.#timers.get(id);
    if (timer !== undefined) {
      clearTimeout(timer);
      this.#timers.delete(id);
    }

    const element = this.#nodes.get(id);
    if (element !== undefined) {
      element.remove();
      this.#nodes.delete(id);
    }
  }

  #clearAll(): void {
    for (const timer of this.#timers.values()) {
      clearTimeout(timer);
    }
    this.#timers.clear();

    for (const element of this.#nodes.values()) {
      element.remove();
    }
    this.#nodes.clear();
  }
}
