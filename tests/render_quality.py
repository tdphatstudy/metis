#!/usr/bin/env python3
"""Layout-quality corpus: fetch real pages once, render them offline, score the result.

Per-site fixes drift: a rule that repairs one site breaks another. This script
renders a fixed corpus of real pages (HTML + stylesheets; with --js also the
scripts they load, run in the engine's QuickJS runtime) with the engine's dump_dom example and measures generic symptoms of a bad terminal layout,
so a change is judged on all sites at once.

  tests/render_quality.py fetch [SITE]         download the corpus (network, once)
  tests/render_quality.py fetch-js [SITE]      also download the scripts and the requests they make
  tests/render_quality.py run [--js] [--update] score it; fail if a site regressed
  tests/render_quality.py matrix REPORT [REFERENCE]    measure three sizes in both modes
  tests/render_quality.py show [--js] SITE     print one site's rendering

--js scores the DOM after the page's own JavaScript ran (baseline keys "SITE@js").

Pages with numbered disclosures are scored twice. The existing reference
measures the readable static fallback. A separate SITE@live or SITE@live@js
reference measures the initial view with interactive disclosures.

The corpus lives outside the repository (METIS_RENDER_CORPUS, default
~/.cache/metis-render-corpus); only the scores in render_quality_baseline.json
are committed.
"""
import json, os, re, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CORPUS = Path(os.environ.get("METIS_RENDER_CORPUS", Path.home() / ".cache/metis-render-corpus"))
BASELINE = Path(__file__).with_name("render_quality_baseline.json")
DUMP = Path(os.environ.get("METIS_DUMP_BINARY", ROOT / "target/release/examples/dump_dom"))
COLUMNS = int(os.environ.get("METIS_RENDER_COLUMNS", "120"))
ROWS = int(os.environ.get("METIS_RENDER_ROWS", "24"))
VIEWPORTS = [(80, 24), (120, 36), (200, 50)]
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


def capture(operation, only=None):
    """Network collection is opt-in. The Rust broker admits only anonymous
    public HTTPS GETs and delegates discovery, scripts and CSS to a worker."""
    if only and only not in SITES:
        raise ValueError(f"Unknown corpus site {only!r}")
    for name, url in SITES.items():
        if only and name != only:
            continue
        site = CORPUS / name
        saved = (site / "page.html").exists()
        if operation == "fetch" and saved:
            continue
        if operation != "fetch" and not saved:
            continue
        if operation == "fetch-js" and (site / "cache_js").exists():
            continue
        subprocess.run([str(DUMP), "--capture", operation, url, str(site)], check=True, timeout=300)


def render(name, js=False, static_snapshot=False, viewport=None, output_dir=None):
    columns, rows = viewport or (COLUMNS, ROWS)
    site = CORPUS / name
    url = (site / "url.txt").read_text()
    out = site / ("out_js" if js else "out")
    if output_dir is not None:
        out = output_dir / out.name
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
            [str(DUMP), str(source), url, str(cache), str(out), str(columns),
             "raw" if static_snapshot else "-", str(JS_TICKS if js else 1), str(rows)],
            capture_output=True, text=True, timeout=240 if js else 120,
        )
        # The JS wall deadline depends on machine load; a loaded host is not a rendering change.
        if not js or "deadline exceeded" not in r.stdout + r.stderr:
            break
    txt = Path(f"{out}.txt")
    if r.returncode or not txt.exists():
        return None, r.stderr[-300:]
    layout = re.search(r"layout: (\d+) ms", r.stdout + r.stderr)
    col = re.search(r"colors: (\d+) distinct, (\d+) coloured runs, (\d+) unreadable runs", r.stdout + r.stderr)
    if not layout or not col:
        return None, "missing layout or colour metrics"
    return txt.read_text(), (int(layout.group(1)), tuple(map(int, col.groups())))


def score(text, timing, columns=None):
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
    wide = sum(1 for l in lines if len(l) > (columns or COLUMNS) + 40)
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


def measure(js, viewport=None, output_dir=None):
    columns, _ = viewport or (COLUMNS, ROWS)
    results = {}
    suffix = "@js" if js else ""
    for name in SITES:
        if not (CORPUS / name / "page.html").exists():
            continue
        if js and not (CORPUS / name / "cache_js").exists():
            continue
        try:
            text, extra = render(name, js, viewport=viewport, output_dir=output_dir)
        except (OSError, ValueError, subprocess.TimeoutExpired) as error:
            text, extra = None, str(error)
        if text is None:
            print(f"{name}: render failed {extra}")
            results[name + suffix] = None
            continue
        if re.search(r"\[\d+\][+-](?:\s|$)", text):
            results[name + "@live" + suffix] = score(text, extra, columns)
            try:
                text, extra = render(name, js, static_snapshot=True, viewport=viewport, output_dir=output_dir)
            except (OSError, ValueError, subprocess.TimeoutExpired) as error:
                text, extra = None, str(error)
            if text is None:
                print(f"{name}: static render failed {extra}")
                results[name + suffix] = None
                continue
        results[name + suffix] = score(text, extra, columns)
    return results


def regressions(name, s, b):
    failed = []
    for key, slack in LOWER_IS_BETTER.items():
        if key in b and s[key] > b[key] + slack:
            failed.append(f"{name}: {key} {b[key]} -> {s[key]}")
    for key, frac in HIGHER_IS_BETTER.items():
        if key in b and s[key] < b[key] * (1 - frac):
            failed.append(f"{name}: {key} {b[key]} -> {s[key]}")
    return failed


def matrix(report, reference=None):
    """Never compare compact or tall layouts with the 120x24 reference."""
    if report.resolve() == BASELINE.resolve() or (reference and report.resolve() == reference.resolve()):
        raise ValueError("A matrix report must be separate from its reference")
    required = {k for k in json.loads(BASELINE.read_text()) if "@live" not in k}
    if not required or not any(k.endswith("@js") for k in required):
        raise ValueError("Both corpus modes are required")
    before = json.loads(reference.read_text()) if reference else {}
    scores, failed = {}, []
    for viewport in VIEWPORTS:
        label = "%dx%d" % viewport
        previous = before.get(label, {})
        # Keep each page and its disclosure snapshot together, without
        # overwriting the regular corpus render or reusing stale files.
        with tempfile.TemporaryDirectory(prefix="metis-matrix-") as directory:
            results = {}
            for js in (False, True):
                values = measure(js, viewport, Path(directory))
                results.update(values)
                sites = sum("@live" not in name for name in values)
                print(f"{label} {'JS' if js else 'HTML'} {sites} sites", flush=True)
        scores[label] = results
        for name in sorted((required | previous.keys()) - results.keys()):
            failed.append(f"{label} {name}: missing render")
        if reference:
            for name in sorted(required - previous.keys()):
                failed.append(f"{label} {name}: missing reference")
        for name, metrics in results.items():
            if not metrics:
                failed.append(f"{label} {name}: render failed")
            elif name in previous:
                old = previous[name]
                if not old or not (LOWER_IS_BETTER.keys() | HIGHER_IS_BETTER.keys()) <= old.keys():
                    failed.append(f"{label} {name}: incomplete reference")
                else:
                    failed.extend(regressions(f"{label} {name}", metrics, old))
    report.write_text(json.dumps(scores, sort_keys=True, indent=1) + "\n")
    if failed:
        print("FAILED:\n  " + "\n  ".join(failed))
        return 1
    print("PASS: " + ("no layout regression at matching sizes" if reference else "matrix collected"))
    return 0


def run(update, js=False):
    baseline = json.loads(BASELINE.read_text()) if BASELINE.exists() else {}
    required = {k for k in baseline if k.endswith("@js") == js}
    if not required and not update:
        print("No reference scores for this mode")
        return 1
    if (COLUMNS, ROWS) != (120, 24):
        print("Use matrix for sizes other than the 120x24 reference")
        return 1
    failed = []
    results = measure(js)
    missing = required.difference(results)
    if missing:
        failed.append("missing required renders: " + ", ".join(sorted(missing)))
    if not results:
        failed.append("empty corpus")
    print(f"{'site':14} {'rows':>6} {'blank%':>7} {'run':>4} {'sliver':>6} {'orphan':>6} {'dup':>4} {'wide':>4} {'words':>6} {'r/100w':>6} {'ms':>5}")
    for name, s in results.items():
        if s is None:
            failed.append(f"{name}: render failed")
            continue
        print(f"{name:14} {s['rows']:6} {s['blank_pct']:7} {s['max_blank_run']:4} {s['sliver_rows']:6} {s['orphan_markers']:6} {s['dup_rows']:4} {s['wide_rows']:4} {s['words']:6} {s['rows_per_100_words']:6} {s['layout_ms']:5} {s['colors']:4} {s['unreadable_runs']:4}")
        b = baseline.get(name)
        if not b or update:
            continue
        failed.extend(regressions(name, s, b))
    if failed:
        print("FAILED:\n  " + "\n  ".join(failed))
        return 1
    if update:
        merged = {**baseline, **results}
        with tempfile.NamedTemporaryFile(mode="w", dir=BASELINE.parent, delete=False) as tmp:
            tmp.write(json.dumps(merged, indent=1, sort_keys=True) + "\n")
        Path(tmp.name).replace(BASELINE)
        print("baseline updated")
        return 0
    print("PASS: render quality did not regress on", sum("@live" not in key for key in results), "sites")
    return 0


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else "run"
    if cmd in ("fetch", "fetch-js", "reinline"):
        capture(cmd, sys.argv[2] if len(sys.argv) > 2 else None)
    elif cmd == "matrix" and len(sys.argv) in (3, 4):
        sys.exit(matrix(*map(Path, sys.argv[2:])))
    elif cmd == "show":
        args = [a for a in sys.argv[2:] if not a.startswith("--")]
        text, diagnostics = render(args[0], "--js" in sys.argv)
        if text is None:
            raise SystemExit(diagnostics)
        print(text)
    elif cmd == "run" and all(flag in ("--update", "--js") for flag in sys.argv[2:]):
        sys.exit(run("--update" in sys.argv, "--js" in sys.argv))
    else:
        raise SystemExit("usage: render_quality.py run [--js] [--update] | matrix REPORT [REFERENCE] | fetch [name] | fetch-js [name] | reinline | show [--js] name")
