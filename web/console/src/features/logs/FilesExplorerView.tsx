import { flexRender } from "@tanstack/react-table";
import {
  getCoreRowModel,
  legacyCreateColumnHelper,
  useLegacyTable,
} from "@tanstack/react-table/legacy";
import { Download, ExternalLink, Search } from "lucide-react";
import { useMemo, useState } from "react";
import { consoleApi } from "@/api/client";
import type { DiscoveredFile } from "@/api/types";
import { cn } from "@/shared/lib/cn";
import { useConsoleStore } from "@/store/useConsoleStore";

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

const columnHelper = legacyCreateColumnHelper<DiscoveredFile>();

export interface FilesExplorerViewProps {
  onOpenFileInLogs: (filePath: string) => void;
}

export function FilesExplorerView({ onOpenFileInLogs }: FilesExplorerViewProps) {
  const files = useConsoleStore((s) => s.files);
  const [category, setCategory] = useState("all");
  const [search, setSearch] = useState("");

  const categoryCounts = useMemo(() => {
    const map = new Map<string, number>();
    for (const f of files) {
      map.set(f.category, (map.get(f.category) ?? 0) + 1);
    }
    return [
      { key: "all", count: files.length },
      ...Array.from(map.entries()).map(([key, count]) => ({ key, count })),
    ];
  }, [files]);

  const filteredFiles = useMemo(() => {
    const q = search.trim().toLowerCase();
    return files.filter((f) => {
      if (category !== "all" && f.category !== category) return false;
      if (!q) return true;
      return (
        f.relative_path.toLowerCase().includes(q) ||
        f.service.toLowerCase().includes(q) ||
        f.category.toLowerCase().includes(q)
      );
    });
  }, [category, files, search]);

  const columns = useMemo(
    () =>
      columnHelper.columns([
        columnHelper.accessor("relative_path", {
          header: "Path",
          cell: (info) => (
            <span className="font-mono text-[11.5px] font-medium text-[var(--fg-primary)]">
              {info.getValue()}
            </span>
          ),
        }),
        columnHelper.accessor("category", {
          header: "Category",
          cell: (info) => (
            <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--fg-secondary)]">
              {info.getValue()}
            </span>
          ),
        }),
        columnHelper.accessor("service", {
          header: "Service",
          cell: (info) => (
            <span className="font-mono text-[11px] text-[var(--fg-secondary)]">
              {info.getValue()}
            </span>
          ),
        }),
        columnHelper.accessor("line_count", {
          header: "Lines",
          cell: (info) => (
            <span className="font-mono text-[11px] text-[var(--fg-primary)]">
              {info.getValue().toLocaleString()}
            </span>
          ),
        }),
        columnHelper.accessor("size_bytes", {
          header: "Size",
          cell: (info) => (
            <span className="font-mono text-[11px] text-[var(--fg-muted)]">
              {formatBytes(info.getValue())}
            </span>
          ),
        }),
        columnHelper.accessor("modified_at", {
          header: "Updated",
          cell: (info) => (
            <span className="font-mono text-[10.5px] text-[var(--fg-muted)]">
              {info.getValue().replace("T", " ").slice(0, 19)}
            </span>
          ),
        }),
        columnHelper.display({
          id: "actions",
          header: "Actions",
          cell: (info) => {
            const row = info.row.original;
            return (
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => onOpenFileInLogs(row.relative_path)}
                  className="inline-flex h-6 items-center gap-1 rounded border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2 font-mono text-[10px] font-semibold text-[var(--accent)]"
                >
                  <ExternalLink className="h-3 w-3" />
                  <span>Open</span>
                </button>
                <button
                  type="button"
                  onClick={() =>
                    window.open(
                      consoleApi.buildExportUrl({ file: row.relative_path, format: "jsonl" }),
                      "_blank",
                      "noopener,noreferrer",
                    )
                  }
                  className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 font-mono text-[10px] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
                >
                  <Download className="h-3 w-3" />
                  <span>JSONL</span>
                </button>
              </div>
            );
          },
        }),
      ]),
    [onOpenFileInLogs],
  );

  const table = useLegacyTable({
    data: filteredFiles,
    columns,
    getCoreRowModel: getCoreRowModel(),
  });

  return (
    <div className="flex h-full min-h-0 flex-col gap-2.5">
      {/* Category Pills + Search */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2">
        <div className="flex flex-wrap items-center gap-1.5">
          {categoryCounts.map((item) => (
            <button
              key={item.key}
              type="button"
              onClick={() => setCategory(item.key)}
              className={cn(
                "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 font-mono text-[10.5px] transition-colors",
                category === item.key
                  ? "border-[var(--accent-border)] bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                  : "border-[var(--border-subtle)] bg-[var(--bg-card)] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]",
              )}
            >
              <span>{item.key}</span>
              <span className="opacity-70">{item.count}</span>
            </button>
          ))}
        </div>

        <div className="relative flex w-full max-w-xs items-center">
          <Search className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-[var(--fg-muted)]" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Filter file path or service..."
            className="h-7 w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] pr-2.5 pl-8 font-mono text-[11px] text-[var(--fg-primary)] outline-none placeholder:text-[var(--fg-muted)] focus:border-[var(--accent-border)]"
          />
        </div>
      </div>

      {/* Table */}
      <div className="scroll-box min-h-0 flex-1 overflow-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-pane)]">
        <table className="w-full border-collapse text-left">
          <thead className="sticky top-0 z-10 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)]">
            {table.getHeaderGroups().map((hg) => (
              <tr key={hg.id}>
                {hg.headers.map((header) => (
                  <th
                    key={header.id}
                    className="px-3 py-2 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]"
                  >
                    {header.isPlaceholder
                      ? null
                      : flexRender(header.column.columnDef.header, header.getContext())}
                  </th>
                ))}
              </tr>
            ))}
          </thead>
          <tbody>
            {table.getRowModel().rows.length === 0 ? (
              <tr>
                <td
                  colSpan={columns.length}
                  className="px-4 py-8 text-center text-[12px] text-[var(--fg-muted)]"
                >
                  No discovered log files match the filter.
                </td>
              </tr>
            ) : (
              table.getRowModel().rows.map((row) => (
                <tr
                  key={row.id}
                  className="border-b border-[var(--border-subtle)] transition-colors hover:bg-[var(--bg-hover)]"
                >
                  {row.getVisibleCells().map((cell) => (
                    <td key={cell.id} className="px-3 py-2">
                      {flexRender(cell.column.columnDef.cell, cell.getContext())}
                    </td>
                  ))}
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}
