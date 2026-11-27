import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { useConsoleStore } from "@/store/useConsoleStore";
import { makeEntry, makeHop, makeTrace } from "@/test/fixtures";
import { PipelineWorkspace } from "./PipelineWorkspace";
import { PIPELINE_NODES } from "./pipelineGraph";

const initialState = useConsoleStore.getState();

beforeEach(() => {
  useConsoleStore.setState(initialState, true);
  useConsoleStore.setState({ locale: "en" });
});

describe("PipelineWorkspace", () => {
  it("renders the nine pipeline nodes", () => {
    render(<PipelineWorkspace />);
    for (const node of PIPELINE_NODES) {
      expect(screen.getByTestId(`pipeline-node-${node.id}`)).toBeInTheDocument();
    }
    expect(screen.getByText(/Live topology unavailable/)).toBeInTheDocument();
  });

  it("disables Animate Flow and Clear Simulated with reasons when there is nothing to act on", () => {
    render(<PipelineWorkspace />);
    const animate = screen.getByRole("button", { name: /Animate Flow/ });
    expect(animate).toBeDisabled();
    expect(animate.parentElement).toHaveAttribute(
      "title",
      "No trace to animate yet: run a simulation first.",
    );
    expect(screen.getByRole("button", { name: /Clear Simulated/ })).toBeDisabled();
    expect(screen.getByText(/Run a simulation to visualise/)).toBeInTheDocument();
  });

  it("lists recent flows and enables animation once a trace exists", () => {
    useConsoleStore.setState({
      traces: [makeTrace({ request_id: "req-abcdef123456", hops: [makeHop()] })],
      entries: [makeEntry(1, { simulated: true })],
    });
    render(<PipelineWorkspace />);
    expect(screen.getByRole("button", { name: /Clear Simulated/ })).toBeEnabled();

    const animate = screen.getByRole("button", { name: /Animate Flow/ });
    expect(animate).toBeEnabled();
    fireEvent.click(animate);
    expect(screen.getByRole("button", { name: /Stop/ })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: /req-abcdef12/ })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
  });

  it("opens a node's logs on click", () => {
    render(<PipelineWorkspace />);
    fireEvent.click(screen.getByTestId("pipeline-node-gateway"));
    const state = useConsoleStore.getState();
    expect(state.tabs[0]?.service).toBe("gateway");
  });
});
