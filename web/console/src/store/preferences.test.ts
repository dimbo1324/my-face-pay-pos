import { beforeEach, describe, expect, it } from "vitest";
import {
  applyPreferencesToDocument,
  clampFontSize,
  DEFAULT_PREFERENCES,
  isDarkTheme,
  loadPreferences,
  savePreferences,
  THEME_LIST,
} from "./preferences";

const STORAGE_KEY = "facepay.console.prefs.v1";

describe("clampFontSize", () => {
  it("keeps the size inside 11.5..17.5 in half-pixel steps", () => {
    expect(clampFontSize(4)).toBe(11.5);
    expect(clampFontSize(40)).toBe(17.5);
    expect(clampFontSize(13.3)).toBe(13.5);
  });

  it("falls back to the default for non-finite input", () => {
    expect(clampFontSize(Number.NaN)).toBe(DEFAULT_PREFERENCES.fontSize);
    expect(clampFontSize(Number.POSITIVE_INFINITY)).toBe(DEFAULT_PREFERENCES.fontSize);
  });
});

describe("isDarkTheme", () => {
  it("agrees with the theme catalogue", () => {
    for (const theme of THEME_LIST) {
      expect(isDarkTheme(theme.id)).toBe(theme.mode === "dark");
    }
  });
});

describe("loadPreferences", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  it("returns the defaults when nothing is stored", () => {
    expect(loadPreferences()).toEqual(DEFAULT_PREFERENCES);
  });

  it("returns the defaults for corrupt JSON", () => {
    window.localStorage.setItem(STORAGE_KEY, "{not json");

    expect(loadPreferences()).toEqual(DEFAULT_PREFERENCES);
  });

  it("round-trips valid preferences", () => {
    const prefs = {
      ...DEFAULT_PREFERENCES,
      theme: "slate-frost" as const,
      lastLight: "slate-frost" as const,
      brand: "violet" as const,
      locale: "ru" as const,
      fontSize: 15,
      monoFont: "fira" as const,
      uiFont: "manrope" as const,
      blocksMode: false,
      envPreviewMode: "remote" as const,
      barsPinned: false,
    };

    savePreferences(prefs);

    expect(loadPreferences()).toEqual(prefs);
  });

  it("replaces every unknown value with its default", () => {
    window.localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        theme: "neon",
        lastDark: "daylight-eng",
        lastLight: "tokyo-night",
        brand: "pink",
        locale: "fr",
        fontSize: "big",
        monoFont: "comic",
        uiFont: "toString",
        blocksMode: "yes",
        envPreviewMode: "cloud",
        barsPinned: "sometimes",
      }),
    );

    expect(loadPreferences()).toEqual(DEFAULT_PREFERENCES);
  });

  it("migrates the retired amber theme and brand to the defaults", () => {
    window.localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        ...DEFAULT_PREFERENCES,
        theme: "amber-foundry",
        lastDark: "amber-foundry",
        brand: "amber",
      }),
    );

    expect(loadPreferences()).toEqual(DEFAULT_PREFERENCES);
  });

  it("migrates retired mono fonts that were never bundled to the default", () => {
    window.localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({ ...DEFAULT_PREFERENCES, monoFont: "space" }),
    );

    expect(loadPreferences().monoFont).toBe(DEFAULT_PREFERENCES.monoFont);
  });

  it("defaults to the StreamPay dark theme with pinned bars", () => {
    expect(DEFAULT_PREFERENCES.theme).toBe("streampay-dark");
    expect(DEFAULT_PREFERENCES.lastLight).toBe("streampay-light");
    expect(DEFAULT_PREFERENCES.brand).toBe("streampay");
    expect(DEFAULT_PREFERENCES.barsPinned).toBe(true);
  });

  it("ignores retired fields such as the old orbital modes", () => {
    window.localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({ ...DEFAULT_PREFERENCES, orbitalMode: "free", orbitalDepth: "3d" }),
    );

    expect(loadPreferences()).toEqual(DEFAULT_PREFERENCES);
  });
});

describe("applyPreferencesToDocument", () => {
  it("writes theme, mode, brand, locale and font variables onto the root element", () => {
    applyPreferencesToDocument(
      { ...DEFAULT_PREFERENCES, theme: "daylight-eng", brand: "cobalt", locale: "es-UY" },
      "remote",
    );

    const root = document.documentElement;
    expect(root.dataset.theme).toBe("daylight-eng");
    expect(root.dataset.mode).toBe("light");
    expect(root.dataset.brand).toBe("cobalt");
    expect(root.dataset.env).toBe("remote");
    expect(root.lang).toBe("es-UY");
    expect(root.style.getPropertyValue("--term-size")).toBe(`${DEFAULT_PREFERENCES.fontSize}px`);
    expect(root.style.getPropertyValue("--font-ui")).toContain("Inter Variable");
  });
});
