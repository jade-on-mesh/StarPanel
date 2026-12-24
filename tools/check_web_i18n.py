#!/usr/bin/env python3
"""Validate the web panel's language files and every key used in bridge/assets/app.html.

Run from anywhere:  python tools/check_web_i18n.py
Exit code 0 = consistent; 1 = a mismatch was found. Standard library only.
"""
import json
import re
import sys
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "bridge" / "assets"
I18N = ASSETS / "i18n"
PAGE = ASSETS / "app.html"
FALLBACK = "en"
ATTRS = ("data-i18n", "data-i18n-html", "data-i18n-placeholder", "data-i18n-title", "data-i18n-aria-label", "data-i18n-alt")
VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"}
PLACEHOLDER = re.compile(r"\{(\w+)\}")


def load(lang):
    path = I18N / f"{lang}.json"
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        fail(f"{path.relative_to(ROOT)}: {exc}")
        return {}
    if not isinstance(data, dict) or not all(isinstance(k, str) and isinstance(v, str) for k, v in data.items()):
        fail(f"{path.relative_to(ROOT)}: expected a flat JSON object of string keys to string values")
        return {}
    return data


ERRORS = []


def fail(message):
    ERRORS.append(message)


def norm(text):
    return " ".join(text.replace("\xa0", " ").split())


def markup_signature(text):
    tags = re.findall(r"</?([a-zA-Z0-9]+)", text)
    tags = [t.lower() for t in tags if t.lower() not in ("br",)]
    hrefs = re.findall(r'href="([^"]*)"', text)
    return sorted(tags), sorted(hrefs)


class TextCollector(HTMLParser):
    """The text a browser would render for a dictionary value with inline markup."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.parts = []

    def handle_data(self, data):
        self.parts.append(data)


def rendered_text(markup):
    collector = TextCollector()
    collector.feed(markup)
    collector.close()
    return "".join(collector.parts)


class Page(HTMLParser):
    """Collects elements carrying a data-i18n* attribute and their own text."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.stack = []
        self.nodes = []

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        node = {"tag": tag, "attrs": a, "own": [], "children": 0}
        if any(k in a for k in ATTRS):
            self.nodes.append(node)
        if self.stack:
            self.stack[-1]["children"] += 1
        if tag not in VOID:
            self.stack.append(node)

    def handle_startendtag(self, tag, attrs):
        a = dict(attrs)
        if any(k in a for k in ATTRS):
            self.nodes.append({"tag": tag, "attrs": a, "own": [], "children": 0})

    def handle_endtag(self, tag):
        for i in range(len(self.stack) - 1, -1, -1):
            if self.stack[i]["tag"] == tag:
                # Give descendants' text to the parent so nested inline markup counts as its text.
                if i > 0:
                    for node in self.stack[i:]:
                        self.stack[i - 1]["own"].extend(node["own"])
                del self.stack[i:]
                return

    def handle_data(self, data):
        if self.stack:
            self.stack[-1]["own"].append(data)


def main():
    # Every bridge/assets/i18n/<code>.json is a language; English is the reference.
    codes = sorted(p.stem for p in I18N.glob("*.json"))
    if FALLBACK not in codes:
        fail(f"{FALLBACK}.json is missing from {I18N.relative_to(ROOT)}")
        return finish(0)
    langs = [FALLBACK] + [c for c in codes if c != FALLBACK]
    dicts = {lang: load(lang) for lang in langs}
    if ERRORS:
        return finish(0, {})
    en = dicts[FALLBACK]

    # ---- dictionary parity -----------------------------------------------------------------
    same = {}
    for lang in langs[1:]:
        other = dicts[lang]
        for key in sorted(set(en) - set(other)):
            fail(f"key missing from {lang}.json: {key}")
        for key in sorted(set(other) - set(en)):
            fail(f"key missing from {FALLBACK}.json (present in {lang}.json): {key}")
        same[lang] = []
        for key in sorted(set(en) & set(other)):
            a, b = en[key], other[key]
            if not a.strip() or not b.strip():
                fail(f"empty value: {lang}.json {key}")
                continue
            pa, pb = set(PLACEHOLDER.findall(a)), set(PLACEHOLDER.findall(b))
            if pa != pb:
                fail(f"placeholder mismatch in {key}: en {sorted(pa)} vs {lang} {sorted(pb)}")
            if key.endswith("_html"):
                sa, sb = markup_signature(a), markup_signature(b)
                if sa != sb:
                    fail(f"markup mismatch in {key}: en {sa} vs {lang} {sb}")
            if a == b:
                same[lang].append(key)

    # ---- page: markup, dictionary injection, switcher --------------------------------------
    html = PAGE.read_text(encoding="utf-8")
    if "{{I18N}}" not in html or 'id="i18n-data"' not in html:
        fail("app.html: the #i18n-data block with {{I18N}} is missing")
    if not re.search(r'<html lang="">?', html) and not re.search(r'<html lang="[^"]*"', html):
        fail("app.html: <html> has no lang attribute")
    if html.count('class="lang-select"') < 2:
        fail("app.html: expected the language switcher in the sidebar and in Options (class lang-select)")
    m = re.search(r"const LANGS = \[(.*?)\];", html, flags=re.S)
    registered = re.findall(r'\[\s*"([a-z-]+)"\s*,', m.group(1)) if m else []
    for code in langs:
        if code not in registered:
            fail(f"app.html: LANGS has no entry for {code}.json")
        if f"assets/i18n/{code}.json" not in (ROOT / "bridge" / "src" / "app.rs").read_text(encoding="utf-8"):
            fail(f"bridge/src/app.rs: const I18N does not include assets/i18n/{code}.json")
    for code in registered:
        if code not in langs:
            fail(f"app.html: LANGS lists '{code}' but bridge/assets/i18n/{code}.json does not exist")
    markup = html.split('<script id="i18n-data"')[0]
    page = Page()
    page.feed(markup)
    used_attrs = {a: 0 for a in ATTRS}
    for node in page.nodes:
        a = node["attrs"]
        for attr in ATTRS:
            if attr not in a:
                continue
            used_attrs[attr] += 1
            key = a[attr]
            if key not in en:
                fail(f"app.html <{node['tag']}> {attr}=\"{key}\": unknown key")
                continue
            text = "".join(node["own"])
            if attr == "data-i18n":
                if node["children"]:
                    fail(f"app.html <{node['tag']}> data-i18n=\"{key}\": element has child elements; use data-i18n-html or split it")
                if norm(text) != norm(en[key]):
                    fail(f"app.html <{node['tag']}> data-i18n=\"{key}\" text differs from en.json:\n    page: {norm(text)[:120]}\n    en:   {norm(en[key])[:120]}")
            elif attr == "data-i18n-html":
                if norm(text) != norm(rendered_text(en[key])):
                    fail(f"app.html <{node['tag']}> data-i18n-html=\"{key}\": visible text differs from en.json")
            elif attr == "data-i18n-placeholder":
                if norm(a.get("placeholder", "")) != norm(en[key]):
                    fail(f"app.html <{node['tag']}> placeholder differs from en.json for {key}: {a.get('placeholder')!r} vs {en[key]!r}")
            elif attr == "data-i18n-title":
                if norm(a.get("title", "")) != norm(en[key]):
                    fail(f"app.html <{node['tag']}> title differs from en.json for {key}")
            elif attr == "data-i18n-aria-label":
                if norm(a.get("aria-label", "")) != norm(en[key]):
                    fail(f"app.html <{node['tag']}> aria-label differs from en.json for {key}: {a.get('aria-label')!r} vs {en[key]!r}")
            elif attr == "data-i18n-alt":
                if norm(a.get("alt", "")) != norm(en[key]):
                    fail(f"app.html <{node['tag']}> alt differs from en.json for {key}")

    # ---- page: keys referenced from JavaScript ---------------------------------------------
    scripts = []
    for attrs, body in re.findall(r"<script([^>]*)>(.*?)</script>", html, flags=re.S):
        if "application/json" in attrs:
            continue
        scripts.append(body)
    js = "\n".join(scripts)
    used = set()
    for node in page.nodes:
        for attr in ATTRS:
            if attr in node["attrs"]:
                used.add(node["attrs"][attr])
    calls = 0
    for m in re.finditer(r"(?<![A-Za-z0-9_$.])(t|tn)\(\s*([\"'])([^\"']+)\2", js):
        calls += 1
        key = m.group(3)
        if m.group(1) == "tn":
            used.update((key + ".one", key + ".other"))
        else:
            used.add(key)
    # Keys can also live in lookup tables (place names, companion states, Linux placeholders).
    for m in re.finditer(r"([\"'])([a-z][a-z0-9_-]*(?:\.[a-z0-9_-]+)+)\1", js):
        if m.group(2) in en:
            used.add(m.group(2))
    for key in sorted(used - set(en)):
        fail(f"app.html JavaScript uses unknown key: {key}")
    for key in sorted(set(en) - used):
        fail(f"en.json key is never used in app.html: {key}")

    # ---- report ----------------------------------------------------------------------------
    stats = {
        "keys": len(en),
        "langs": langs,
        "static": used_attrs["data-i18n"],
        "html": used_attrs["data-i18n-html"],
        "placeholder": used_attrs["data-i18n-placeholder"],
        "aria": used_attrs["data-i18n-aria-label"],
        "alt": used_attrs["data-i18n-alt"],
        "title": used_attrs["data-i18n-title"],
        "calls": calls,
        "dynamic_keys": len(used),
        "same": same,
    }
    return finish(stats)


def finish(stats):
    if ERRORS:
        print(f"FAIL: {len(ERRORS)} problem(s)")
        for e in ERRORS:
            print(" -", e)
        return 1
    langs = stats["langs"]
    print(f"PASS: {stats['keys']} keys in each of: " + ", ".join(langs))
    print(f"  markup: data-i18n={stats['static']}, data-i18n-html={stats['html']}, placeholder={stats['placeholder']}, aria-label={stats['aria']}, alt={stats['alt']}, title={stats['title']}")
    print(f"  scripts: {stats['calls']} t()/tn() calls, {stats['dynamic_keys']} keys (including lookup tables) - all used, none unknown")
    for lang in langs[1:]:
        if stats["same"][lang]:
            print(f"  identical en/{lang} values (technical tokens): " + ", ".join(stats["same"][lang]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
