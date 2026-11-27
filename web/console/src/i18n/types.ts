export type Locale = "en" | "ru" | "es-UY";

export interface WorkspaceLabel {
  index: string;
  shortTitle: string;
  title: string;
  subtitle: string;
  description: string;
}

export interface Translations {
  locale: Locale;
  brand: {
    name: string;
    subtitle: string;
  };
  env: {
    localLabel: string;
    remoteLabel: string;
    localBadge: string;
    remoteBadge: string;
  };
  connection: {
    live: string;
    polling: string;
    paused: string;
    offline: string;
  };
  topbar: {
    captureOn: string;
    captureOff: string;
    commandPalette: string;
    overviewMap: string;
    toggleTheme: string;
    settings: string;
    language: string;
  };
  workspaces: {
    overview: WorkspaceLabel;
    logs: WorkspaceLabel;
    pipeline: WorkspaceLabel;
    fleet: WorkspaceLabel;
    cli: WorkspaceLabel;
  };
  orbital: {
    prevSlide: string;
    nextSlide: string;
    wrapToFirst: string;
    wrapToLast: string;
    mapTitle: string;
    mapSubtitle: string;
    mapShortcutHint: string;
    closeMap: string;
    activeBadge: string;
  };
  commandPalette: {
    placeholder: string;
    empty: string;
    groups: {
      workspaces: string;
      simulations: string;
      appearance: string;
      language: string;
      system: string;
      cli: string;
    };
    actions: {
      toggleCapture: string;
      toggleSplitMode: string;
      openMap: string;
      simHappyPayment: string;
      simSpoofBlocked: string;
      simEnrollment: string;
      simBankDecline: string;
      simClear: string;
    };
  };
  splitPane: {
    snapBadge: string;
    collapseFirst: string;
    collapseSecond: string;
    restorePane: string;
    resetSplit: string;
    separatorLabel: string;
  };
  spatialGrid: {
    dockLabel: string;
    dockEmpty: string;
    expandAll: string;
    collapseAll: string;
    resetLayout: string;
    expand2x: string;
    restoreSize: string;
    minimize: string;
    blockedCollision: string;
  };
  logs: {
    filterPlaceholder: string;
    pause: string;
    resume: string;
    exportJson: string;
    exportCsv: string;
    clearFilters: string;
    splitView: string;
    singleView: string;
    bookmarksOnly: string;
    buffered: string;
    noEntries: string;
    inspectEntry: string;
  };
  pipeline: {
    replayTrace: string;
    simulateFlow: string;
    activeTraces: string;
    avgLatency: string;
    p90Latency: string;
    healthyNodes: string;
  };
  fleet: {
    terminalsTitle: string;
    online: string;
    degraded: string;
    offline: string;
    revoked: string;
    inspectTerminal: string;
  };
  cli: {
    domainCliTab: string;
    osShellTab: string;
    dryRunToggle: string;
    runCommand: string;
    clearOutput: string;
    inputPlaceholder: string;
    autocompleteHint: string;
    remotePtyHidden: string;
    schemaTitle: string;
    schemaLoading: string;
    schemaError: string;
    schemaSearch: string;
    schemaNoMatches: string;
    commandsCount: string;
    toggleSchema: string;
    needsMtls: string;
    gatewayPending: string;
    wsConnecting: string;
    wsConnected: string;
    wsReconnecting: string;
    wsOffline: string;
    reconnectNow: string;
    adminNotConfiguredTitle: string;
    adminNotConfiguredBody: string;
    noOsPty: string;
    logsTail: string;
    tailTitle: string;
    tailEmpty: string;
    tailPaused: string;
    pauseTail: string;
    resumeTail: string;
    clearTail: string;
    closeTail: string;
    emptyTitle: string;
    emptyHint: string;
    copyOutput: string;
    notConnected: string;
    disconnected: string;
    cancelled: string;
    commandInput: string;
    suggestions: string;
    outputRegion: string;
    typeToConfirm: string;
    irreversible: string;
  };
  safety: {
    title: string;
    warning: string;
    reasonRequired: string;
    tokenLabel: string;
    expiresIn: string;
    confirmInputPlaceholder: string;
    confirmButton: string;
    cancelButton: string;
    expiredMessage: string;
  };
  settings: {
    title: string;
    theme: string;
    brand: string;
    language: string;
    fontSize: string;
    fontFamily: string;
    blocksMode: string;
    envPreview: string;
    close: string;
  };
  toasts: {
    captureEnabled: string;
    capturePaused: string;
    simulationStarted: string;
    simulationCleared: string;
    themeChanged: string;
    copied: string;
    errorPrefix: string;
  };
  common: {
    all: string;
    loading: string;
    close: string;
    cancel: string;
    confirm: string;
    reset: string;
    search: string;
  };
}
