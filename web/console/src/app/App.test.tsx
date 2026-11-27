import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { App } from "@/app/App";

describe("App shell", () => {
  it("renders the StreamPay emblem and the console name in the top bar", () => {
    render(<App />);

    expect(screen.getByRole("img", { name: "StreamPay" })).toBeInTheDocument();
    expect(screen.getByText("FacePay Console")).toBeInTheDocument();
  });
});
