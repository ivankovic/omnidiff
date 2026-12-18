#!/usr/bin/env python3
# This file is part of the OmniDiff code diffing tool.
#
# Copyright (C) 2026 Marko Ivankovic
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published
# by the Free Software Foundation, version 3 of the License.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program. If not, see <https://www.gnu.org/licenses/>.

"""
The ground-truth dataset and its invariants, week by week, read from the repository's own
history.

Two steps, kept apart because the first walks the history:

* `--measure` appends the weeks not yet in `data/quality/fixture_history_weekly.csv`, one row
  per ISO week (the week's last commit on `--ref`, HEAD by default): how many fixture stubs
  the dataset holds, split into mapping-only and mapping+painting, how many were added and how
  many existing ones changed that week, how many invariants `invariants.rs` defines, how many
  were added/changed/removed, and how many fixtures carry known invariant violations. The CSV
  is append-only: a week already present is never recomputed, so re-running as history grows
  costs only the new weeks.
* Without the flag, the CSV is turned into `plots/fixture_history_dataset.{pdf,png}`,
  `plots/fixture_history_changes.{pdf,png}` and `plots/fixture_history_invariants.{pdf,png}`.

The dataset is the human ground-truth fixtures under `src/test/data/diffs/`, keyed by fixture
directory name (not path: the fixtures moved between layouts, and a move is not an add). A
fixture is mapping+painting when its `human_mapping.json` carries `text_mappings`, mapping-only
otherwise - the painting ground truth lives in that key, and the per-fixture test stubs under
`src/test/fixtures/` only exist since 2026-09-03, so classifying by the stubs would miss the
dataset's first month. A fixture "violates invariants" when its stub (when it has one) calls
`assert_ground_truth_invariants_with_known_violations`. A fixture counts as changed in a week when
its `human_mapping.json` or its stub blob differs from the previous week's. An invariant's
identity is its number in the `invariants.rs` module doc; it counts as changed in a week when
its doc entry or its function body differs from the previous week's.

Usage (from research/):  uv run ./analysis/fixture_history_weekly.py [--measure] [--ref REV]
"""

import argparse
import csv
import datetime
import hashlib
import re
import subprocess
from pathlib import Path

from _common import GRIDLINE, INK_MUTED, INK_PRIMARY, INK_SECONDARY, REPO_ROOT, SURFACE, read_rows

CSV_REL = Path("data/quality/fixture_history_weekly.csv")
INVARIANTS_REL = "src/test/helper/human_mapping/invariants.rs"
DATA_DIFFS_REL = "src/test/data/diffs"
STUBS_REL = "src/test/fixtures"

COLUMNS = [
    "week",
    "week_start",
    "commit",
    "fixtures_total",
    "mapping_only",
    "mapping_and_painting",
    "added",
    "changed",
    "invariants_total",
    "invariants_added",
    "invariants_changed",
    "invariants_removed",
    "fixtures_with_known_violations",
]

ENTRY_RE = re.compile(r"^//! (\d+)\. ")
LINK_RE = re.compile(r"\[`([A-Za-z0-9_]+)`\]")


def git(*args: str, input_bytes: bytes | None = None) -> bytes:
    """One git call against the repository root, stdout as bytes."""
    return subprocess.run(
        ["git", "-C", str(REPO_ROOT), *args],
        input=input_bytes,
        capture_output=True,
        check=True,
    ).stdout


def weeks_from_log(log_output: str) -> list[dict]:
    """`git log --format=%H%x00%cI` output -> one entry per ISO week, the week's last commit.

    The log is newest-first, so the first commit seen for a week is the week's last. Each entry
    carries `key` (ISO year-week), `week_start` (the Monday) and `commit`.
    """
    by_week: dict[tuple[int, int], dict] = {}
    for line in log_output.splitlines():
        commit, _, iso = line.partition("\x00")
        when = datetime.datetime.fromisoformat(iso)
        cal = when.date().isocalendar()
        key = (cal.year, cal.week)
        if key not in by_week:
            by_week[key] = {
                "key": key,
                "week": f"{cal.year}-W{cal.week:02d}",
                "week_start": (
                    when.date() - datetime.timedelta(days=when.date().weekday())
                ).isoformat(),
                "commit": commit,
            }
    return [by_week[key] for key in sorted(by_week)]


def fixture_jsons(commit: str) -> dict[str, tuple[str, str]]:
    """`{fixture name: (human_mapping.json path, blob hash)}` at `commit`, keyed by the fixture's
    directory name so a layout move (`diffs/<name>` to `diffs/<dataset>/<name>`) is not an add."""
    out = git("ls-tree", "-r", "--format=%(objectname) %(path)", commit, "--", DATA_DIFFS_REL)
    fixtures = {}
    for line in out.decode().splitlines():
        blob, _, path = line.partition(" ")
        if path.endswith("/human_mapping.json"):
            fixtures[path.rsplit("/", 2)[-2]] = (path, blob)
    return fixtures


def stub_path(json_path: str, name: str) -> str | None:
    """The test stub for the fixture whose ground truth is `json_path`, or None before the
    per-fixture stubs existed (the pre-split layout `diffs/<name>/...` has no dataset part)."""
    parts = json_path.split("/")
    if len(parts) == 7:  # src/test/data/diffs/<dataset>/<name>/human_mapping.json
        return f"{STUBS_REL}/{parts[4]}/{name.replace('-', '_')}.rs"
    return None


def stub_blobs(commit: str) -> dict[str, str]:
    """`{stub path: blob hash}` for every fixture stub at `commit`."""
    out = git("ls-tree", "-r", "--format=%(objectname) %(path)", commit, "--", STUBS_REL)
    return {
        path: blob
        for line in out.decode().splitlines()
        if line.endswith(".rs")
        for blob, _, path in [line.partition(" ")]
    }


def fixture_name_of_json(path: str) -> str:
    """The fixture a `human_mapping.json` path belongs to: its parent directory's name."""
    return path.rsplit("/", 2)[-2]


def fixture_name_of_stub(path: str) -> str:
    """The fixture a stub path belongs to: its file name, underscores back to hyphens."""
    return path.rsplit("/", 1)[-1][:-3].replace("_", "-")


def blob_marks(hashes: list[str], cache: dict[str, tuple[bool, bool]]) -> None:
    """Fill `cache` for every hash in `hashes` not yet there: `{blob: (carries text_mappings,
    carries with_known_violations)}`, read in one `git cat-file --batch` call. Blobs are
    content-addressed, so one read classifies that version of a file for every week that
    references it - the whole history costs a read per distinct blob, not per week."""
    new = [h for h in hashes if h not in cache]
    if not new:
        return
    out = git("cat-file", "--batch", input_bytes="\n".join(new).encode() + b"\n")
    pos = 0
    while pos < len(out):
        header_end = out.index(b"\n", pos)
        header = out[pos:header_end].decode()
        if header.endswith(" missing"):
            pos = header_end + 1
            continue
        blob, _, rest = header.partition(" ")
        size = int(rest.rsplit(" ", 1)[-1])
        content = out[header_end + 1 : header_end + 1 + size]
        cache[blob] = (b'"text_mappings"' in content, b"with_known_violations" in content)
        pos = header_end + 1 + size + 1


def fn_body(text: str, name: str) -> str:
    """The body of `fn name` in `text`, brace-matched from its signature's first `{`."""
    start = text.index(f"fn {name}")
    depth = 0
    for i, ch in enumerate(text[start:], start):
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                return text[start : i + 1]
    raise ValueError(f"unbalanced braces in fn {name}")


def parse_invariants(text: str) -> dict[int, str]:
    """`{invariant number: hash}` from `invariants.rs`: each numbered `//!` doc entry plus the
    body of the function it links to, so a week counts an invariant as changed when either its
    wording or its check moved."""
    entries: dict[int, list[str]] = {}
    current: int | None = None
    for line in text.splitlines():
        match = ENTRY_RE.match(line)
        if match:
            current = int(match.group(1))
            entries[current] = [line]
        elif current is not None and line.startswith("//!"):
            entries[current].append(line)
        elif not line.startswith("//!"):
            current = None
    hashes = {}
    for number, lines in entries.items():
        link = LINK_RE.search("\n".join(lines))
        body = fn_body(text, link.group(1)) if link else ""
        hashes[number] = hashlib.sha1(("\n".join(lines) + "\n" + body).encode()).hexdigest()
    return hashes


def snapshot(commit: str, cache: dict[str, tuple[bool, bool]]) -> dict:
    """Everything one week's row derives from, at `commit`: per-fixture classification and a
    change-detection hash (ground-truth JSON blob plus stub blob, so a stub-only edit counts),
    plus the invariant hashes. Classification reads each distinct blob once per run via
    `cache`, so a week costs index walks plus reads of only the blobs first seen that week."""
    jsons = fixture_jsons(commit)
    stubs = stub_blobs(commit)
    stub_of = {}
    for name, (path, blob) in jsons.items():
        sp = stub_path(path, name)
        stub_of[name] = stubs.get(sp) if sp else None
    blob_marks([blob for _, blob in jsons.values()] + [b for b in stub_of.values() if b], cache)
    fixtures = {}
    hashes = {}
    for name, (path, blob) in jsons.items():
        stub_blob = stub_of[name]
        fixtures[name] = {
            "painting": cache[blob][0],
            "known_violations": cache[stub_blob][1] if stub_blob else False,
        }
        hashes[name] = hashlib.sha1((blob + (stub_blob or "")).encode()).hexdigest()
    try:
        invariants_text = git("show", f"{commit}:{INVARIANTS_REL}").decode()
    except subprocess.CalledProcessError:
        invariants_text = ""
    return {
        "fixtures": fixtures,
        "fixture_hashes": hashes,
        "invariants": parse_invariants(invariants_text),
    }


def diff_snapshots(prev: dict | None, cur: dict) -> dict[str, int]:
    """The per-week deltas between two snapshots: added/changed fixtures and invariant
    additions, changes and removals. With no previous week everything is an addition."""
    prev_fixtures = prev["fixtures"] if prev else {}
    prev_hashes = prev["fixture_hashes"] if prev else {}
    added = sum(1 for name in cur["fixtures"] if name not in prev_fixtures)
    changed = sum(
        1
        for name in cur["fixtures"]
        if name in prev_fixtures and cur["fixture_hashes"][name] != prev_hashes[name]
    )
    prev_inv = prev["invariants"] if prev else {}
    cur_inv = cur["invariants"]
    return {
        "added": added,
        "changed": changed,
        "invariants_added": sum(1 for n in cur_inv if n not in prev_inv),
        "invariants_removed": sum(1 for n in prev_inv if n not in cur_inv),
        "invariants_changed": sum(
            1 for n, h in cur_inv.items() if n in prev_inv and prev_inv[n] != h
        ),
    }


def week_row(week: dict, snap: dict, prev: dict | None) -> dict:
    """One CSV row for `week`, from its snapshot and the previous week's."""
    fixtures = snap["fixtures"]
    deltas = diff_snapshots(prev, snap)
    return {
        "week": week["week"],
        "week_start": week["week_start"],
        "commit": week["commit"],
        "fixtures_total": len(fixtures),
        "mapping_only": sum(1 for f in fixtures.values() if not f["painting"]),
        "mapping_and_painting": sum(1 for f in fixtures.values() if f["painting"]),
        "fixtures_with_known_violations": sum(
            1 for f in fixtures.values() if f["known_violations"]
        ),
        "invariants_total": len(snap["invariants"]),
        **deltas,
    }


def append_new_weeks(csv_path: Path, ref: str) -> list[str]:
    """Append rows for every week of `ref`'s history missing from `csv_path`; returns the weeks
    written. Weeks already present are left untouched - the history they summarize is
    immutable, so their rows cannot go stale."""
    log = git("log", "--format=%H%x00%cI", ref).decode()
    weeks = weeks_from_log(log)
    existing: dict[str, dict] = {}
    if csv_path.exists():
        existing = {row["week"]: row for row in read_rows(csv_path)}
    missing = {w["week"] for w in weeks if w["week"] not in existing}
    if not missing:
        return []
    start = max(0, next(i for i, w in enumerate(weeks) if w["week"] in missing) - 1)
    prev = None
    new_rows = []
    cache: dict[str, tuple[bool, bool]] = {}
    for week in weeks[start:]:
        snap = snapshot(week["commit"], cache)
        if week["week"] in missing:
            new_rows.append(week_row(week, snap, prev))
        prev = snap
    csv_path.parent.mkdir(parents=True, exist_ok=True)
    write_header = not csv_path.exists()
    with open(csv_path, "a", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=COLUMNS, lineterminator="\n")
        if write_header:
            writer.writeheader()
        writer.writerows(new_rows)
    return [row["week"] for row in new_rows]


def style_axis(ax, ylabel: str) -> None:
    ax.set_facecolor(SURFACE)
    ax.grid(axis="y", color=GRIDLINE, zorder=0)
    for spine in ("top", "right"):
        ax.spines[spine].set_visible(False)
    for spine in ("left", "bottom"):
        ax.spines[spine].set_color(INK_MUTED)
    ax.tick_params(colors=INK_SECONDARY, labelsize=7.5)
    ax.set_ylabel(ylabel, fontsize=8, color=INK_SECONDARY)


def save(fig, out: Path) -> None:
    out.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(out.with_suffix(".pdf"), bbox_inches="tight", facecolor=SURFACE)
    fig.savefig(out.with_suffix(".png"), dpi=170, bbox_inches="tight", facecolor=SURFACE)


def week_ticks(ax, labels: list[str]) -> None:
    """Show every fourth week label, rotated, on a categorical axis."""
    ax.set_xticks(range(0, len(labels), 4))
    ax.set_xticklabels(labels[::4], rotation=45, ha="right")


def plot(rows: list[dict], plots_dir: Path) -> None:
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.dates as mdates
    import matplotlib.pyplot as plt

    weeks = [r["week_start"] for r in rows]
    labels = [r["week"] for r in rows]
    xs = [datetime.date.fromisoformat(w) for w in weeks]
    total = [int(r["fixtures_total"]) for r in rows]
    mapping_only = [int(r["mapping_only"]) for r in rows]
    both = [int(r["mapping_and_painting"]) for r in rows]
    added = [int(r["added"]) for r in rows]
    changed = [int(r["changed"]) for r in rows]
    inv_total = [int(r["invariants_total"]) for r in rows]
    inv_changed = [int(r["invariants_changed"]) for r in rows]
    violations = [int(r["fixtures_with_known_violations"]) for r in rows]

    fig, ax = plt.subplots(figsize=(3.6, 2.5))
    fig.patch.set_facecolor(SURFACE)
    for ys, color, style, label in [
        (both, "#2a78d6", "-", "Mapping + painting"),
        (mapping_only, "#b85c1e", "--", "Mapping only"),
        (total, INK_MUTED, ":", "All fixtures"),
    ]:
        ax.step(xs, ys, where="post", color=color, linestyle=style, linewidth=2, label=label)
    style_axis(ax, "Fixtures in the dataset")
    ax.xaxis.set_major_locator(mdates.MonthLocator(interval=2))
    ax.xaxis.set_major_formatter(mdates.DateFormatter("%b"))
    ax.set_xlabel(str(xs[-1].year), fontsize=8, color=INK_SECONDARY)
    ax.set_ylim(0, None)
    ax.legend(fontsize=7, frameon=False, loc="upper left", labelcolor=INK_SECONDARY)
    save(fig, plots_dir / "fixture_history_dataset")
    plt.close(fig)

    fig, ax = plt.subplots(figsize=(3.6, 2.5))
    fig.patch.set_facecolor(SURFACE)
    ax.bar(labels, added, color="#2a78d6", width=0.7, label="Added", zorder=2)
    ax.plot(
        labels, changed, color="#b85c1e", linewidth=2, marker="o", markersize=3, label="Changed"
    )
    style_axis(ax, "Fixtures per week")
    week_ticks(ax, labels)
    ax.set_ylim(0, None)
    ax.legend(fontsize=7, frameon=False, loc="upper left", labelcolor=INK_SECONDARY)
    save(fig, plots_dir / "fixture_history_changes")
    plt.close(fig)

    fig, (ax_top, ax_bottom) = plt.subplots(2, 1, figsize=(3.6, 4.2), sharex=True)
    fig.patch.set_facecolor(SURFACE)
    ax_top.bar(labels, inv_changed, color="#b85c1e", width=0.7, label="Changed", zorder=2)
    ax_top.step(
        labels, inv_total, where="post", color="#2a78d6", linewidth=2, label="Total invariants"
    )
    style_axis(ax_top, "Invariants")
    ax_top.set_ylim(0, None)
    ax_top.legend(fontsize=7, frameon=False, loc="upper left", labelcolor=INK_SECONDARY)
    ax_bottom.step(
        labels, violations, where="post", color=INK_PRIMARY, linewidth=2, label="Fixtures"
    )
    style_axis(ax_bottom, "Known violations")
    ax_bottom.set_xlabel("ISO week", fontsize=8, color=INK_SECONDARY)
    week_ticks(ax_bottom, labels)
    ax_bottom.set_ylim(0, None)
    save(fig, plots_dir / "fixture_history_invariants")
    plt.close(fig)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--measure", action="store_true", help="append missing weeks to the CSV")
    parser.add_argument(
        "--ref", default="HEAD", help="revision whose history is walked (default HEAD)"
    )
    args = parser.parse_args()
    csv_path = REPO_ROOT / "research" / CSV_REL
    if args.measure:
        written = append_new_weeks(csv_path, args.ref)
        print(
            f"appended {len(written)} week(s) to {CSV_REL}: {', '.join(written) if written else 'none'}"
        )
    else:
        plot(read_rows(csv_path), REPO_ROOT / "research" / "plots")
        print(
            f"wrote plots/fixture_history_{{dataset,changes,invariants}}.{{pdf,png}} from {CSV_REL}"
        )


if __name__ == "__main__":
    main()
