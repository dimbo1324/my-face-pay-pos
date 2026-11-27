import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AlertsResponse } from "@/api/types";
import { SLIDE_LOGS, useConsoleStore } from "@/store/useConsoleStore";
import { health, logEntry, probe, serviceRow, statusResponse, trace } from "./fixtures";
import { OverviewWorkspace } from "./OverviewWorkspace";

vi.mock("@/api/client", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/api/client")>();
  return {
    ...actual,
    consoleApi: {
      simulate: vi.fn(),
      getHealthServices: vi.fn(),
      getAlerts: vi.fn(),
      getFleetTerminals: vi.fn(),
    },
  };
});

const initial = useConsoleStore.getState();

function reducedMotion(): void {
  vi.stubGlobal(
    "matchMedia",
    (query: string) =>
      ({
        matches: query.includes("reduce"),
        media: query,
        onchange: null,
        addListener: () => {},
        removeListener: () => {},
        addEventListener: () => {},
        removeEventListener: () => {},
        dispatchEvent: () => false,
      }) as MediaQueryList,
  );
}

function card(name: string): HTMLElement {
  const label = screen.getAllByText(name)[0];
  const element = label?.closest(".spotlight-card");
  if (!(element instanceof HTMLElement)) throw new Error(`card ${name} not found`);
  return element;
}

beforeEach(() => {
  reducedMotion();
  useConsoleStore.setState({
    ...initial,
    locale: "en",
    status: null,
    healthServices: null,
    alerts: null,
    traces: [],
    entries: [],
    capabilities: null,
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("OverviewWorkspace", () => {
  it("shows no data rather than 100 % when nothing has been reported", () => {
    render(<OverviewWorkspace />);

    expect(screen.queryByText(/100\s*%/)).not.toBeInTheDocument();
    expect(within(card("Services healthy")).getByText("—")).toBeInTheDocument();
    expect(within(card("Payments approved")).getByText("—")).toBeInTheDocument();
    expect(within(card("Payments approved")).getByText("no data")).toBeInTheDocument();
    expect(screen.getAllByText("Waiting for health probes").length).toBeGreaterThan(0);
    expect(screen.getByText(/Not enough traces for a trend yet/)).toBeInTheDocument();
    expect(screen.getByText("No log entries indexed yet.")).toBeInTheDocument();
    expect(screen.getByRole("img", { name: /Health & approval: Services up —/ })).toBeVisible();
  });

  it("keeps the payment rate empty when only services are known (partial data)", () => {
    useConsoleStore.setState({
      healthServices: health([
        serviceRow("gateway"),
        serviceRow("identity-service", {
          healthy: false,
          live: probe(false, "timeout: global"),
          ready: probe(false, "timeout: global"),
          latencyMs: 5523,
        }),
      ]),
    });
    render(<OverviewWorkspace />);

    expect(within(card("Services healthy")).getByText("50")).toBeInTheDocument();
    expect(within(card("Payments approved")).getByText("—")).toBeInTheDocument();

    const matrix = screen.getByRole("region", { name: "Service health" });
    const down = within(matrix).getByRole("button", { name: "identity-service: down" });
    expect(down).toHaveTextContent("ready: failed (timeout: global)");
    expect(down).not.toHaveTextContent("ready: ok");
    expect(down).toHaveTextContent("5523 ms");
  });

  it("renders populated metrics, flows and cleaned alert rows", () => {
    useConsoleStore.setState({
      status: statusResponse({
        error_count: 2,
        warn_count: 3,
        categories: [
          { category: "services", file_count: 1, entry_count: 30 },
          { category: "xtask", file_count: 1, entry_count: 10 },
        ],
      }),
      healthServices: health([serviceRow("gateway"), serviceRow("payment-adapter")], {
        paymentsTotal: 10,
        paymentsApproved: 9,
        paymentsStuck: 1,
        identificationsTotal: 4,
        matchRatePct: 75,
      }),
      traces: [
        trace("req-0001", { updated_at: "2026-11-26T21:00:01Z", total_duration_ms: 120 }),
        trace("req-0002", { updated_at: "2026-11-26T21:00:02Z", total_duration_ms: 240 }),
      ],
      entries: [
        logEntry({ id: 501, level: "ERROR", category: "reports", message: '"error": null' }),
        logEntry({ id: 502, level: "WARN", service: "gateway", message: "nonce replay rejected" }),
      ],
    });
    render(<OverviewWorkspace />);

    expect(within(card("Payments approved")).getByText("90")).toBeInTheDocument();
    expect(within(card("Payments approved")).getByText("9/10 · 1 stuck")).toBeInTheDocument();
    expect(within(card("Errors / warnings")).getByText("2 / 3")).toBeInTheDocument();
    expect(screen.getByRole("img", { name: "Trace latency trend" })).toBeInTheDocument();
    expect(screen.getByRole("img", { name: /Match rate 75%/ })).toBeInTheDocument();

    const activity = screen.getByRole("region", { name: "Recent alerts & flows" });
    expect(within(activity).getByText("nonce replay rejected")).toBeInTheDocument();
    expect(within(activity).queryByText(/null/)).not.toBeInTheDocument();
    expect(within(activity).getByText("req-0002")).toBeInTheDocument();
  });

  it("opens the service logs when a health row is chosen", () => {
    useConsoleStore.setState({ healthServices: health([serviceRow("gateway")]) });
    render(<OverviewWorkspace />);

    fireEvent.click(screen.getByRole("button", { name: "gateway: healthy" }));

    expect(useConsoleStore.getState().activeSlide).toBe(SLIDE_LOGS);
  });

  it("warns when Prometheus is configured but unreachable", () => {
    const alerts: AlertsResponse = {
      prometheusConfigured: true,
      prometheusConnected: false,
      grafanaUrl: "",
      alerts: [],
    };
    useConsoleStore.setState({ alerts });
    render(<OverviewWorkspace />);

    expect(screen.getByRole("status")).toHaveTextContent("Prometheus is unreachable");
  });

  it("lists firing Prometheus alerts from labels and annotations", () => {
    useConsoleStore.setState({
      alerts: {
        prometheusConfigured: true,
        prometheusConnected: true,
        grafanaUrl: "http://127.0.0.1:3000",
        alerts: [
          {
            labels: { alertname: "PaymentsStuck", severity: "critical" },
            annotations: { summary: "Payments stuck for 5m" },
            state: "firing",
            activeAt: "2026-11-26T20:00:00Z",
            value: "3",
          },
        ],
      },
    });
    render(<OverviewWorkspace />);

    const banner = screen.getByRole("alert");
    expect(banner).toHaveTextContent("Prometheus alerts (1)");
    expect(banner).toHaveTextContent("PaymentsStuck · critical · firing");
    expect(screen.getByRole("link", { name: "Grafana" })).toHaveAttribute(
      "href",
      "http://127.0.0.1:3000",
    );
  });

  it("truncates the output directory and exposes it as a tooltip", () => {
    useConsoleStore.setState({ status: statusResponse() });
    render(<OverviewWorkspace />);

    const chip = screen.getByTitle(/Output directory: C:\/very\/long\/path/);
    expect(chip.querySelector(".truncate")).not.toBeNull();
  });

  it("reports a failed simulation instead of pretending it ran", async () => {
    const runSimulation = vi.fn().mockRejectedValue(new Error("backend down"));
    useConsoleStore.setState({ runSimulation });
    render(<OverviewWorkspace />);

    fireEvent.click(screen.getByRole("button", { name: "Simulate payment" }));

    expect(runSimulation).toHaveBeenCalledWith("happy_payment");
    expect(await screen.findByRole("button", { name: "Simulate payment" })).toBeEnabled();
  });
});
