import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ActiveSafetyPrompt } from "./cliBlocks";
import { SafetyPromptCard } from "./SafetyPromptCard";

const prompt: ActiveSafetyPrompt = {
  type: "prompt",
  execId: "exec-1",
  token: "4a0c2f7e-0000-4000-8000-000000000000",
  kind: "short_target",
  expectedPrefix: "7f3a9c1d",
  target: "7f3a9c1d-1111-4111-8111-111111111111",
  action: "users.erase",
  reason: "GDPR request",
  irreversible: true,
  timeoutSecs: 30,
  message: "Confirm users.erase on 7f3a9c1d-… (reason: GDPR request).",
};

describe("SafetyPromptCard", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("enables confirmation only for the exact typed target", () => {
    const onConfirm = vi.fn();
    render(<SafetyPromptCard prompt={prompt} onConfirm={onConfirm} onCancel={vi.fn()} />);

    const input = screen.getByRole("textbox");
    const confirm = screen.getByRole("button", { name: /confirm/i });
    expect(input).toHaveFocus();
    expect(confirm).toBeDisabled();

    fireEvent.change(input, { target: { value: "7f3a9c1" } });
    expect(confirm).toBeDisabled();

    fireEvent.change(input, { target: { value: " 7f3a9c1d " } });
    expect(confirm).toBeEnabled();
    fireEvent.click(confirm);
    expect(onConfirm).toHaveBeenCalledWith("7f3a9c1d");
  });

  it("cancels exactly once when the countdown runs out, despite parent re-renders", () => {
    const onCancel = vi.fn();
    const { rerender } = render(
      <SafetyPromptCard prompt={prompt} onConfirm={vi.fn()} onCancel={onCancel} />,
    );

    act(() => {
      vi.advanceTimersByTime(20_000);
    });
    rerender(<SafetyPromptCard prompt={prompt} onConfirm={vi.fn()} onCancel={() => onCancel()} />);
    expect(screen.getByText("10s")).toBeInTheDocument();

    act(() => {
      vi.advanceTimersByTime(10_500);
    });
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("button", { name: /confirm/i })).toBeDisabled();
  });

  it("cancels on Escape", () => {
    const onCancel = vi.fn();
    render(<SafetyPromptCard prompt={prompt} onConfirm={vi.fn()} onCancel={onCancel} />);
    fireEvent.keyDown(screen.getByRole("textbox"), { key: "Escape" });
    expect(onCancel).toHaveBeenCalledTimes(1);
  });
});
