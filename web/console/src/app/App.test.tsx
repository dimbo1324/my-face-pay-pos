import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { App } from "@/app/App";

describe("App shell", () => {
  it("renders the unified operator console top bar", () => {
    render(<App />);

    expect(screen.getByText("FP")).toBeInTheDocument();
  });
});
