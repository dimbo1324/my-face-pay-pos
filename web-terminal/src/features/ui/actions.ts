import type { AppContext } from "../../app/AppContext.ts";
import type { SimulationScenario } from "../../domain/types.ts";
import type { TerminalStore } from "../../services/TerminalStore.ts";
import { extractErrorMessage, scenarioLabelKey } from "./icons.ts";

export function handleLogRowAction(
  actionEl: HTMLElement,
  event: Event,
  store: TerminalStore,
  onOpenTrace?: (requestId: string) => void,
): boolean {
  const action = actionEl.dataset["action"];
  switch (action) {
    case "toggle-bookmark": {
      event.stopPropagation();
      const rawId = actionEl.dataset["logId"];
      const id = rawId !== undefined ? Number(rawId) : Number.NaN;
      if (Number.isFinite(id)) {
        store.toggleBookmark(id);
      }
      return true;
    }
    case "open-trace": {
      event.stopPropagation();
      const reqId = actionEl.dataset["requestId"];
      if (reqId !== undefined && reqId.length > 0) {
        if (onOpenTrace !== undefined) {
          onOpenTrace(reqId);
        } else {
          store.openTrace(reqId);
        }
      }
      return true;
    }
    case "inspect-log": {
      const rawId = actionEl.dataset["logId"];
      const id = rawId !== undefined ? Number(rawId) : Number.NaN;
      if (Number.isFinite(id)) {
        store.openLogInspector(id);
      }
      return true;
    }
    default:
      return false;
  }
}

export async function runSimulationScenario(
  ctx: AppContext,
  scenario: SimulationScenario,
): Promise<string | null> {
  try {
    if (scenario === "clear") {
      await ctx.api.clearSimulation(ctx.signal);
      ctx.store.clearSimulatedEntries();
      ctx.bus.emit("simulation:cleared", undefined);
      await ctx.stream.refreshAll();
      ctx.toast.show(ctx.i18n.t("toast.simulationCleared"), "info");
      return null;
    }

    const result = await ctx.api.simulate(scenario, ctx.signal);
    await ctx.stream.refreshAll();

    if (result.request_id.length > 0) {
      ctx.store.set("selectedTraceId", result.request_id);
      ctx.bus.emit("simulation:triggered", {
        scenario,
        requestId: result.request_id,
      });
    }

    const label = ctx.i18n.t(scenarioLabelKey(scenario));
    ctx.toast.show(
      ctx.i18n.t("toast.simulationStarted", {
        scenario: label,
        count: result.entries_generated,
        requestId: result.request_id,
      }),
      "ok",
    );

    return result.request_id;
  } catch (error) {
    ctx.toast.show(
      ctx.i18n.t("toast.simulationError", { message: extractErrorMessage(error) }),
      "error",
    );
    return null;
  }
}

export async function toggleRuntimeCapture(ctx: AppContext): Promise<void> {
  const nextEnabled = !ctx.store.get("runtimeEnabled");
  try {
    const response = await ctx.api.setRuntimeEnabled(nextEnabled, ctx.signal);
    ctx.store.setRuntimeEnabled(response.enabled);
    ctx.toast.show(
      ctx.i18n.t(response.enabled ? "toast.runtimeToggledOn" : "toast.runtimeToggledOff"),
      response.enabled ? "ok" : "warn",
    );
    await ctx.stream.refreshAll();
  } catch (error) {
    ctx.toast.show(
      ctx.i18n.t("toast.runtimeToggleError", { message: extractErrorMessage(error) }),
      "error",
    );
  }
}
