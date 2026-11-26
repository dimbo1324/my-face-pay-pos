import { useEffect, useMemo } from "react";
import { Toaster } from "sonner";
import { CommandPalette } from "@/components/shell/CommandPalette";
import { type OrbitalSlideDescriptor, OrbitalWorkspace } from "@/components/shell/OrbitalWorkspace";
import { TopBar } from "@/components/shell/TopBar";
import { DomainCliWorkspace } from "@/features/cli/DomainCliWorkspace";
import { FleetWorkspace } from "@/features/fleet/FleetWorkspace";
import { LogInspectorDrawer } from "@/features/logs/LogInspectorDrawer";
import { LogsTracesWorkspace } from "@/features/logs/LogsTracesWorkspace";
import { OverviewWorkspace } from "@/features/overview/OverviewWorkspace";
import { PipelineWorkspace } from "@/features/pipeline/PipelineWorkspace";
import { SettingsDrawer } from "@/features/settings/SettingsDrawer";
import { useI18n } from "@/i18n/useI18n";
import { isDarkTheme } from "@/store/preferences";
import { useConsoleStore } from "@/store/useConsoleStore";

export function App() {
  const { t } = useI18n();
  const theme = useConsoleStore((s) => s.theme);

  useEffect(() => {
    const store = useConsoleStore.getState();
    store.startRealtime();
    return () => {
      useConsoleStore.getState().stopRealtime();
    };
  }, []);

  const slides = useMemo<OrbitalSlideDescriptor[]>(
    () => [
      {
        id: "overview",
        ...t.workspaces.overview,
        content: <OverviewWorkspace />,
      },
      {
        id: "logs",
        ...t.workspaces.logs,
        content: <LogsTracesWorkspace />,
      },
      {
        id: "pipeline",
        ...t.workspaces.pipeline,
        content: <PipelineWorkspace />,
      },
      {
        id: "fleet",
        ...t.workspaces.fleet,
        content: <FleetWorkspace />,
      },
      {
        id: "cli",
        ...t.workspaces.cli,
        content: <DomainCliWorkspace />,
      },
    ],
    [t.workspaces],
  );

  return (
    <>
      <Toaster position="bottom-right" theme={isDarkTheme(theme) ? "dark" : "light"} richColors />
      <OrbitalWorkspace topBar={<TopBar />} slides={slides} />
      <CommandPalette />
      <LogInspectorDrawer />
      <SettingsDrawer />
    </>
  );
}
