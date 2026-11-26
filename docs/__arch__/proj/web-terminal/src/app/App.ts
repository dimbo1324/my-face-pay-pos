import { qs } from "../core/Dom.ts";
import { DomTranslator } from "../i18n/DomTranslator.ts";
import { FilesView } from "../features/files/FilesView.ts";
import { SidebarNav } from "../features/navigation/SidebarNav.ts";
import { TopBar } from "../features/navigation/TopBar.ts";
import { OverviewView } from "../features/overview/OverviewView.ts";
import { PipelineView } from "../features/pipeline/PipelineView.ts";
import { ServicesView } from "../features/services/ServicesView.ts";
import { SettingsView } from "../features/settings/SettingsView.ts";
import { LogInspectorDrawer } from "../features/terminal/LogInspectorDrawer.ts";
import { TerminalView } from "../features/terminal/TerminalView.ts";
import { TracesView } from "../features/traces/TracesView.ts";
import { StatusBar } from "../features/ui/StatusBar.ts";
import { ToastHost } from "../features/ui/ToastHost.ts";
import type { AppContext } from "./AppContext.ts";
import { createServices } from "./createServices.ts";

export class App {
  public readonly ctx: AppContext;
  #started = false;

  public constructor(baseUrl = "") {
    this.ctx = createServices(baseUrl);
  }

  public start(): this {
    if (this.#started) {
      return this;
    }

    this.#started = true;

    const mountShell = (): void => {
      this.#mountComponents();
      this.ctx.router.start();
      this.ctx.stream.start();
    };

    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", mountShell, {
        once: true,
        signal: this.ctx.signal,
      });
    } else {
      mountShell();
    }

    return this;
  }

  public destroy(): void {
    this.#started = false;
    this.ctx.dispose();
  }

  #mountComponents(): void {
    if (document.body !== null) {
      this.ctx.use(new DomTranslator(document.body, this.ctx.i18n).mount());
    }

    const topbarEl = qs<HTMLElement>("#topbar");
    if (topbarEl !== null) {
      this.ctx.use(new TopBar(topbarEl, this.ctx).mount());
    }

    const sidebarEl = qs<HTMLElement>("#sidebar");
    if (sidebarEl !== null) {
      this.ctx.use(new SidebarNav(sidebarEl, this.ctx).mount());
    }

    const overviewEl = qs<HTMLElement>("#view-overview");
    if (overviewEl !== null) {
      this.ctx.use(new OverviewView(overviewEl, this.ctx).mount());
    }

    const servicesEl = qs<HTMLElement>("#view-services");
    if (servicesEl !== null) {
      this.ctx.use(new ServicesView(servicesEl, this.ctx).mount());
    }

    const pipelineEl = qs<HTMLElement>("#view-pipeline");
    if (pipelineEl !== null) {
      this.ctx.use(new PipelineView(pipelineEl, this.ctx).mount());
    }

    const terminalEl = qs<HTMLElement>("#view-terminal");
    if (terminalEl !== null) {
      this.ctx.use(new TerminalView(terminalEl, this.ctx).mount());
    }

    const tracesEl = qs<HTMLElement>("#view-traces");
    if (tracesEl !== null) {
      this.ctx.use(new TracesView(tracesEl, this.ctx).mount());
    }

    const filesEl = qs<HTMLElement>("#view-files");
    if (filesEl !== null) {
      this.ctx.use(new FilesView(filesEl, this.ctx).mount());
    }

    const settingsEl = qs<HTMLElement>("#view-settings");
    if (settingsEl !== null) {
      this.ctx.use(new SettingsView(settingsEl, this.ctx).mount());
    }

    const drawerEl = qs<HTMLElement>("#inspector-drawer");
    const backdropEl = qs<HTMLElement>("#inspector-backdrop");
    if (drawerEl !== null) {
      this.ctx.use(new LogInspectorDrawer(drawerEl, backdropEl, this.ctx).mount());
    }

    const statusBarEl = qs<HTMLElement>("#statusbar");
    if (statusBarEl !== null) {
      this.ctx.use(new StatusBar(statusBarEl, this.ctx.store, this.ctx.i18n).mount());
    }

    const toastStackEl = qs<HTMLElement>("#toast-stack");
    if (toastStackEl !== null) {
      this.ctx.use(new ToastHost(toastStackEl, this.ctx.toast).mount());
    }
  }
}
