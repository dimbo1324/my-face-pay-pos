import { Download } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { FOCUS_RING, TOOLBAR_BUTTON, TOOLBAR_BUTTON_IDLE } from "@/shared/lib/controls";
import { EXPORT_FORMATS, type ExportFormat } from "./logFormat";

export interface ExportMenuProps {
  disabled?: boolean;
  onExport: (format: ExportFormat) => void;
}

export function ExportMenu({ disabled = false, onExport }: ExportMenuProps) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const menuId = useId();
  const rootRef = useRef<HTMLDivElement | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);

  useEffect(() => {
    if (!open) return;
    itemRefs.current[0]?.focus();
    const onPointerDown = (event: PointerEvent) => {
      if (rootRef.current && !rootRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  }, [open]);

  const close = () => {
    setOpen(false);
    triggerRef.current?.focus();
  };

  const onMenuKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const items = itemRefs.current.filter((item): item is HTMLButtonElement => item !== null);
    const current = items.indexOf(document.activeElement as HTMLButtonElement);
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      close();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      items[(current + step + items.length) % items.length]?.focus();
    } else if (event.key === "Tab") {
      setOpen(false);
    }
  };

  return (
    <div ref={rootRef} className="relative">
      <button
        ref={triggerRef}
        type="button"
        disabled={disabled}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-label={t.logs.exportMenu}
        title={t.logs.exportMenu}
        onClick={() => setOpen((value) => !value)}
        className={cn(TOOLBAR_BUTTON, TOOLBAR_BUTTON_IDLE, FOCUS_RING)}
      >
        <Download className="h-3.5 w-3.5" aria-hidden="true" />
      </button>
      {open && (
        <div
          id={menuId}
          role="menu"
          aria-label={t.logs.exportAs}
          onKeyDown={onMenuKeyDown}
          className="glass-strong absolute top-8 right-0 z-30 flex min-w-[128px] flex-col rounded-lg border border-[var(--border-default)] p-1 shadow-xl"
        >
          {EXPORT_FORMATS.map((format, index) => (
            <button
              key={format}
              ref={(node) => {
                itemRefs.current[index] = node;
              }}
              type="button"
              role="menuitem"
              tabIndex={-1}
              onClick={() => {
                close();
                onExport(format);
              }}
              className={cn(
                "rounded-md px-2.5 py-1 text-left font-mono text-[11px] text-[var(--fg-primary)] hover:bg-[var(--accent-soft)] focus:bg-[var(--accent-soft)]",
                FOCUS_RING,
              )}
            >
              {t.logs.exportAs} .{format}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
