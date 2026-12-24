#!/usr/bin/env node
// Syntax-checks every JavaScript block of bridge/assets/app.html and smoke-tests the i18n
// runtime (t / tn / fallback / setLang) in Node's vm with a tiny DOM stub. No dependencies.
//   node tools/check_web_scripts.mjs
import { readFileSync, writeFileSync, mkdtempSync, rmSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const page = readFileSync(join(root, "bridge/assets/app.html"), "utf8");
const en = JSON.parse(readFileSync(join(root, "bridge/assets/i18n/en.json"), "utf8"));
const ru = JSON.parse(readFileSync(join(root, "bridge/assets/i18n/ru.json"), "utf8"));
// The same merged object the Rust bridge embeds for {{I18N}} (bridge/src/app.rs, const I18N).
const bundled = page.replace("{{I18N}}", `{"en":${JSON.stringify(en)},"ru":${JSON.stringify(ru)}}`);

let failures = 0;
const ok = (cond, msg) => { if (cond) { console.log("  ok  " + msg); } else { failures++; console.log("  FAIL " + msg); } };

// ---- 1. node --check on every executable <script> block -----------------------------------------
const blocks = [...page.matchAll(/<script([^>]*)>([\s\S]*?)<\/script>/g)];
const jsBlocks = blocks.filter((m) => !/application\/json/.test(m[1])).map((m) => m[2]);
ok(jsBlocks.length === 3, `found ${jsBlocks.length} JavaScript blocks (i18n core, panel, event handlers)`);
const dir = mkdtempSync(join(tmpdir(), "starscreen-i18n-"));
try {
  jsBlocks.forEach((code, i) => {
    const file = join(dir, `block-${i + 1}.js`);
    writeFileSync(file, code);
    const r = spawnSync(process.execPath, ["--check", file], { encoding: "utf8" });
    ok(r.status === 0, `node --check block ${i + 1}${r.status ? ": " + (r.stderr || r.stdout).trim().split("\n").slice(0, 6).join(" | ") : ""}`);
  });
} finally {
  rmSync(dir, { recursive: true, force: true });
}

// ---- 2. i18n runtime smoke test ------------------------------------------------------------------
const core = jsBlocks.find((c) => c.includes("const I18N_FALLBACK"));
ok(!!core, "i18n core script found");
const store = new Map();
const doc = {
  title: "",
  documentElement: {},
  body: { dataset: {} },
  getElementById: (id) => (id === "i18n-data" ? { textContent: `{"en":${JSON.stringify(en)},"ru":${JSON.stringify(ru)}}` } : null),
  querySelectorAll: () => [],
  querySelector: () => null,
};
const sandbox = {
  document: doc,
  navigator: { language: "ru-RU" },
  S: null, // declared as `let S = null` by the panel script in the browser
  localStorage: {
    getItem: (k) => (store.has(k) ? store.get(k) : null),
    setItem: (k, v) => store.set(k, String(v)),
    removeItem: (k) => store.delete(k),
  },
};
vm.createContext(sandbox);
vm.runInContext(core + "\n;globalThis.__api = { t, tn, setLang, knownLang, getLang: () => LANG, I18N_DATA };", sandbox);
const { t, tn, setLang, knownLang, getLang, I18N_DATA } = sandbox.__api;

ok(getLang() === "ru", "first visit with navigator.language=ru-RU starts in Russian");
ok(t("nav.status") === ru["nav.status"], "t() returns the Russian text");
ok(t("no.such.key") === "no.such.key", "unknown key falls back to the key itself");
const savedRu = I18N_DATA.ru["nav.log"];
delete I18N_DATA.ru["nav.log"];
ok(t("nav.log") === en["nav.log"], "key missing in Russian falls back to English");
I18N_DATA.ru["nav.log"] = savedRu;
ok(t("nav.age.sec", { n: 5 }) === ru["nav.age.sec"].replace("{n}", "5"), "t() substitutes {placeholders}");
ok(/5/.test(t("nav.age.sec", { n: 5 })) && !/\{n\}/.test(t("nav.age.sec", { n: 5 })), "no placeholder is left after substitution");
ok(tn("vosk.teach", 1, { cmd: "map", n: 1 }) === ru["vosk.teach.one"].replace("{cmd}", "map").replace("{n}", "1"), "tn(key, 1) picks .one");
ok(tn("vosk.teach", 2, { cmd: "map", n: 2 }) === ru["vosk.teach.other"].replace("{cmd}", "map").replace("{n}", "2"), "tn(key, 2) picks .other");
ok(tn("vosk.teach", 2, { cmd: "map", n: 2 }).includes("map") && tn("vosk.teach", 2, { cmd: "map", n: 2 }).includes("2"), "tn() passes variables through");
ok(tn("mp.sent_partial", 1, { n: 1 }) === ru["mp.sent_partial.one"].replace("{n}", "1"), "page designer: tn(key, 1) picks the singular warning");
ok(tn("mp.sent_partial", 3, { n: 3 }) === ru["mp.sent_partial.other"].replace("{n}", "3"), "page designer: tn(key, 3) picks the plural warning");
ok(tn("mp.sent_partial", 3, { n: 3 }).includes("3"), "page designer: the widget count is passed into the warning");
// The 2.0 surfaces added upstream (page designer, themes, radio, new companion controls)
// must all resolve from the Russian catalog, not silently fall back to English.
for (const key of ["nav.mypage", "mp.lead", "mp.sent", "th.lead", "th.auto_note", "rd.title", "rd.wave.eq", "cp.strict.note", "cp.sound.helmet"]) {
  ok(ru[key] && t(key) === ru[key], `2.0 string ${key} comes from ru.json`);
}
ok(t("th.pic_alt", { name: "AEGS" }) === ru["th.pic_alt"].replace("{name}", "AEGS"), "theme picture description substitutes its theme name");
const savedEq = I18N_DATA.ru["rd.wave.eq"];
delete I18N_DATA.ru["rd.wave.eq"];
ok(t("rd.wave.eq") === en["rd.wave.eq"], "a 2.0 key missing in Russian falls back to English");
I18N_DATA.ru["rd.wave.eq"] = savedEq;
setLang("xx", { remember: false, initial: true });
ok(getLang() === "en" && doc.documentElement.lang === "en", "unknown language code falls back to English and sets <html lang>");
ok(doc.title === en["app.title"], "document.title is localized (English fallback)");
setLang("ru", { initial: true });
ok(getLang() === "ru" && doc.documentElement.lang === "ru", "setLang('ru') switches <html lang>");
ok(doc.title === ru["app.title"], "document.title switches to Russian");
ok(store.get("starscreen.lang") === "ru", "choice is saved in localStorage");
setLang("en", { initial: true });
ok(doc.title === en["app.title"] && store.get("starscreen.lang") === "en", "switching back to English works and is remembered");
ok(knownLang("en") && knownLang("ru") && !knownLang("de"), "only registered languages are accepted");

// Every formatted string must survive a full set of its placeholders in both languages.
for (const [lang, dict] of [["en", en], ["ru", ru]]) {
  setLang(lang, { initial: true });
  let bad = 0;
  for (const key of Object.keys(dict)) {
    const names = [...new Set([...dict[key].matchAll(/\{(\w+)\}/g)].map((m) => m[1]))];
    const vars = Object.fromEntries(names.map((n) => [n, "42"]));
    const out = t(key, vars);
    if (/\{\w+\}/.test(out)) bad++;
  }
  ok(bad === 0, `every ${lang} string formats cleanly with its placeholders`);
}

console.log(failures ? `FAIL: ${failures} check(s) failed` : "PASS: scripts parse and the i18n runtime behaves");
process.exit(failures ? 1 : 0);
