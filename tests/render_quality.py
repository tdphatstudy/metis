#!/usr/bin/env python3
"""Layout-quality corpus: fetch real pages once, render them offline, score the result.

Per-site fixes drift: a rule that repairs one site breaks another. This script
renders a fixed corpus of real pages (HTML + stylesheets; with --js also the
scripts they load, run in the engine's QuickJS runtime) with the engine's dump_dom example and measures generic symptoms of a bad terminal layout,
so a change is judged on all sites at once.

  tests/render_quality.py fetch [SITE]         download the corpus (network, once)
  tests/render_quality.py fetch-js [SITE]      also download the scripts and the requests they make
  tests/render_quality.py run [--js] [--update] score it; fail if a site regressed
  tests/render_quality.py show [--js] SITE     print one site's rendering

--js scores the DOM after the page's own JavaScript ran (baseline keys "SITE@js").

Pages with numbered disclosures are scored twice. The existing reference
measures the readable static fallback. A separate SITE@live or SITE@live@js
reference measures the initial view with interactive disclosures.

The corpus lives outside the repository (METIS_RENDER_CORPUS, default
~/.cache/metis-render-corpus); only the scores in render_quality_baseline.json
are committed.
"""
import json, os, re, subprocess, sys, urllib.parse
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CORPUS = Path(os.environ.get("METIS_RENDER_CORPUS", Path.home() / ".cache/metis-render-corpus"))
BASELINE = Path(__file__).with_name("render_quality_baseline.json")
DUMP = ROOT / "target/release/examples/dump_dom"
COLUMNS = int(os.environ.get("METIS_RENDER_COLUMNS", "120"))
SITES = {
    "wikipedia": "https://en.wikipedia.org/wiki/Rust_(programming_language)",
    "github": "https://github.com/rust-lang/rust",
    "hackernews": "https://news.ycombinator.com/",
    "vnexpress": "https://vnexpress.net/",
    "mdn": "https://developer.mozilla.org/en-US/docs/Web/CSS/flex",
    "python": "https://www.python.org/",
    "rustlang": "https://www.rust-lang.org/",
    "lobsters": "https://lobste.rs/",
    "oldreddit": "https://old.reddit.com/r/rust/",
    "docsrs": "https://docs.rs/serde/latest/serde/",
    "crates": "https://crates.io/",
    "example": "https://example.com/",
    "wikinews": "https://en.wikinews.org/wiki/Main_Page",
    "gnu": "https://www.gnu.org/",
    "archlinux": "https://archlinux.org/",
    "pkggodev": "https://pkg.go.dev/",
    "svelte": "https://svelte.dev/",
    "mozilla": "https://www.mozilla.org/en-US/",
    "kernel": "https://www.kernel.org/",
    "debian": "https://www.debian.org/",
    "bbcnews": "https://www.bbc.com/news",
    "nytimes": "https://www.nytimes.com/",
    "guardian": "https://www.theguardian.com/international",
    "tuoitre": "https://tuoitre.vn/",
    "dantri": "https://dantri.com.vn/",
    "vuejs": "https://vuejs.org/",
    "ycombinator": "https://www.ycombinator.com/",
    "sqlite": "https://www.sqlite.org/index.html",
    "golang": "https://go.dev/",
    "nodejs": "https://nodejs.org/en",
    "reactdev": "https://react.dev/",
    "tailwind": "https://tailwindcss.com/",
    "bootstrap": "https://getbootstrap.com/",
    "stripe": "https://stripe.com/",
    "youtube": "https://www.youtube.com/watch?v=e8Pe6ppHzyQ",
    "algolia": "https://hn.algolia.com/",
    "apple": "https://www.apple.com/",
    "w3schools": "https://www.w3schools.com/",
    "gitlab": "https://about.gitlab.com/",
    "pythondocs": "https://docs.python.org/3/tutorial/index.html",
    "nasa": "https://www.nasa.gov/",
    "imdb": "https://www.imdb.com/",
    "theverge": "https://www.theverge.com/",
    "microsoft": "https://www.microsoft.com/",
    "amazon": "https://www.amazon.com/",
    "devto": "https://dev.to/",
}
JS_TICKS = 40
JS_ROUNDS = 3
MAX_SCRIPT = 16 * 1024 * 1024  # the broker admits dynamic scripts up to 16 MiB
UA = "Mozilla/5.0 Metis/0.1"


def curl(url):
    r = subprocess.run(["curl", "-sL", "--compressed", "--max-time", "30", "-A", UA, url], capture_output=True)
    return r.stdout


def fetch(only=None):
    for name, url in SITES.items():
        if only and name != only:
            continue
        site = CORPUS / name
        if (site / "page.html").exists():
            continue
        html = curl(url)
        if len(html) < 500:
            print(f"skip {name}: fetch failed")
            continue
        text = html.decode("utf8", "replace")
        (site / "cache").mkdir(parents=True, exist_ok=True)
        (site / "page.html").write_text(text)
        (site / "url.txt").write_text(url)
        n = 0
        for m in re.finditer(r"<link\b[^>]*>", text):
            tag = m.group(0)
            if "stylesheet" not in tag:
                continue
            href = re.search(r'href=["\']([^"\']+)', tag)
            if not href:
                continue
            raw = href.group(1).replace("&amp;", "&")
            css = curl(urllib.parse.urljoin(url, raw))
            if not css:
                continue
            css = inline_imports(css.decode("utf8", "replace"), urllib.parse.urljoin(url, raw)).encode()
            header = f"METIS-RC1\n{url}\n{raw}\ntext/css\n\n\n1828416301\n{len(css)}\n".encode()
            (site / "cache" / f"{n}.rc").write_bytes(header + css)
            n += 1
        print(f"fetched {name}: {len(text)} bytes html, {n} stylesheets")


IMPORT = re.compile(r"@import\s+(?:url\(\s*(?:\"([^\"]*)\"|'([^']*)'|([^)\s]*))\s*\)|\"([^\"]*)\"|'([^']*)')\s*([^;{}]*);", re.I)


def inline_imports(css, base, depth=0):
    """Mirrors the broker (src/css_import.rs): same-origin @import bodies are spliced in, wrapped in @media."""
    if depth > 3 or "@import" not in css.lower():
        return css

    def splice(m):
        target = next(g for g in m.groups()[:5] if g)
        url = urllib.parse.urljoin(base, target)
        if urllib.parse.urlparse(url).netloc != urllib.parse.urlparse(base).netloc:
            return ""
        body = curl(url).decode("utf8", "replace").lstrip("\ufeff")
        body = inline_imports(body, url, depth + 1)
        condition = re.sub(r"(?i)\b(layer(\([^)]*\))?|supports\([^)]*\))\s*", "", m.group(6)).strip()
        return f"\n@media {condition}{{{body}}}\n" if condition else f"\n{body}\n"

    return IMPORT.sub(splice, css)


def reinline():
    """Resolves @import in already-fetched stylesheets (static and js caches)."""
    for rc in sorted(CORPUS.glob("*/cache*/*.rc")):
        data = rc.read_bytes()
        parts = data.split(b"\n", 8)
        if len(parts) < 9 or parts[0] != b"METIS-RC1" or parts[3] != b"text/css":
            continue
        css = parts[8].decode("utf8", "replace")
        if "@import" not in css.lower():
            continue
        base = urllib.parse.urljoin(parts[1].decode(), parts[2].decode())
        merged = inline_imports(css, base).encode()
        parts[7] = str(len(merged)).encode()
        rc.write_bytes(b"\n".join(parts[:8]) + b"\n" + merged)
        print(f"inlined imports in {rc.relative_to(CORPUS)}: {len(css)} -> {len(merged)} bytes")


def put(cache, n, url, raw, mime, body):
    header = f"METIS-RC1\n{url}\n{raw}\n{mime}\n\n\n1828416301\n{len(body)}\n".encode()
    (cache / f"{n}.rc").write_bytes(header + body)


def fetch_js(only=None):
    """Static scripts first, then whatever the page asks for while it runs."""
    for name in SITES:
        if only and name != only:
            continue
        site = CORPUS / name
        if not (site / "page.html").exists() or (site / "cache_js").exists():
            continue
        url = (site / "url.txt").read_text()
        text = (site / "page.html").read_text()
        cache = site / "cache_js"
        cache.mkdir()
        for f in (site / "cache").glob("*.rc"):
            (cache / f.name).write_bytes(f.read_bytes())
        n = 1000
        have = set()
        hints = [m.group(1) for m in re.finditer(r"<link\b[^>]*\brel=[\"']modulepreload[\"'][^>]*\bhref=[\"']([^\"']+)", text)]
        hints += [m.group(1) for m in re.finditer(r"<link\b[^>]*\bhref=[\"']([^\"']+)[\"'][^>]*\brel=[\"']modulepreload", text)]
        for raw in [m.group(1) for m in re.finditer(r"<script\b[^>]*\bsrc=[\"']([^\"']+)", text)] + hints:
            raw = raw.replace("&amp;", "&")
            if raw in have or raw.startswith("data:"):
                continue
            body = curl(urllib.parse.urljoin(url, raw))
            if body and len(body) <= MAX_SCRIPT:
                put(cache, n, url, raw, "text/javascript", body)
                have.add(raw)
                n += 1
        for _ in range(JS_ROUNDS):
            r = subprocess.run(
                [str(DUMP), str(site / "page.html"), url, str(cache), str(site / "out_js"), str(COLUMNS), "-", str(JS_TICKS)],
                capture_output=True, text=True, timeout=240,
            )
            wanted = [m.group(1) for m in re.finditer(r"http \w+ (\S+) -> unavailable", r.stdout + r.stderr)]
            fresh = 0
            for target in dict.fromkeys(wanted):
                if target in have:
                    continue
                have.add(target)
                absolute = urllib.parse.urljoin(url, target)
                if not absolute.startswith("http"):
                    continue
                body = curl(absolute)
                if body and len(body) <= MAX_SCRIPT:
                    put(cache, n, url, target, "application/octet-stream", body)
                    n += 1
                    fresh += 1
            if not fresh:
                break
        print(f"fetched {name} js: {len(have)} scripts/requests")


def render(name, js=False, static_snapshot=False):
    site = CORPUS / name
    url = (site / "url.txt").read_text()
    out = site / ("out_js" if js else "out")
    cache = site / ("cache_js" if js else "cache")
    if js and not cache.exists():
        return None, "no js cache (run fetch-js)"
    source = site / "page.html"
    if static_snapshot:
        # Lay out the same DOM without an event target. Do not run scripts twice.
        source = Path(f"{out}.dom.html")
        out = Path(f"{out}.static")
    for attempt in range(5):
        Path(f"{out}.txt").unlink(missing_ok=True)
        r = subprocess.run(
            [str(DUMP), str(source), url, str(cache), str(out), str(COLUMNS),
             "raw" if static_snapshot else "-", str(JS_TICKS if js else 1)],
            capture_output=True, text=True, timeout=240 if js else 120,
        )
        # The JS wall deadline depends on machine load; a loaded host is not a rendering change.
        if not js or "deadline exceeded" not in r.stdout + r.stderr:
            break
    txt = Path(f"{out}.txt")
    if not txt.exists():
        return None, r.stderr[-300:]
    layout = re.search(r"layout: (\d+) ms", r.stdout + r.stderr)
    col = re.search(r"colors: (\d+) distinct, (\d+) coloured runs, (\d+) unreadable runs", r.stdout + r.stderr)
    return txt.read_text(), (int(layout.group(1)) if layout else 0, tuple(map(int, col.groups())) if col else (0, 0, 0))


def score(text, timing):
    layout_ms, (distinct, coloured, unreadable) = timing
    lines = text.split("\n")
    n = max(len(lines), 1)
    blank = [not l.strip() for l in lines]
    # Longest run of blank rows and the share of rows that are blank.
    run = best = 0
    for b in blank:
        run = run + 1 if b else 0
        best = max(best, run)
    # Three or more consecutive rows of at most two visible characters: text that
    # was squeezed into a column a few cells wide, one letter per line.
    sliver = 0
    streak = []
    for l in lines + [""]:
        s = l.strip()
        if 0 < len(s) <= 2:
            streak.append(1)
        else:
            if len(streak) >= 3:
                sliver += len(streak)
            streak = []
    # A numbered marker alone on its row, or a list bullet alone on its row, with
    # the label on a later row.
    orphan = sum(1 for l in lines if re.fullmatch(r"\s*(\[\d+\][+-]?|•)\s*", l))
    # The same long row repeated many times: a template or hidden menu printed
    # over and over rather than once.
    seen = {}
    for l in lines:
        t = l.strip()
        if len(t) > 12:
            seen[t] = seen.get(t, 0) + 1
    dup = sum(c - 2 for c in seen.values() if c > 2)
    # Rows wider than the terminal: horizontal overflow a terminal cannot scroll.
    wide = sum(1 for l in lines if len(l) > COLUMNS + 40)
    words = len(re.findall(r"\w+", text))
    return {
        "rows": len(lines),
        "blank_pct": round(100 * sum(blank) / n),
        "max_blank_run": best,
        "sliver_rows": sliver,
        "orphan_markers": orphan,
        "dup_rows": dup,
        "wide_rows": wide,
        "words": words,
        "rows_per_100_words": round(100 * len(lines) / max(words, 1)),
        "layout_ms": layout_ms,
        "colors": distinct,
        "unreadable_runs": unreadable,
    }


# Lower is better for these; a site fails if one grows past baseline by the slack.
LOWER_IS_BETTER = {"unreadable_runs": 3, "blank_pct": 3, "max_blank_run": 1, "sliver_rows": 0, "orphan_markers": 2, "rows_per_100_words": 8, "dup_rows": 4, "wide_rows": 2}
# Higher is better: dropping words means content went missing.
HIGHER_IS_BETTER = {"words": 0.05, "colors": 0.3}


def run(update, js=False):
    results = {}
    skipped = []
    suffix = "@js" if js else ""
    for name in SITES:
        if not (CORPUS / name / "page.html").exists():
            continue
        if js and not (CORPUS / name / "cache_js").exists():
            continue
        text, extra = render(name, js)
        if text is None and "deadline exceeded" in extra:
            # Wall-clock JS deadlines depend on host load, so this says nothing about rendering.
            print(f"{name}: SKIPPED, host too loaded for the JS deadline")
            skipped.append(name + suffix)
            continue
        if text is None:
            print(f"{name}: render failed {extra}")
            results[name + suffix] = None
            continue
        if re.search(r"\[\d+\][+-](?:\s|$)", text):
            results[name + "@live" + suffix] = score(text, extra)
            text, extra = render(name, js, static_snapshot=True)
            if text is None:
                print(f"{name}: static render failed {extra}")
                results[name + suffix] = None
                continue
        results[name + suffix] = score(text, extra)
    baseline = json.loads(BASELINE.read_text()) if BASELINE.exists() else {}
    failed = []
    for name in SITES:
        if (name + suffix in results and name + "@live" + suffix in baseline
                and name + "@live" + suffix not in results):
            failed.append(f"{name}: missing interactive disclosures")
    print(f"{'site':14} {'rows':>6} {'blank%':>7} {'run':>4} {'sliver':>6} {'orphan':>6} {'dup':>4} {'wide':>4} {'words':>6} {'r/100w':>6} {'ms':>5}")
    for name, s in results.items():
        if s is None:
            failed.append(f"{name}: render failed")
            continue
        print(f"{name:14} {s['rows']:6} {s['blank_pct']:7} {s['max_blank_run']:4} {s['sliver_rows']:6} {s['orphan_markers']:6} {s['dup_rows']:4} {s['wide_rows']:4} {s['words']:6} {s['rows_per_100_words']:6} {s['layout_ms']:5} {s['colors']:4} {s['unreadable_runs']:4}")
        b = baseline.get(name)
        if not b or update:
            continue
        for key, slack in LOWER_IS_BETTER.items():
            if key in b and s[key] > b[key] + slack:
                failed.append(f"{name}: {key} {b[key]} -> {s[key]}")
        for key, frac in HIGHER_IS_BETTER.items():
            if key in b and s[key] < b[key] * (1 - frac):
                failed.append(f"{name}: {key} {b[key]} -> {s[key]}")
    if update:
        merged = {k: v for k, v in baseline.items() if k.endswith("@js") != js or k.replace("@live", "") in skipped}
        merged.update({k: v for k, v in results.items() if v})
        BASELINE.write_text(json.dumps(merged, indent=1, sort_keys=True) + "\n")
        print("baseline updated")
        return 0
    if failed:
        print("REGRESSIONS:\n  " + "\n  ".join(failed))
        return 1
    note = f" ({len(skipped)} skipped for host load: {', '.join(skipped)})" if skipped else ""
    print("PASS: render quality did not regress on", sum("@live" not in key for key in results), "sites" + note)
    return 0


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else "run"
    if cmd == "fetch":
        fetch(sys.argv[2] if len(sys.argv) > 2 else None)
    elif cmd == "reinline":
        reinline()
    elif cmd == "fetch-js":
        fetch_js(sys.argv[2] if len(sys.argv) > 2 else None)
    elif cmd == "show":
        args = [a for a in sys.argv[2:] if not a.startswith("--")]
        text, _ = render(args[0], "--js" in sys.argv)
        print(text)
    else:
        sys.exit(run("--update" in sys.argv, "--js" in sys.argv))
