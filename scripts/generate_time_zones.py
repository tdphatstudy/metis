#!/usr/bin/env python3
"""Regenerate the offline IANA time zone tables from a compiled tzdb tree.

Only run when updating the checked-in data. The build and worker never depend
on the host's time zone database. Requires Python 3.9+ and tzcode's zdump.
"""

import argparse
from datetime import datetime, timezone
import json
import locale
import os
from pathlib import Path
import subprocess
from zoneinfo import ZoneInfo

OUTPUT = Path(__file__).resolve().parents[1] / "crates/metis-engine/src/runtime/vendor/time_zones.json"
START, STOP, STEP = 1900, 2100, 10


def clock(year):
    return int(datetime(year, 1, 1, tzinfo=timezone.utc).timestamp())


def record(zone, timestamp):
    date = datetime.fromtimestamp(timestamp, timezone.utc).astimezone(zone)
    return (int(date.utcoffset().total_seconds()), date.tzname())


def transitions(root, name, zone):
    # -V prints adjacent UTC instants before and after each change. Cross-check
    # the offsets against Python's independent reader of the same TZif file.
    output = subprocess.check_output(
        ["zdump", "-V", "-c", f"{START},{STOP}", name],
        text=True,
        env={**os.environ, "LC_ALL": "C", "TZDIR": str(root)},
    )
    rows = output.splitlines()
    if len(rows) % 2:
        raise ValueError(f"{name} has an incomplete zdump pair")
    for row in rows[1::2]:
        utc, info = row[len(name):].strip().split(" UT = ")
        timestamp = int(datetime.strptime(utc, "%a %b %d %H:%M:%S %Y")
                        .replace(tzinfo=timezone.utc).timestamp())
        value = record(zone, timestamp)
        if int(info.split("gmtoff=")[1]) != value[0]:
            raise ValueError(f"{name} offset mismatch at {utc}")
        yield timestamp, value


def generate(root):
    source = (root / "tzdata.zi").read_text().splitlines()
    version = source[0].split()[-1]
    zones, aliases = [], {}
    for line in source:
        if line.startswith("Z "):
            zones.append(line.split()[1])
        if line.startswith("L "):
            _, target, name = line.split()
            aliases[name] = target
    if not zones or not set(aliases.values()) <= set(zones):
        raise ValueError("Expected tzdata.zi with direct zone aliases")
    entries, decades, names = {}, {}, {}

    def index(value):
        return entries.setdefault(value, len(entries))

    # Intern shared decades. Most regions share long runs of identical
    # transitions, even when they have distinct historical time zones.
    for name in sorted(zones):
        with (root / name).open("rb") as stream:
            zone = ZoneInfo.from_file(stream, key=name)
        changes = list(transitions(root, name, zone))
        series = []
        for year in range(START, STOP, STEP):
            start, end = clock(year), clock(year + STEP)
            block = [index(record(zone, start))]
            for at, value in changes:
                if start < at < end:
                    block.extend([at, index(value)])
            series.append(decades.setdefault(tuple(block), len(decades)))
        names[name] = series

    def compact(item):
        return json.dumps(item, separators=(",", ":"))

    def array(items):
        return "[\n" + ",\n".join(map(compact, items)) + "\n]"

    return (
        '{"tzdb":' + compact(version) + ',"start":' + str(START) +
        ',"end":' + str(STOP) + ',"step":' + str(STEP) +
        ',"records":' + array(entries) +
        ',"blocks":' + array(decades) +
        ',"names":{\n' + ",\n".join(compact(k) + ":" + compact(v) for k, v in names.items()) +
        '\n},"aliases":{\n' + ",\n".join(compact(k) + ":" + compact(v) for k, v in sorted(aliases.items())) +
        '\n}}\n'
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--zoneinfo", type=Path, default=Path("/usr/share/zoneinfo"))
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    locale.setlocale(locale.LC_TIME, "C")
    result = generate(args.zoneinfo.resolve())
    if args.check:
        if OUTPUT.read_text() != result:
            raise SystemExit("Time zone tables differ. Check the tzdb version before updating.")
    else:
        OUTPUT.write_text(result)


if __name__ == "__main__":
    main()
