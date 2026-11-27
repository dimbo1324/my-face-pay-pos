import { AlertOctagon, Clock, ShieldAlert } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { useI18n } from "@/i18n/useI18n";
import type { ActiveSafetyPrompt } from "./cliBlocks";
import { fillTemplate } from "./cliHelpers";

export type { ActiveSafetyPrompt } from "./cliBlocks";

export interface SafetyPromptCardProps {
  prompt: ActiveSafetyPrompt;
  onConfirm: (answer: string) => void;
  onCancel: () => void;
}

const TICK_MS = 100;

export function SafetyPromptCard({ prompt, onConfirm, onCancel }: SafetyPromptCardProps) {
  const { t } = useI18n();
  const totalSecs = Math.max(1, prompt.timeoutSecs || 30);
  const [remainingSecs, setRemainingSecs] = useState(totalSecs);
  const [answer, setAnswer] = useState("");
  const inputRef = useRef<HTMLInputElement | null>(null);
  const onCancelRef = useRef(onCancel);
  onCancelRef.current = onCancel;
  const titleId = useId();
  const hintId = useId();

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  // The parent keys this card by prompt token, so the countdown starts once per prompt; parent
  // re-renders (every log line, every poll) must never reset the window the server enforces.
  useEffect(() => {
    let cancelled = false;
    const startedAt = Date.now();
    const timer = setInterval(() => {
      const next = Math.max(0, totalSecs - (Date.now() - startedAt) / 1000);
      setRemainingSecs(next);
      if (next <= 0 && !cancelled) {
        cancelled = true;
        clearInterval(timer);
        onCancelRef.current();
      }
    }, TICK_MS);

    return () => clearInterval(timer);
  }, [totalSecs]);

  const expected = prompt.expectedPrefix.trim();
  const isValid = answer.trim() === expected && remainingSecs > 0;
  const pct = Math.max(0, Math.min(100, (remainingSecs / totalSecs) * 100));

  const submit = () => {
    if (!isValid) return;
    onConfirm(answer.trim());
  };

  return (
    <section
      role="alertdialog"
      aria-labelledby={titleId}
      aria-describedby={hintId}
      className="my-2 overflow-hidden rounded-xl border border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] shadow-md"
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--status-danger-border)] px-3 py-2">
        <div className="flex items-center gap-2">
          {prompt.irreversible ? (
            <AlertOctagon aria-hidden className="h-4 w-4 text-[var(--status-danger)]" />
          ) : (
            <ShieldAlert aria-hidden className="h-4 w-4 text-[var(--status-danger)]" />
          )}
          <h3
            id={titleId}
            className="font-mono text-[11.5px] font-bold uppercase tracking-wide text-[var(--status-danger)]"
          >
            {t.safety.title}
            {prompt.irreversible ? ` · ${t.cli.irreversible}` : ""}
          </h3>
        </div>

        <div className="flex items-center gap-2 font-mono text-[10.5px]">
          <span className="rounded border border-[var(--status-danger-border)] bg-[var(--bg-card)] px-1.5 py-0.5 text-[var(--fg-secondary)]">
            {t.safety.tokenLabel}: {prompt.token.slice(0, 8)}
          </span>
          <span
            className="inline-flex items-center gap-1 font-bold text-[var(--status-danger)]"
            title={t.safety.expiresIn}
          >
            <Clock aria-hidden className="h-3 w-3" />
            {Math.ceil(remainingSecs)}s
          </span>
        </div>
      </div>

      <div
        className="h-1 w-full bg-[var(--bg-surface)]"
        role="progressbar"
        aria-label={t.safety.expiresIn}
        aria-valuemin={0}
        aria-valuemax={totalSecs}
        aria-valuenow={Math.ceil(remainingSecs)}
      >
        <div
          className="h-full transition-[width] duration-100 ease-linear"
          style={{ width: `${pct}%`, backgroundColor: "var(--status-danger)" }}
        />
      </div>

      <div className="flex flex-col gap-2 p-3 text-[11.5px]">
        <p className="text-[var(--fg-primary)]">{prompt.message}</p>

        <dl className="grid grid-cols-1 gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] p-2 font-mono text-[11px] sm:grid-cols-3">
          <div className="flex min-w-0 gap-1">
            <dt className="text-[var(--fg-muted)]">action:</dt>
            <dd className="truncate font-bold text-[var(--fg-primary)]">{prompt.action}</dd>
          </div>
          <div className="flex min-w-0 gap-1">
            <dt className="text-[var(--fg-muted)]">target:</dt>
            <dd className="truncate font-bold text-[var(--fg-primary)]" title={prompt.target}>
              {prompt.target}
            </dd>
          </div>
          <div className="flex min-w-0 gap-1">
            <dt className="text-[var(--fg-muted)]">reason:</dt>
            <dd className="truncate font-bold text-[var(--fg-primary)]" title={prompt.reason}>
              {prompt.reason || "—"}
            </dd>
          </div>
        </dl>

        <p id={hintId} className="text-[11px] text-[var(--fg-secondary)]">
          {fillTemplate(t.cli.typeToConfirm, { token: expected })}
        </p>

        <div className="flex flex-wrap items-center gap-2">
          <input
            ref={inputRef}
            type="text"
            value={answer}
            autoComplete="off"
            spellCheck={false}
            aria-label={fillTemplate(t.cli.typeToConfirm, { token: expected })}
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
            placeholder={expected}
            className="h-8 min-w-[200px] flex-1 rounded-lg border border-[var(--status-danger-border)] bg-[var(--bg-input)] px-2.5 font-mono text-[12px] text-[var(--fg-primary)] outline-none placeholder:text-[var(--fg-muted)] focus:ring-1 focus:ring-[var(--status-danger)]"
          />

          <button
            type="button"
            disabled={!isValid}
            onClick={submit}
            className="h-8 rounded-lg px-3 font-mono text-[11.5px] font-bold text-white transition-opacity disabled:cursor-not-allowed disabled:opacity-35"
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
    </section>
  );
}
