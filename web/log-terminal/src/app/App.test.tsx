import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { App } from "@/app/App";

describe("App placeholder", () => {
  it("renders the placeholder terminal heading", () => {
    render(<App />);

    expect(screen.getByRole("heading", { level: 1, name: /terminal/i })).toBeInTheDocument();
  });
});
