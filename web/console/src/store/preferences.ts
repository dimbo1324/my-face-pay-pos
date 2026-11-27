import { buildSafeStorage } from "@/api/client";
import type { Locale } from "@/i18n/types";

export type DarkThemeId =
  | "streampay-dark"
  | "graphite"
  | "carbon-emerald"
  | "cobalt-core"
  | "tokyo-night";

export type LightThemeId = "streampay-light" | "daylight-eng" | "slate-frost";

export type ConsoleTheme = DarkThemeId | LightThemeId;

export type ConsoleBrand = "streampay" | "teal" | "emerald" | "cobalt" | "violet";

export const BRAND_IDS: ReadonlyArray<ConsoleBrand> = [
  "streampay",
  "teal",
  "emerald",
  "cobalt",
  "violet",
];

export type MonoFontId = "jetbrains" | "fira" | "source-code-pro";

export type UiFontId = "inter" | "manrope" | "ibm-plex-sans" | "source-sans";

export type EnvPreviewMode = "local" | "remote";

export interface ThemeMeta {
  id: ConsoleTheme;
  label: string;
  mode: "dark" | "light";
  defaultBrand: ConsoleBrand;
  bgSwatch: string;
  accentSwatch: string;
}

export const THEME_LIST: ReadonlyArray<ThemeMeta> = [
  {
    id: "streampay-dark",
    label: "StreamPay Dark",
    mode: "dark",
    defaultBrand: "streampay",
    bgSwatch: "#10122E",
    accentSwatch: "#A0D3F4",
  },
  {
    id: "streampay-light",
    label: "StreamPay Light",
    mode: "light",
    defaultBrand: "streampay",
    bgSwatch: "#F7F8FB",
    accentSwatch: "#3F60A0",
  },
  {
    id: "graphite",
    label: "Graphite",
    mode: "dark",
    defaultBrand: "teal",
    bgSwatch: "#111317",
    accentSwatch: "#2DD4BF",
  },
  {
    id: "carbon-emerald",
    label: "Carbon Emerald",
    mode: "dark",
    defaultBrand: "emerald",
    bgSwatch: "#0B0E12",
    accentSwatch: "#34D399",
  },
  {
    id: "cobalt-core",
    label: "Cobalt Core",
    mode: "dark",
    defaultBrand: "cobalt",
    bgSwatch: "#0B1019",
    accentSwatch: "#60A5FA",
  },
  {
    id: "tokyo-night",
    label: "Tokyo Night",
    mode: "dark",
    defaultBrand: "violet",
    bgSwatch: "#16161E",
    accentSwatch: "#A78BFA",
  },
  {
    id: "daylight-eng",
    label: "Daylight Eng",
    mode: "light",
    defaultBrand: "teal",
    bgSwatch: "#F4F5F7",
    accentSwatch: "#0F766E",
  },
  {
    id: "slate-frost",
    label: "Slate Frost",
    mode: "light",
    defaultBrand: "cobalt",
    bgSwatch: "#EEF1F5",
    accentSwatch: "#2563EB",
  },
];

export const FONT_STACKS: Record<MonoFontId, { label: string; stack: string }> = {
  jetbrains: {
    label: "JetBrains Mono",
    stack: '"JetBrains Mono Variable", "JetBrains Mono", ui-monospace, SFMono-Regular, monospace',
  },
  fira: {
    label: "Fira Code",
    stack: '"Fira Code Variable", "JetBrains Mono Variable", ui-monospace, SFMono-Regular, monospace',
  },
  "source-code-pro": {
    label: "Source Code Pro",
    stack:
      '"Source Code Pro Variable", "JetBrains Mono Variable", ui-monospace, SFMono-Regular, monospace',
  },
};

const UI_FALLBACK = '-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif';

export const UI_FONT_STACKS: Record<UiFontId, { label: string; stack: string }> = {
  inter: { label: "Inter", stack: `"Inter Variable", "Inter", ${UI_FALLBACK}` },
  manrope: { label: "Manrope", stack: `"Manrope Variable", "Inter Variable", ${UI_FALLBACK}` },
  "ibm-plex-sans": {
    label: "IBM Plex Sans",
    stack: `"IBM Plex Sans Variable", "Inter Variable", ${UI_FALLBACK}`,
  },
  "source-sans": {
    label: "Source Sans 3",
    stack: `"Source Sans 3 Variable", "Inter Variable", ${UI_FALLBACK}`,
  },
};

export interface PersistedPreferences {
  theme: ConsoleTheme;
  lastDark: DarkThemeId;
  lastLight: LightThemeId;
  brand: ConsoleBrand;
  locale: Locale;
  fontSize: number;
  monoFont: MonoFontId;
  uiFont: UiFontId;
  blocksMode: boolean;
  envPreviewMode: EnvPreviewMode;
  barsPinned: boolean;
}

const STORAGE_KEY = "facepay.console.prefs.v1";
const storage = buildSafeStorage();

export const DEFAULT_PREFERENCES: PersistedPreferences = {
  theme: "streampay-dark",
  lastDark: "streampay-dark",
  lastLight: "streampay-light",
  brand: "streampay",
  locale: "en",
  fontSize: 13.5,
  monoFont: "jetbrains",
  uiFont: "inter",
  blocksMode: true,
  envPreviewMode: "local",
  barsPinned: true,
};

export function isDarkTheme(theme: ConsoleTheme): theme is DarkThemeId {
  return THEME_LIST.some((meta) => meta.id === theme && meta.mode === "dark");
}

function isLightTheme(theme: unknown): theme is LightThemeId {
  return THEME_LIST.some((meta) => meta.id === theme && meta.mode === "light");
}

export function clampFontSize(size: number): number {
  if (!Number.isFinite(size)) return DEFAULT_PREFERENCES.fontSize;
  return Math.min(17.5, Math.max(11.5, Math.round(size * 2) / 2));
}

export function loadPreferences(): PersistedPreferences {
  const raw = storage.getItem(STORAGE_KEY);
  if (!raw) return { ...DEFAULT_PREFERENCES };

  try {
    const parsed = JSON.parse(raw) as Partial<PersistedPreferences>;
    const validTheme = THEME_LIST.some((t) => t.id === parsed.theme)
      ? (parsed.theme as ConsoleTheme)
      : DEFAULT_PREFERENCES.theme;

    const validLocale: Locale =
      parsed.locale === "en" || parsed.locale === "ru" || parsed.locale === "es-UY"
        ? parsed.locale
        : DEFAULT_PREFERENCES.locale;

    const validBrand: ConsoleBrand =
      parsed.brand && BRAND_IDS.includes(parsed.brand) ? parsed.brand : DEFAULT_PREFERENCES.brand;

    const validFont: MonoFontId =
      parsed.monoFont && Object.hasOwn(FONT_STACKS, parsed.monoFont)
        ? parsed.monoFont
        : DEFAULT_PREFERENCES.monoFont;

    const validUiFont: UiFontId =
      parsed.uiFont && Object.hasOwn(UI_FONT_STACKS, parsed.uiFont)
        ? parsed.uiFont
        : DEFAULT_PREFERENCES.uiFont;

    return {
      theme: validTheme,
      lastDark:
        parsed.lastDark && isDarkTheme(parsed.lastDark)
          ? parsed.lastDark
          : DEFAULT_PREFERENCES.lastDark,
      lastLight:
        isLightTheme(parsed.lastLight) ? parsed.lastLight : DEFAULT_PREFERENCES.lastLight,
      brand: validBrand,
      locale: validLocale,
      fontSize: clampFontSize(parsed.fontSize ?? DEFAULT_PREFERENCES.fontSize),
      monoFont: validFont,
      uiFont: validUiFont,
      blocksMode:
        typeof parsed.blocksMode === "boolean" ? parsed.blocksMode : DEFAULT_PREFERENCES.blocksMode,
      envPreviewMode: parsed.envPreviewMode === "remote" ? "remote" : "local",
      barsPinned:
        typeof parsed.barsPinned === "boolean" ? parsed.barsPinned : DEFAULT_PREFERENCES.barsPinned,
    };
  } catch {
    return { ...DEFAULT_PREFERENCES };
  }
}

export function savePreferences(prefs: PersistedPreferences): void {
  try {
    storage.setItem(STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // Ignore storage write failure.
  }
}

export function applyPreferencesToDocument(
  prefs: Pick<
    PersistedPreferences,
    | "theme"
    | "brand"
    | "locale"
    | "fontSize"
    | "monoFont"
    | "uiFont"
    | "blocksMode"
    | "envPreviewMode"
  >,
  effectiveEnvMode?: "local" | "remote",
): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  const mode = isDarkTheme(prefs.theme) ? "dark" : "light";
  root.dataset.theme = prefs.theme;
  root.dataset.mode = mode;
  root.dataset.brand = prefs.brand;
  root.dataset.blocks = String(prefs.blocksMode);
  root.dataset.env = effectiveEnvMode ?? prefs.envPreviewMode;
  root.lang = prefs.locale;
  root.style.setProperty("--term-size", `${clampFontSize(prefs.fontSize)}px`);
  root.style.setProperty("--font-term", FONT_STACKS[prefs.monoFont].stack);
  root.style.setProperty("--font-ui", UI_FONT_STACKS[prefs.uiFont].stack);
}
