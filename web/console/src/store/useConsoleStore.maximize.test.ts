import { beforeEach, describe, expect, it } from "vitest";
import { useConsoleStore } from "./useConsoleStore";

describe("maximised workspace", () => {
  beforeEach(() => {
    useConsoleStore.setState({ maximized: false });
  });

  it("starts restored and toggles both ways", () => {
    expect(useConsoleStore.getState().maximized).toBe(false);

    useConsoleStore.getState().toggleMaximized();
    expect(useConsoleStore.getState().maximized).toBe(true);

    useConsoleStore.getState().toggleMaximized();
    expect(useConsoleStore.getState().maximized).toBe(false);
  });

  it("is not part of the persisted preferences", () => {
    useConsoleStore.getState().setMaximized(true);

    const stored = window.localStorage.getItem("facepay.console.prefs.v1") ?? "{}";
    expect(stored).not.toContain("maximized");
  });
});
