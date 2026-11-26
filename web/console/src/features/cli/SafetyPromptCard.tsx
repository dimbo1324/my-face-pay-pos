import { AlertOctagon, Clock, ShieldAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { CliWsServerMsg } from "@/api/types";
import { useI18n } from "@/i18n/useI18n";

export type ActiveSafetyPrompt = Extract<CliWsServerMsg, { type: "prompt" }>;

export interface SafetyPromptCardProps {
  prompt: ActiveSafetyPrompt;
  onConfirm: (answer: string) => void;
  onCancel: () => void;
}

export function SafetyPromptCard({ prompt, onConfirm, onCancel }: SafetyPromptCardProps) {
  const { t } = useI18n();
  const totalSecs = Math.max(1, prompt.timeoutSecs || 30);
  const [remainingSecs, setRemainingSecs] = useState(totalSecs);
  const [answer, setAnswer] = useState("");
  const autoCancelledRef = useRef(false);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  useEffect(() => {
    autoCancelledRef.current = false;
    setRemainingSecs(totalSecs);
    setAnswer("");

    const startedAt = Date.now();
    const timer = setInterval(() => {
      const elapsed = (Date.now() - startedAt) / 1000;
      const next = Math.max(0, totalSecs - elapsed);
      setRemainingSecs(next);
      if (next <= 0 && !autoCancelledRef.current) {
        autoCancelledRef.current = true;
        clearInterval(timer);
        onCancel();
      }
    }, 100);

    return () => clearInterval(timer);
  }, [onCancel, totalSecs]);

  const expected = prompt.expectedPrefix.trim();
  const isValid = answer.trim() === expected && remainingSecs > 0;
  const pct = Math.max(0, Math.min(100, (remainingSecs / totalSecs) * 100));

  const submit = () => {
    if (!isValid) return;
    onConfirm(answer.trim());
  };

  return (
    <div className="my-2 overflow-hidden rounded-xl border border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] shadow-md">
      {/* Alert Header */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--status-danger-border)] bg-black/20 px-3 py-2">
        <div className="flex items-center gap-2">
          {prompt.irreversible ? (
            <AlertOctagon className="h-4 w-4 text-[var(--status-danger)]" />
          ) : (
            <ShieldAlert className="h-4 w-4 text-[var(--status-danger)]" />
          )}
          <span className="font-mono text-[11.5px] font-bold uppercase tracking-wide text-[var(--status-danger)]">
            {t.safety.title} {prompt.irreversible ? "· IRREVERSIBLE" : ""}
          </span>
        </div>

        <div className="flex items-center gap-2 font-mono text-[10.5px]">
          <span className="rounded border border-[var(--status-danger-border)] bg-[var(--bg-card)] px-1.5 py-0.5 text-[var(--fg-secondary)]">
            {t.safety.tokenLabel}: {prompt.token.slice(0, 10)}
          </span>
          <span className="inline-flex items-center gap-1 font-bold text-[var(--status-danger)]">
            <Clock className="h-3 w-3" />
            {Math.ceil(remainingSecs)}s
          </span>
        </div>
      </div>

      {/* Countdown progress bar */}
      <div className="h-1 w-full bg-black/25">
        <div
          className="h-full transition-all duration-100"
          style={{ width: `${pct}%`, backgroundColor: "var(--status-danger)" }}
        />
      </div>

      {/* Action / Target / Reason Summary */}
      <div className="flex flex-col gap-2 p-3 text-[11.5px]">
        <p className="text-[var(--fg-primary)]">{prompt.message}</p>

        <div className="grid grid-cols-1 gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] p-2 font-mono text-[11px] sm:grid-cols-3">
          <div>
            <span className="text-[var(--fg-muted)]">action: </span>
            <strong className="text-[var(--fg-primary)]">{prompt.action}</strong>
          </div>
          <div className="truncate">
            <span className="text-[var(--fg-muted)]">target: </span>
            <strong className="text-[var(--fg-primary)]">{prompt.target}</strong>
          </div>
          <div className="truncate">
            <span className="text-[var(--fg-muted)]">reason: </span>
            <strong className="text-[var(--fg-primary)]">{prompt.reason || "—"}</strong>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <input
            ref={inputRef}
            type="text"
            value={answer}
            onChange={(e) => setAnswer(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                submit();
              } else if (e.key === "Escape" || (e.ctrlKey && e.key.toLowerCase() === "c")) {
                e.preventDefault();
                onCancel();
              }
            }}
            placeholder={`Type "${expected}" to confirm`}
            className="h-8 min-w-[200px] flex-1 rounded-lg border border-[var(--status-danger-border)] bg-[var(--bg-input)] px-2.5 font-mono text-[12px] text-[var(--fg-primary)] outline-none placeholder:text-[var(--fg-muted)] focus:ring-1 focus:ring-[var(--status-danger)]"
          />

          <button
            type="button"
            disabled={!isValid}
            onClick={submit}
            className="h-8 rounded-lg px-3 font-mono text-[11.5px] font-bold text-white transition-opacity disabled:opacity-35"
            style={{ backgroundColor: "var(--status-danger)" }}
          >
            {t.safety.confirmButton}
          </button>

          <button
            type="button"
            onClick={onCancel}
            className="h-8 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 font-mono text-[11.5px] font-medium text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
          >
            {t.safety.cancelButton}
          </button>
        </div>
      </div>
    </div>
  );
}
