import { buildSafeStorage } from "@/api/client";
import type { Locale } from "@/i18n/types";

export type DarkThemeId = "carbon-emerald" | "cobalt-core" | "tokyo-night" | "amber-foundry";

export type LightThemeId = "daylight-eng" | "slate-frost";

export type ConsoleTheme = DarkThemeId | LightThemeId;

export type ConsoleBrand = "emerald" | "cobalt" | "amber";

export type MonoFontId = "jetbrains" | "fira" | "ibm-plex" | "space";

export type EnvPreviewMode = "local" | "remote";

export type OrbitalMode = "snap" | "free";

export type OrbitalDepth = "3d" | "flat";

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
    id: "carbon-emerald",
    label: "Carbon Emerald",
    mode: "dark",
    defaultBrand: "emerald",
    bgSwatch: "#07090D",
    accentSwatch: "#10B981",
  },
  {
    id: "cobalt-core",
    label: "Cobalt Core",
    mode: "dark",
    defaultBrand: "cobalt",
    bgSwatch: "#060911",
    accentSwatch: "#3B82F6",
  },
  {
    id: "tokyo-night",
    label: "Tokyo Night",
    mode: "dark",
    defaultBrand: "cobalt",
    bgSwatch: "#13141E",
    accentSwatch: "#7AA2F7",
  },
  {
    id: "amber-foundry",
    label: "Amber Foundry",
    mode: "dark",
    defaultBrand: "amber",
    bgSwatch: "#0A0907",
    accentSwatch: "#F59E0B",
  },
  {
    id: "daylight-eng",
    label: "Daylight Eng",
    mode: "light",
    defaultBrand: "emerald",
    bgSwatch: "#EEF2F7",
    accentSwatch: "#059669",
  },
  {
    id: "slate-frost",
    label: "Slate Frost",
    mode: "light",
    defaultBrand: "cobalt",
    bgSwatch: "#E6EAF2",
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
    stack: '"Fira Code", "JetBrains Mono Variable", ui-monospace, SFMono-Regular, monospace',
  },
  "ibm-plex": {
    label: "IBM Plex Mono",
    stack: '"IBM Plex Mono", "JetBrains Mono Variable", ui-monospace, SFMono-Regular, monospace',
  },
  space: {
    label: "Space Mono",
    stack: '"Space Mono", "JetBrains Mono Variable", ui-monospace, SFMono-Regular, monospace',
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
  blocksMode: boolean;
  envPreviewMode: EnvPreviewMode;
  orbitalMode: OrbitalMode;
  orbitalDepth: OrbitalDepth;
}

const STORAGE_KEY = "facepay.console.prefs.v1";
const storage = buildSafeStorage();

export const DEFAULT_PREFERENCES: PersistedPreferences = {
  theme: "carbon-emerald",
  lastDark: "carbon-emerald",
  lastLight: "daylight-eng",
  brand: "emerald",
  locale: "en",
  fontSize: 13.5,
  monoFont: "jetbrains",
  blocksMode: true,
  envPreviewMode: "local",
  orbitalMode: "snap",
  orbitalDepth: "3d",
};

export function isDarkTheme(theme: ConsoleTheme): theme is DarkThemeId {
  return (
    theme === "carbon-emerald" ||
    theme === "cobalt-core" ||
    theme === "tokyo-night" ||
    theme === "amber-foundry"
  );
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
      parsed.brand === "emerald" || parsed.brand === "cobalt" || parsed.brand === "amber"
        ? parsed.brand
        : DEFAULT_PREFERENCES.brand;

    const validFont: MonoFontId =
      parsed.monoFont && parsed.monoFont in FONT_STACKS
        ? parsed.monoFont
        : DEFAULT_PREFERENCES.monoFont;

    return {
      theme: validTheme,
      lastDark:
        parsed.lastDark && isDarkTheme(parsed.lastDark)
          ? parsed.lastDark
          : DEFAULT_PREFERENCES.lastDark,
      lastLight:
        parsed.lastLight === "daylight-eng" || parsed.lastLight === "slate-frost"
          ? parsed.lastLight
          : DEFAULT_PREFERENCES.lastLight,
      brand: validBrand,
      locale: validLocale,
      fontSize: clampFontSize(parsed.fontSize ?? DEFAULT_PREFERENCES.fontSize),
      monoFont: validFont,
      blocksMode:
        typeof parsed.blocksMode === "boolean" ? parsed.blocksMode : DEFAULT_PREFERENCES.blocksMode,
      envPreviewMode: parsed.envPreviewMode === "remote" ? "remote" : "local",
      orbitalMode: parsed.orbitalMode === "free" ? "free" : "snap",
      orbitalDepth: parsed.orbitalDepth === "flat" ? "flat" : "3d",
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
    "theme" | "brand" | "locale" | "fontSize" | "monoFont" | "blocksMode" | "envPreviewMode"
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
}
