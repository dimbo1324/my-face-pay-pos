import { fireEvent, render, screen } from "@testing-library/react";
import { afterAll, beforeAll, beforeEach, describe, expect, it } from "vitest";
import { createDefaultTab, type LogTabState } from "@/store/logFilter";
import { useConsoleStore } from "@/store/useConsoleStore";
import { makeEntry } from "@/test/fixtures";
import { LogTerminalPane } from "./LogTerminalPane";

const initialState = useConsoleStore.getState();
const SIZE_PROPS = ["clientWidth", "clientHeight", "offsetHeight"] as const;
const originalSizes = SIZE_PROPS.map((prop) =>
  Object.getOwnPropertyDescriptor(HTMLElement.prototype, prop),
);

beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, value: 960 });
  Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, value: 640 });
  Object.defineProperty(HTMLElement.prototype, "offsetHeight", { configurable: true, value: 38 });
});

afterAll(() => {
  SIZE_PROPS.forEach((prop, index) => {
    const descriptor = originalSizes[index];
    if (descriptor) Object.defineProperty(HTMLElement.prototype, prop, descriptor);
    else Reflect.deleteProperty(HTMLElement.prototype, prop);
  });
});

function renderPane(overrides: Partial<LogTabState> = {}) {
  const tab = createDefaultTab("tab-1", "All Logs", overrides);
  useConsoleStore.setState({ tabs: [tab], activeTabId: tab.id });
  const view = render(<LogTerminalPane tab={tab} />);
  const rerenderWithStoreTab = () => {
    const current = useConsoleStore.getState().tabs[0];
    if (current) view.rerender(<LogTerminalPane tab={current} />);
  };
  return { ...view, rerenderWithStoreTab };
}

beforeEach(() => {
  useConsoleStore.setState(initialState, true);
  useConsoleStore.setState({ locale: "en" });
});

describe("LogTerminalPane", () => {
  it("says no logs arrived yet when the buffer is empty", () => {
    renderPane();
    expect(screen.getByText(/No log entries yet/)).toBeInTheDocument();
    expect(screen.queryByRole("grid")).not.toBeInTheDocument();
  });

  it("renders matching rows in a grid with the shown / buffered count", () => {
    useConsoleStore.setState({
      entries: [
        makeEntry(1, { level: "INFO", message: "hello world" }),
        makeEntry(2, { level: "ERROR", message: "boom" }),
        makeEntry(3, { level: "WARN", message: "careful" }),
      ],
    });
    renderPane({ level: "WARN" });
    expect(screen.getByRole("grid", { name: "Log entries" })).toBeInTheDocument();
    expect(screen.getAllByRole("row")).toHaveLength(2);
    expect(screen.getByText("2 / 3")).toBeInTheDocument();
    expect(screen.getByText("boom")).toBeInTheDocument();
    expect(screen.queryByText("hello world")).not.toBeInTheDocument();
  });

  it("distinguishes filters that exclude everything and resets them", () => {
    useConsoleStore.setState({ entries: [makeEntry(1, { message: "alpha" })] });
    const { rerenderWithStoreTab } = renderPane({ search: "zzz" });
    expect(screen.getByText("No log entries match the active filters.")).toBeInTheDocument();

    const resetButtons = screen.getAllByRole("button", { name: /Clear filters/ });
    fireEvent.click(resetButtons[resetButtons.length - 1] as HTMLElement);
    rerenderWithStoreTab();
    expect(screen.getByText("alpha")).toBeInTheDocument();
  });

  it("flags an invalid regex instead of silently matching text", () => {
    useConsoleStore.setState({ entries: [makeEntry(1, { message: "(unclosed" })] });
    renderPane({ search: "/(unclosed/" });
    expect(screen.getByRole("alert")).toHaveTextContent("Unterminated group");
    expect(screen.getByRole("searchbox", { name: "Search logs" })).toHaveAttribute(
      "aria-invalid",
      "true",
    );
    expect(screen.getByRole("button", { name: "Export filtered logs" })).toBeDisabled();
  });

  it("highlights search matches and opens the inspector on Enter", () => {
    useConsoleStore.setState({ entries: [makeEntry(1, { message: "Payment approved" })] });
    renderPane({ search: "approved" });
    expect(screen.getByText("approved").tagName).toBe("MARK");

    const row = screen.getByRole("row");
    fireEvent.keyDown(row, { key: "Enter" });
    expect(useConsoleStore.getState().inspectedEntry?.id).toBe(1);
  });

  it("bookmarks a row without opening the inspector", () => {
    useConsoleStore.setState({ entries: [makeEntry(4)] });
    renderPane();
    fireEvent.click(screen.getByRole("button", { name: "Toggle bookmark" }));
    expect(useConsoleStore.getState().bookmarks.has(4)).toBe(true);
    expect(useConsoleStore.getState().inspectedEntry).toBeNull();
  });

  it("shows the paused notice and buffered count", () => {
    useConsoleStore.setState({ entries: [makeEntry(1)] });
    renderPane({ paused: true, pausedSnapshot: [makeEntry(1)], bufferedCount: 3 });
    expect(screen.getByText(/Paused: new entries are buffered/)).toHaveTextContent("(+3)");
    expect(screen.getByRole("button", { name: "Resume" })).toHaveAttribute("aria-pressed", "true");
  });
});
