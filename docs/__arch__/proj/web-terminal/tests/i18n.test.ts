import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { SafeStorage } from "../src/core/SafeStorage.ts";
import { I18nService } from "../src/i18n/I18nService.ts";
import { DEFAULT_LOCALE, LOCALES } from "../src/i18n/languages.ts";
import { en } from "../src/i18n/locales/en.ts";
import { esUY } from "../src/i18n/locales/esUY.ts";
import { ru } from "../src/i18n/locales/ru.ts";
import type { TranslationKey } from "../src/i18n/TranslationDictionary.ts";

describe("i18n dictionaries & I18nService", () => {
  it("uses English as DEFAULT_LOCALE and exposes en, ru, and es-UY metadata", () => {
    assert.equal(DEFAULT_LOCALE, "en");
    assert.deepEqual(
      LOCALES.map((item) => item.code),
      ["en", "ru", "es-UY"],
    );
  });

  it("defines every translation key with non-empty strings across en, ru, and es-UY", () => {
    const enKeys = Object.keys(en) as TranslationKey[];
    const ruKeys = Object.keys(ru);
    const esKeys = Object.keys(esUY);

    assert.ok(enKeys.length > 100, "Expected comprehensive dictionary");
    assert.equal(ruKeys.length, enKeys.length);
    assert.equal(esKeys.length, enKeys.length);

    for (const key of enKeys) {
      assert.ok(en[key].trim().length > 0, `Empty en value for ${key}`);
      assert.ok(ru[key].trim().length > 0, `Empty ru value for ${key}`);
      assert.ok(esUY[key].trim().length > 0, `Empty es-UY value for ${key}`);
    }
  });

  it("interpolates placeholder variables and persists locale changes", () => {
    const storage = new SafeStorage(null);
    const service = new I18nService(storage);
    const seenLocales: string[] = [];

    const unsubscribe = service.subscribe((locale) => {
      seenLocales.push(locale);
    });

    assert.equal(service.locale, "en");
    assert.equal(
      service.t("terminal.showingCount", { shown: 12, total: 50 }),
      "Showing 12 of 50",
    );

    service.setLocale("ru");
    assert.equal(service.locale, "ru");
    assert.equal(
      service.t("terminal.showingCount", { shown: 12, total: 50 }),
      "Показано 12 из 50",
    );

    service.setLocale("es-UY");
    assert.equal(service.locale, "es-UY");
    assert.equal(
      service.t("terminal.bufferedNotice", { count: 7 }),
      "7 entradas nuevas en cola mientras estás en pausa",
    );

    unsubscribe();
    assert.deepEqual(seenLocales, ["ru", "es-UY"]);

    const restored = new I18nService(storage);
    assert.equal(restored.locale, "es-UY");
  });

  it("uses authentic Uruguayan Spanish voseo in es-UY", () => {
    assert.match(esUY["pipeline.subtitle"], /Mirá/);
    assert.match(esUY["overview.quickActionsTitle"], /Simulá/);
    assert.match(esUY["pipeline.animateFlow"], /Animá/);
    assert.match(esUY["terminal.newTab"], /Abrí/);
    assert.match(esUY["terminal.splitView"], /Dividí/);
    assert.match(esUY["terminal.searchPlaceholder"], /Filtrá/);
    assert.equal(esUY["terminal.pause"], "Pausá");
    assert.equal(esUY["terminal.export"], "Exportá");
    assert.equal(esUY["drawer.copyJson"], "Copiá el JSON");
    assert.equal(esUY["terminal.clearSimulated"], "Limpiá los simulados");
  });

  it("references out/logs/log-level without a leading dot across all locales", () => {
    for (const dict of [en, ru, esUY]) {
      assert.ok(dict["settings.logLevelDesc"].includes("out/logs/log-level"));
      assert.ok(!dict["settings.logLevelDesc"].includes("out/logs/.log-level"));
      assert.ok(dict["category.admin"].trim().length > 0);
    }
  });
});
