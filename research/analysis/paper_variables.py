#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
#  This file is part of the OmniDiff code diffing tool.
#
#  Copyright (C) 2026 Marko Ivankovic
#
#  This program is free software: you can redistribute it and/or modify
#  it under the terms of the GNU Affero General Public License as published
#  by the Free Software Foundation, version 3 of the License.
#
#  This program is distributed in the hope that it will be useful,
#  but WITHOUT ANY WARRANTY; without even the implied warranty of
#  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
#  GNU Affero General Public License for more details.
#
#  You should have received a copy of the GNU Affero General Public License
#  along with this program.  If not, see <https://www.gnu.org/licenses/>.
"""
Assembles *every* number in research/papers/introductory-paper into one generated LaTeX macro
file, `plots/variables.tex`, which that paper's `main.tex` `\\input`s exactly once. No number in
the paper's prose, tables, or abstract is a bare literal; each is a `\\newcommand` written here.

Why one file rather than several: a number that appears in both a table and the prose discussing
it (the line-level mismatch rates appear in both, as do the fixture count and node accuracy) used
to be typed twice, so refreshing the data could update one and miss the other. A single macro used
in both places cannot drift.

Two populations of numbers, deliberately kept visibly distinct in the output:

* GENERATED - read back from an on-disk artifact produced by a measurement run. Refreshing these
  is "re-run the producer, re-run this script." Four blocks:

  - the empirical study (repository/file/language counts, size percentiles, bytes-AST
    correlation), which `file_stats.py::write_paper_variables` writes to
    `variables_empirical.tex` from `stats.sqlite`;
  - RQ1 (whole-tree APTED against a 1-second budget), which `apted_only_report.py::
    write_paper_fragment` writes to `variables_rq1.tex` from `data/rq1/`;
  - the tool comparison (per-tool line-level agreement, wall-clock percentiles), which
    `benchmark_other_report.py::write_paper_fragment` writes to `variables_comparison.tex` from
    `data/comparison/`. Generated rather than authored because at ~30 numbers it is the group a
    data refresh touches every single time;
  - RQ3 (how often the ground truth itself admits no unique mapping), which
    `ambiguity_report.py::write_paper_fragment` writes to `variables_ambiguity.tex` from the
    human-authored mapping files themselves;
  - what reaches the reader (the visible share of an AST, and how often the painted text ground
    truth records two correct renderings of one change), which
    `rendering_report.py::write_paper_fragment` writes to `variables_rendering.tex` from those same
    mapping files and from `data/quality/optimal_solutions_benchmark.csv`.

* AUTHORED - a number with no saved producer to read back from, each block below carrying a
  comment naming the command that produced it. These are transcribed, and transcription is exactly
  the failure mode this whole mechanism exists to prevent (see `write_paper_variables`'s own doc
  comment for the slide-deck story). They live here, in one version-controlled place with their
  provenance attached, rather than scattered through `main.tex` with none - a real improvement,
  but not the same guarantee the generated blocks have. What remains authored is the corpus/
  node-accuracy totals, the ablation deltas and the design targets; the first two are each one
  command away from their artifact, recorded per block.

Every macro is emitted on every run, whether or not its source was available. A missing source
emits a loud `\\textbf{??}` placeholder rather than omitting the macro: `main.tex` builds under
`-interaction=nonstopmode`, where an *undefined* macro does not fail the build - it yields a PDF
with the number silently missing, which is strictly worse than the literal it replaced.

Usage (from research/):  uv run ./analysis/paper_variables.py
"""

import collections
import csv
import glob
import json
import os
import re
import statistics
import sys

from _common import PAPER_DATASETS, fixture_datasets, in_paper_scope, latex_number

PLACEHOLDER = r"\textbf{??}"


# ---------------------------------------------------------------------------------------------
# AUTHORED values: no saved producer to read these back from. Each block names the command that
# produced it, so a refresh is a known operation rather than an archaeology exercise.
# ---------------------------------------------------------------------------------------------

# The per-language draw size the corpus was sampled at. Authored because it is a decision, not a
# measurement - `sampling_provenance` reports how many languages had to be drawn again beyond it.
SAMPLE_PER_LANGUAGE = 10

# The stratified draw's target, which `sample_test_diffs --count` tracks per (language, size
# bucket) rather than per language - see that binary's `CapacityKey`. A separate decision from
# SAMPLE_PER_LANGUAGE that currently happens to carry the same value: keep the two apart so that
# changing one cannot silently rewrite the other's sentence in the paper.
STRATIFIED_PER_CELL = 10

# Ground-truth corpus size and AST-node accuracy.
# source: cargo run --release --features test-fixtures --bin benchmark_optimal_solutions -- --csv
#         (research/data/quality/optimal_solutions_benchmark.csv), totalled over solved fixtures.
# Measured 2026-11-10, over `_common.PAPER_DATASETS` - the `small`, `full`, `stratified` and
# `defects4j` fixtures. The corpus directory also holds 63 `handmade` fixtures, hand-written
# minimal examples of one change pattern each; the product benchmark scores them and this paper
# does not, because no rate over cases written to exercise the matcher estimates anything about
# real changes.
#
# `defects4j` contributes 444 solved Java compilation units (440 at the 2026-10-22 refresh, 335 at
# 2026-10-17, 274 at 2026-09-26, 113 at 2026-09-16), far longer than the corpus median, which is
# why it carries so much of NodesTotal. Only solved fixtures count - the other 552 Defects4J
# directories carry no human_mapping.json and are invisible here.
#
# In scope: 1699 fixture directories carrying a human_mapping.json (220 small, 244 full, 791
# stratified, 444 defects4j); the 12 new ones are the SQL fixtures of 2026-11-09.
# `rust-completely-unrelated-main-files`, which is deliberately ground-truth-free (a
# pathological-latency case, not an accuracy case, reporting `human_unsolved` in the CSV), is a
# `handmade` fixture and so is out of scope here rather than being an in-scope exception.
#
# NumFixtures is the ground-truth-bearing count, 1699, which is the denominator of the node
# accuracy below. The per-tool rows are not over it: the 2026-10-17, 2026-10-22, 2026-11-07 and
# 2026-11-10 refreshes did not re-run the tool comparison, which stays at the 1217 fixtures of 2026-09-26
# (\UnixDiffFixtures; footnote fn:in-progress in main.tex says so). The ablation study is older and names its own
# corpus state.
#
# Refreshed together, from one corpus state, on 2026-11-10. These four move as a set and must be
# refreshed as a set: re-run the benchmark with --csv, re-run `analyze_human_mappings --csv` so the
# scope artifact agrees with it, then recompute here. Order matters in one direction: human_mapping_analysis.csv carries a
# `current_mismatches` column read back from optimal_solutions_benchmark.csv, so the benchmark runs
# first. The check at the bottom of this file compares NumFixtures against the corpus on disk
# precisely because the previous values silently outlived the corpus they described.
CORPUS = {
    "NumFixtures": 1705,
    "NodesMatched": 18_727_278,
    "NodesTotal": 18_734_940,
    # Distinct languages across the fixture corpus, from `analyze_human_mappings`' own "By
    # language" census restricted to these fixtures (26 as of 2026-11-25, Vue the newest; `defects4j` is Java only, and the excluded handmade
    # fixtures cover no language the sampled ones lack).
    # Not the same number as the empirical study's \NumLanguages, which counts languages in the
    # 100-repository measure-file-stats corpus.
    "NumFixtureLanguages": 26,
}

# Same corpus, same run, counting only nodes that carry text of their own and therefore reach the
# screen when the diff is rendered (`omnidiff::diff::nodes::is_structurally_visible`). Reported
# alongside the all-node figure because the all-node denominator includes every ancestor of every
# change up to the root, so it partly measures how deep a grammar's tree is.
CORPUS_VISIBLE = {
    "VisibleNodesMatched": 12_656_138,
    "VisibleNodesTotal": 12_661_223,
}

# Leave-one-out ablation deltas, in mismatches, against an all-enabled baseline. A positive number
# means disabling the pass HURT accuracy, i.e. the pass earns its place.
# source: `make ablation-study` from research/ (measure/ablation_study.sh), which writes one CSV
#         per run to research/data/ablation/. The script prints the node-granularity table; both
#         granularities below are totalled from those CSVs' `mismatches` and `visible_mismatches`
#         columns, so these are recomputable from artifacts.
#
# Measured 2026-08-20 against the 468-fixture ground-truth corpus.
#
# The visible-node column is the newer, stricter reading: it counts only nodes that carry text of
# their own and therefore reach the screen. Two passes that measurably help at full node
# granularity move it by exactly zero, i.e. everything they fix is structural interior nodes a
# reader never sees.
ABLATION = {
    "AblationMovedSubtrees": "+2{,}266",
    "AblationBottomUpPropagation": "+318",
    "AblationMutualAncestors": "+23",
    "AblationUniqueTypeMatching": "+0",
}

# Same four passes, same runs, scored on visible nodes only. See ABLATION's comment.
ABLATION_VISIBLE = {
    "AblationVisibleMovedSubtrees": "+1{,}564",
    "AblationVisibleBottomUpPropagation": "+0",
    "AblationVisibleMutualAncestors": "+0",
    "AblationVisibleUniqueTypeMatching": "+0",
}

# Design targets and fixed descriptive facts. Chosen, not measured - a refresh means a decision,
# not a re-run - except GumTreeVersion, which is whichever build benchmark_other was run against.
TARGETS = {
    # 1000 is the number the paper cites Nielsen for in Section 5, so the design target and the
    # budget RQ2 measures against are the same number.
    "SpeedTargetMs": "1000",
    # 99.99 until the 2026-09-25 review of the paper cut it to 99.
    "SpeedTargetPct": "99",
    # The two-threshold speed target from the paper's requirements analysis: nearly all files
    # within one second, and the large majority within the 100 ms that reads as instantaneous.
    "SpeedTargetMsFast": "100",
    "SpeedTargetPctFast": "90",
    "SpeedTargetPctFull": "99.9",
    # Clone depth the corpus under /var/tmp/research/full/ was fetched at, per commit from each
    # branch tip (`make fetch MODE=full DEPTH=50`). Not a measurement - a parameter of how the
    # corpus was built - but it belongs in the paper: it bounds how far back RQ1's commit sampling
    # can reach.
    "CorpusCloneDepth": "50",
    # The pipeline's phases are numbered 1-7 in the source, but two of those numbers are vacant
    # (the bottom-up expansion that occupied phases 3 and 5 measured net-negative and is gone).
    # The paper renumbers the five that remain as 1-5 rather than exposing the source's gaps, so
    # this word and the paper's phase headings must be changed together.
    "NumPhasesWord": "five",
    "GumTreeVersion": "v4.0.0-beta8",
    # Languages OmniDiff parses with a tree-sitter grammar and diffs structurally: the count the
    # "Supported content" section of docs/README.md states (SQL, 2026-11-09, is the 26th). The
    # fixture corpus covers \NumFixtureLanguages of them.
    "NumSupportedLanguages": "26",
}

# The machine every corpus-wide measurement in this paper was run on, read off it on 2026-09-07
# (`lscpu`, `/proc/meminfo`, `lsblk`, `/proc/mdstat`). Descriptive facts, like TARGETS above: a
# refresh means someone moved the measurement to different hardware, not a re-run.
#
# It belongs in the paper because two of its numbers are load- and I/O-bound and cannot be read
# without it. RQ1 scores whole-tree APTED against a fixed 1-second wall-clock budget (see
# `measure-apted-budget`), so "timed out" is a statement about this CPU; and the corpus is parsed
# off four spinning disks in RAID 5 behind LUKS, which is the relevant fact for anyone comparing
# `file_stats` wall-clock against a run on NVMe. Deliberately NOT the machine for the per-tool
# comparison table - `data/comparison/PROVENANCE.md` records no machine per row, so nothing here
# may be quoted as the hardware behind those timings.
#
# RAM is the installed capacity, not `MemTotal` (62.45 GiB): the difference is firmware-reserved.
# Disk size is the vendor's decimal TB per drive; MachineDiskUsableTb is the binary TiB the RAID 5
# array actually presents, which is why 4 x 16 does not equal 43.7.
MACHINE = {
    "MachineCpu": "Intel Xeon E3-1275~v5",
    "MachineCpuMicroarch": "Skylake",
    "MachineCpuCores": "4",
    "MachineCpuThreads": "8",
    "MachineCpuClockGhz": "3.60",
    "MachineCpuTurboGhz": "4.00",
    "MachineCpuCacheMb": "8",
    "MachineRamGb": "64",
    "MachineDiskCount": "4",
    "MachineDiskSizeTb": "16",
    "MachineDiskModel": "WDC Ultrastar DC HC550",
    "MachineDiskArray": "RAID~5",
    "MachineDiskUsableTb": "43.7",
    "MachineFilesystem": "ext4",
    "MachineOs": "Linux~6.8",
}

# The machine the fixture timings were taken on: the tool comparison (`benchmark_other.csv`) and
# OmniDiff's fixture robustness run, refreshed 2026-11-25 when the server was not available for
# them. `laptop` in data/machines.csv. The run was confined to four performance cores (`AllowedCPUs=0-7`,
# eight threads) with a quota of four cores' time (`CPUQuota=400%`), so that no tool competed with
# another for a core and the machine stayed cool; see data/comparison/PROVENANCE.md. The corpus
# measurements, RQ1.3's APTED budget and the content timings stay on the MACHINE block's hardware.
TIMING_MACHINE = {
    "TimingMachineCpu": "Intel Core i7-1370P",
    "TimingMachineRamGb": "32",
    "TimingMachineCores": "four",
    "TimingMachineOs": "Linux~6.18",
}


# The project the dataset is the test corpus of, read off github.com/ivankovic/omnidiff
# on 2026-12-25 (stars ~1.6k, forks 39; the review of 2026-12-25 hand-wrote "1600" over the
# abstract's 1,313). Authored: a refresh means reading them again
# and changing ProjectStatsDate with them. The repository's creation date is from the same call;
# the release channels are the ones the Installation section of docs/README.md lists.
PROJECT = {
    "ProjectStars": "1{,}600",
    "ProjectForks": "39",
    "ProjectStatsDate": "25 December 2026",
    "ProjectCreated": "October 2025",
    "ProjectVersion": "0.4.0",
}

# The ground truth's invariant violations before and after the repair of 2026-11-09, over every
# fixture of the corpus, `handmade` included (the `invariant_violations` test,
# `cargo test --profile ci --lib --features test-fixtures invariant_violations -- --ignored
# --nocapture`). Before: at 6cfd22d4. After: re-run 2026-11-10 at
# b87928e8. Authored because the "before" state is a commit, not a file; the paper-scope count
# of what is left is generated (`InvariantHumanAll*`, analysis/invariants_report.py).
INVARIANT_REPAIR = {
    # How many rules there were then; `InvariantCount` is how many there are now.
    "InvariantRepairRuleCount": "31",
    "InvariantRepairBeforeViolations": "435",
    "InvariantRepairBeforeFixtures": "142",
    "InvariantRepairAfterViolations": "111",
    "InvariantRepairAfterFixtures": "44",
    "InvariantRepairedFixtures": "113",
}


def read_newcommands(path, only=None):
    """Returns the `\\newcommand` lines of a generated .tex file, or None if it doesn't exist or
    defines none. Comment lines are dropped - this script supplies its own header. `only`
    restricts the result to a set of macro names, for pulling one block back out of a file that
    holds several."""
    if not os.path.exists(path):
        return None
    lines = []
    with open(path) as f:
        for line in f:
            line = line.rstrip("\n")
            match = re.match(r"\\newcommand\{\\(\w+)\}", line)
            if match and (only is None or match.group(1) in only):
                lines.append(line)
    return lines or None


def read_generated_block(fragment_path, previous_output_path, expected_macros, refresh_hint):
    """A generated macro block, from the freshest source available.

    Prefers the producer's own fragment, which is what a just-finished measurement run wrote.
    Falls back to this script's own previous output, re-reading that block's macros out of the
    `variables.tex` already on disk.

    That fallback matters because the producers are the slow steps (measure-file-stats is hours over the
    full corpus; measure-apted-budget is a multi-hour timing run) and are deliberately *not* prerequisites of the
    paper targets: `make introductory-paper` rebuilds the PDF from whatever is already on disk.
    Without the fallback, any paper rebuild that did not just re-run the producer would replace
    good numbers with placeholders. Reading happens strictly before writing, so re-reading the
    file this script is about to overwrite is safe."""
    fragment = read_newcommands(fragment_path)
    if fragment is not None:
        return fragment, f"{os.path.basename(fragment_path)}"

    previous = read_newcommands(previous_output_path, only=set(expected_macros))
    if previous is not None:
        print(
            f"note: no {os.path.basename(fragment_path)}; carrying that block forward from "
            f"{previous_output_path}. Run `{refresh_hint}` to refresh it.",
            file=sys.stderr,
        )
        return previous, "previous variables.tex"

    return None, "nothing"


# Every macro the empirical fragment is expected to define. Listed explicitly so a missing or
# truncated fragment still produces a complete, if loudly-placeholdered, variables.tex rather
# than a file that silently omits macros main.tex goes on to use.
EMPIRICAL_MACROS = [
    "NumRepos",
    "NumFiles",
    "NumFilesMillions",
    "NumLanguages",
    "CorrelationR",
] + [
    f"{prefix}{suffix}"
    for prefix in ("Bytes", "Loc", "Ast")
    for suffix in ("PFifty", "PNinety", "PNinetyNine", "PNineNineNine", "Max")
]

# Every macro the RQ1 fragment (apted_only_report.py's write_paper_fragment) is expected to
# define. RqOneScriptingPairs/Pct are deliberately NOT listed: the measured corpus contains no
# scripting-category languages, so the fragment legitimately omits them until a re-measurement
# against the re-sampled corpus lands - the paper's prose must not cite them before then either.
RQ_ONE_MACROS = [
    "RqOnePairsAttempted",
    "RqOneCodePairs",
    "RqOneCodePct",
    "RqOneConfigDataPairs",
    "RqOneConfigDataPct",
    "RqOneCodeTenToThirtyPct",
    "RqOneCodeThirtyToHundredPct",
    "RqOneCodeHundredToThreeHundredPct",
]

# Every macro the comparison fragment (benchmark_other_report.py's write_paper_fragment) is
# expected to define: four accuracy macros for each of the six tools scored at the line level,
# three wall-clock percentiles for each of the seven timing series and OmniDiff's in-process
# reference, and the painting macros, which a CSV measured before 2026-11-24 does not have.
# GumTree appears in both halves under different stems - `GumTree*` for its accuracy row,
# `SpeedGumTreeCold*`/`SpeedGumTreeWarm*` for its two timing series - which is why this list is
# written out per half rather than as one product over a single tool list.
COMPARISON_MACROS = (
    [
        f"{tool}{suffix}"
        for tool in ("OmniDiff", "UnixDiff", "GumTree", "Difftastic", "Diffsitter", "SrcDiff")
        for suffix in ("Fixtures", "LineMismatches", "LineRate", "PerfectPct")
    ]
    + ["CommonFixtures"]
    + [
        f"Common{tool}LineRate"
        for tool in ("OmniDiff", "UnixDiff", "GumTree", "Difftastic", "Diffsitter", "SrcDiff")
    ]
    + [
        f"Speed{tool}{suffix}"
        for tool in (
            "OmniDiff",
            "UnixDiff",
            "GumTreeCold",
            "GumTreeWarm",
            "Difftastic",
            "Diffsitter",
            "SrcDiff",
        )
        for suffix in ("PFifty", "PNinety", "PNinetyNine")
    ]
    + [f"SpeedOmniDiffInProcess{suffix}" for suffix in ("PFifty", "PNinety", "PNinetyNine")]
    # Against the hand painting (benchmark_other_report.painting_macro_lines), for the same six
    # tools: the line table's n and Perfect share, and the byte table's cells per graded case.
    + [
        f"{tool}PaintingLine{suffix}"
        for tool in ("OmniDiff", "UnixDiff", "GumTree", "Difftastic", "Diffsitter", "SrcDiff")
        for suffix in ("Fixtures", "PerfectPct")
    ]
    + [
        f"{tool}Painting{case}{suffix}"
        for tool in ("OmniDiff", "UnixDiff", "GumTree", "Difftastic", "Diffsitter", "SrcDiff")
        for case in ("Minimal", "Extended", "Single")
        for suffix in ("Fixtures", "ExactPct", "WithinOnePct")
    ]
)

# Every macro the ambiguity fragment (ambiguity_report.py's write_paper_fragment) is expected to
# define: RQ3's prevalence of ground-truth ambiguity, corpus-wide and per repository list, plus the
# shape of the ambiguous cases themselves. No diffing tool appears in any of these - RQ3 is a
# property of the corpus alone.
AMBIGUITY_MACROS = [
    "AmbiguityScored",
    "AmbiguityAnyFixtures",
    "AmbiguityAnyPct",
    "AmbiguityListScored",
    "AmbiguityListWith",
    "AmbiguityListPct",
    "AmbiguityCuratedTotal",
    "AmbiguityCuratedWith",
    "AmbiguityCuratedPct",
    "AmbiguityFullTotal",
    "AmbiguityFullWith",
    "AmbiguityFullPct",
    "AmbiguityGroups",
    "AmbiguityGroupsWithChildren",
    "AmbiguityIdenticalGroups",
    "AmbiguityMatchGroups",
    "AmbiguityGroupSizeMedian",
    "AmbiguityGroupSizeMax",
    "AmbiguityUnequalPct",
    "AmbiguityMinorityPct",
    "AmbiguityMaxGroupsInFixture",
    "AmbiguityPairs",
    "AmbiguityPairedDecisions",
    "AmbiguityPairsPct",
]

# Every macro the rendering fragment (rendering_report.py's write_paper_fragment) is expected to
# define: what share of an AST ever reaches the screen, and how often the painted text ground truth
# records more than one correct rendering of the same change.
RENDERING_MACROS = [
    "VisibleNodeShare",
    "InvisibleNodeShare",
    "VisibleNodeShareMedian",
    "VisibleNodeSharePTen",
    "VisibleNodeSharePNinety",
    "PaintingScored",
    "PaintingFixtures",
    "PaintingPct",
    "PaintingSingle",
    "PaintingSinglePct",
    "PaintingDual",
    "PaintingDualPct",
    "PaintingLanguages",
    "PaintingLocMedian",
    "PaintingLocMax",
    "PaintingUnpaintedLocMedian",
    "PaintingEntries",
    "PaintingMatchEntries",
    "PaintingNmEntries",
    "PaintingNmPct",
    "PaintingMinimalEntries",
    "PaintingExtendedEntries",
    "PaintingExtendedExtraSpans",
    "PaintingExtendedExtraPunctuation",
    "PaintingExtendedExtraPunctuationPct",
]

# Every macro the change-shape fragment (human_mapping_shapes_report.py's write_paper_fragment) is
# expected to define: the corpus-wide fixture count and solve rate, plus prevalence and solve rate
# for each shape RQ3 asks about. Shape stems mirror that script's own SHAPES list.
SHAPE_MACROS = (
    ["ShapeFixtures", "ShapeAllSolvedPct", "ShapeAnyReparentPct"]
    + [
        f"Shape{stem}{suffix}"
        for stem in ("Reparent", "DeepReparent", "Reorder", "MultiMap", "NoShape")
        for suffix in ("Fixtures", "Pct", "SolvedPct")
    ]
    + [
        f"Shape{stem}{suffix}"
        for stem in ("AnyReparent", "NoShape")
        for suffix in ("ErrorPct", "FailingPct")
    ]
)


# Every macro the measure-edit-shape fragment (edit_shape_stats.py) is expected to define: how big a
# real-world edit is, in lines per file edit and per commit, and what fraction of the file it
# lands in. The churn block (Edits*Churn*) depends on stats.sqlite being present alongside the
# clones, so those five are listed here but legitimately absent on a machine without it - the
# paper's prose must not cite them when they are.
EDIT_SHAPE_MACROS = [
    "EditsRepositories",
    "EditsCommits",
    "EditsAllFileEdits",
    "EditsFileEdits",
    "EditsCodeFileEdits",
    "EditsModifiedSharePct",
    "EditsLanguages",
    "EditsCodeSharePct",
    "EditsLinesPerFilePFifty",
    "EditsLinesPerFilePNinety",
    "EditsLinesPerFilePNinetyNine",
    "EditsLinesPerFileMax",
    "EditsFileEditsUnderTenPct",
    "EditsLinesPerCommitPFifty",
    "EditsLinesPerCommitPNinety",
    "EditsLinesPerCommitPNinetyNine",
    "EditsLinesPerCommitMax",
    "EditsCommitsUnderTenPct",
    "EditsFilesPerCommitPFifty",
    "EditsFilesPerCommitPNinety",
    "EditsFilesPerCommitPNinetyNine",
]


# Every macro the dataset-growth fragment (dataset_growth.py) is expected to define.
GROWTH_MACROS = [
    "GrowthCodeFixtures",
    "GrowthContentFixtures",
    "GrowthPaintedFixtures",
    "GrowthFirstMonth",
    "GrowthWeeks",
    "GrowthActiveWeeks",
    "GrowthMedianPerWeek",
    "GrowthMaxPerWeek",
    "GrowthIssueFixtures",
    "GrowthIssuesWithFixtures",
    "GrowthIssuesTotal",
    "GrowthIssuesExternal",
]

# Every macro the Minimal-against-Extended fragment (preset_report.py) is expected to define.
PRESET_MACROS = [
    "PresetPainted",
    "PresetBothFixtures",
    "PresetBothPct",
    "PresetSingleFixtures",
    "PresetSinglePct",
    "PresetMinimalOnlyFixtures",
    "PresetExtendedOnlyFixtures",
    "PresetCensusFixtures",
    "PresetMinimalBytes",
    "PresetExtendedBytes",
    "PresetExtendedOverMinimal",
    "PresetAddedBytes",
    "PresetAddedPctOfExtended",
    "PresetRelabelledBytes",
    "PresetMinimalOnlyBytes",
    "PresetIdenticalFixtures",
    "PresetIdenticalPct",
    "PresetExtraMedian",
    "PresetExtraPNinety",
    "PresetExtraMax",
    "PresetKeptMedianPct",
] + [
    f"PresetAdded{stem}{suffix}"
    for stem in ("Whitespace", "Punctuation", "Code", "Insert", "Delete", "Update", "Move")
    for suffix in ("Bytes", "Pct")
]

# Every macro the invariants fragment (invariants_report.py) is expected to define.
INVARIANT_MACROS = (
    [
        "InvariantCount",
        "InvariantMappingOnlyCount",
        "InvariantPaintingCount",
        "InvariantLabelCount",
        "InvariantFixtures",
        "InvariantHumanAllViolations",
        "InvariantHumanAllFixtures",
        "InvariantHumanAllScored",
        "InvariantHumanAllCleanPct",
    ]
    + [
        f"Invariant{stem}{suffix}"
        for stem in ("Human", "LineScript", "TreeScript")
        for suffix in ("Violations", "Fixtures", "FixturesPct", "RulesBroken")
    ]
    + [
        f"Invariant{stem}{suffix}"
        for stem in (
            "LineScriptSurvivor",
            "TreeScriptWhitespace",
            "TreeScriptAgreement",
            "LabelHuman",
            "LabelLineScript",
            "LabelTreeScript",
            "LabelHumanRendered",
            "LabelToolRendered",
        )
        for suffix in ("Violations", "Fixtures", "FixturesPct")
    ]
)


def command(name, value):
    return f"\\newcommand{{\\{name}}}{{{value}}}"


def emit_block(fragment_lines, expected_macros, label, refresh_hint):
    """The lines for one generated block: the fragment's own `\\newcommand`s, plus a loud
    `\\textbf{??}` placeholder for every expected macro the fragment did not define.

    Never silently omits a macro, for the reason in this module's doc comment: `main.tex` builds
    under `-interaction=nonstopmode`, where an *undefined* macro yields a PDF with the number
    quietly missing instead of failing the build. A placeholder is visible on the page; an omission
    is not."""
    if fragment_lines is None:
        print(
            f"WARNING: no {label} fragment found from any source - emitting placeholders for "
            f"{len(expected_macros)} macros. Run `{refresh_hint}` first.",
            file=sys.stderr,
        )
        return [command(name, PLACEHOLDER) for name in expected_macros]

    defined = {
        match.group(1)
        for line in fragment_lines
        if (match := re.match(r"\\newcommand\{\\(\w+)\}", line))
    }
    missing = [name for name in expected_macros if name not in defined]
    if missing:
        print(
            f"WARNING: {label} fragment is missing {len(missing)} expected macro(s): "
            f"{', '.join(missing)} - emitting placeholders.",
            file=sys.stderr,
        )
    return fragment_lines + [command(name, PLACEHOLDER) for name in missing]


def sampling_provenance(repo_root):
    """The corpus-construction pipeline's own numbers, derived from `src/test/data/sample.csv`.

    DERIVED, not authored: that file is the committed record of every sampling decision - one row
    per sampled diff, carrying the dataset it was drawn for, whether it was PROMOTED into the
    fixture corpus or REJECTED, and why. Section 4's account of how the corpus was built quoted
    these by hand, and two of the hand-written figures were already wrong (the Full list's sample
    size, and both post-rejection totals), which is exactly what this file exists to prevent.

    A note on two numbers a reader may check and find surprising:

    * The Full list was sampled at 10 per language like the Curated one, but R and Scala were drawn
      again after their first rounds were largely rejected - R's file extension collides with
      several other languages - so its total exceeds 10 x languages. `SampleFullResampled` names
      how many languages that happened to.
    * `Sample*Promoted` counts fixtures that entered the corpus *through sampling*, which is two
      short of what is on disk per dataset: `javascript-typescript-use-strict-2` and
      `typescript-lxqt-lxqt-panel-not-actually-ts-but-still` were added by hand and have no
      sample.csv row. Section 4 describes the sampling pipeline, so the sampled figure is the
      correct one there; `NumFixtures` remains the count of everything with ground truth.
    """
    path = os.path.join(repo_root, "src", "test", "data", "sample.csv")
    if not os.path.exists(path):
        return {}
    with open(path, newline="") as f:
        rows = list(csv.DictReader(f))

    # "small" and "full" are the dataset directory names for what the paper calls the Curated and
    # Full repository lists - see src/test/helper.rs's DIFF_DATASETS.
    out = {}
    for key, dataset in (("Curated", "small"), ("Full", "full")):
        drawn = [r for r in rows if r["dataset"] == dataset]
        if not drawn:
            continue
        by_language = collections.Counter(r["language"] for r in drawn)
        out[f"Sample{key}Sampled"] = len(drawn)
        out[f"Sample{key}Languages"] = len(by_language)
        out[f"Sample{key}Rejected"] = sum(1 for r in drawn if r["status"] == "REJECTED")
        out[f"Sample{key}Promoted"] = sum(1 for r in drawn if r["status"] == "PROMOTED")
        out[f"Sample{key}Resampled"] = sum(
            1 for n in by_language.values() if n > SAMPLE_PER_LANGUAGE
        )

    # The paper's datasets only: content families, `encodings` and `crosslang` rows share the file
    # but not the paper.
    rejected = [r for r in rows if r["status"] == "REJECTED" and r["dataset"] in PAPER_DATASETS]
    by_language = collections.Counter(r["language"] for r in rejected)
    out["SampleRejectedTotal"] = len(rejected)
    # The paper names these two specifically as the dominant cause; deriving them keeps the claim
    # and the number from drifting apart.
    out["SampleRejectedR"] = by_language.get("R", 0)
    out["SampleRejectedTypeScript"] = by_language.get("TypeScript", 0)
    out["SampleDiffsPerLanguage"] = SAMPLE_PER_LANGUAGE
    out["SampleStratifiedPerCell"] = STRATIFIED_PER_CELL
    return out


def frozen_fixture_scope(research_dir):
    """The fixture names the paper's per-fixture numbers are scored over: the `solution` column of
    `data/comparison/benchmark_accuracy.csv` intersected with `_common.PAPER_DATASETS`.

    The corpus on disk keeps growing between paper refreshes, and `optimal_solutions_benchmark.csv`
    is re-run by the product benchmark independently of the paper, so a block derived from it
    with only the dataset filter would silently follow the corpus while every other block stays
    at the freeze. The comparison CSV is only written by the paper's own refresh, so its
    solution list is the freeze. Returns None when that CSV is absent, in which case callers
    fall back to the dataset filter.
    """
    path = os.path.join(research_dir, "data", "comparison", "benchmark_accuracy.csv")
    if not os.path.exists(path):
        return None
    datasets = fixture_datasets()
    with open(path, newline="") as f:
        return {r["solution"] for r in csv.DictReader(f) if in_paper_scope(r["solution"], datasets)}


def cost_preference(research_dir):
    """RQ1.2's and RQ3.1's cost comparison, derived from
    `data/quality/optimal_solutions_benchmark.csv` - the same artifact the CORPUS block is
    totalled from, so both describe one corpus state.

    Every row with a human mapping carries two costs under one cost model (unit insert/delete/
    update, free move - see `human_mapping::operation_cost`): `human_cost`, the annotator's
    mapping, and `algorithm_cost`, the harness's own matcher's mapping for the same pair. Three
    cells matter to the paper:

    * `human_cost > algorithm_cost` - the human preferred a mapping strictly costlier than one an
      algorithm found. Because the matcher is heuristic its cost is an upper bound on the optimum,
      so this is a lower bound on "humans prefer a non-optimal mapping" (RA1.2).
    * `human_cost == algorithm_cost` with `mismatches > 0` - two different mappings the cost
      model cannot tell apart, one of them the human's (RA3.1's second, format-independent
      reading). Ties with zero mismatches are the same mapping and say nothing.
    * `human_cost < algorithm_cost` - the heuristic was suboptimal; reported only so the three
      cells visibly sum to the scored total.

    The one `human_unsolved` row (no human mapping at all) is excluded, matching NumFixtures.
    """
    path = os.path.join(research_dir, "data", "quality", "optimal_solutions_benchmark.csv")
    if not os.path.exists(path):
        return {}
    # The benchmark scores the whole fixture corpus, `handmade` included and post-freeze fixtures
    # too; the paper reports the frozen sampled corpus alone, and this CSV carries no dataset
    # column, so the scoping happens on the way in - see `frozen_fixture_scope`.
    frozen = frozen_fixture_scope(research_dir)
    datasets = fixture_datasets()
    with open(path, newline="") as f:
        rows = [
            r
            for r in csv.DictReader(f)
            if r["human_unsolved"] == "false"
            and (
                r["solution"] in frozen
                if frozen is not None
                else in_paper_scope(r["solution"], datasets)
            )
        ]

    def cost(r, key):
        return float(r[key])

    human_higher = [r for r in rows if cost(r, "human_cost") > cost(r, "algorithm_cost")]
    ties = [r for r in rows if cost(r, "human_cost") == cost(r, "algorithm_cost")]
    tie_different = [r for r in ties if int(r["mismatches"]) > 0]
    algorithm_higher = [r for r in rows if cost(r, "human_cost") < cost(r, "algorithm_cost")]
    excess = sorted(cost(r, "human_cost") - cost(r, "algorithm_cost") for r in human_higher)

    def pct(n):
        return f"{n / len(rows) * 100:.1f}" if rows else PLACEHOLDER

    def whole(value):
        return latex_number(int(value)) if value == int(value) else f"{value:g}"

    def median(values):
        if not values:
            return PLACEHOLDER
        mid = len(values) // 2
        return whole(values[mid] if len(values) % 2 else (values[mid - 1] + values[mid]) / 2)

    return {
        "CostScored": len(rows),
        "CostHumanHigherFixtures": len(human_higher),
        "CostHumanHigherPct": pct(len(human_higher)),
        "CostHumanHigherExcessMedian": median(excess),
        "CostHumanHigherExcessMax": whole(excess[-1]) if excess else PLACEHOLDER,
        "CostTieFixtures": len(ties),
        "CostTieDifferentFixtures": len(tie_different),
        "CostTieDifferentPct": pct(len(tie_different)),
        "CostAlgorithmHigherFixtures": len(algorithm_higher),
        "CostAlgorithmHigherPct": pct(len(algorithm_higher)),
    }


# Tools whose coverage defines the common subset. Mirrors `benchmark_other_report.py`'s
# PAPER_MACRO_STEMS: a fixture is in the subset when every one of these scored it. The check at
# the bottom of `common_subset_concentration` fails loudly if this drifts from \CommonFixtures.
COMMON_SUBSET_TOOLS = [
    "omnidiff",
    "unix_diff",
    "git_myers",
    "git_minimal",
    "git_patience",
    "git_histogram",
    "bdiff",
    "nvim_diff",
    "gumtree",
    "diffsitter",
    "difftastic",
    "srcdiff",
]

# How many of OmniDiff's worst fixtures the paper sets aside when showing that its common-subset
# rate is carried by a few long files. Five is a stated editorial choice, not a fitted cutoff:
# the concentration is visible at any small k, and the macro below reports what share of the
# mismatches those k hold so a reader can judge the choice.
COMMON_SUBSET_TOP_K = 5


def common_subset_concentration(research_dir):
    """Why OmniDiff's pooled line rate rises on the common subset, derived from
    `data/comparison/benchmark_accuracy.csv` - the same artifact the COMPARISON block comes from.

    A pooled line rate weights a fixture by its length, so a handful of very long fixtures decides
    it. These macros let Section 8 say that in numbers instead of guessing at a cause: the share
    of OmniDiff's common-subset mismatches held by its `COMMON_SUBSET_TOP_K` worst fixtures, the
    two rates with those set aside, and the per-fixture reading, which does not reorder at all.

    `git_myers` is the line-based comparator throughout, because it is the best of the five
    line-granularity tools on this subset and therefore the strongest form of the comparison.
    """
    path = os.path.join(research_dir, "data", "comparison", "benchmark_accuracy.csv")
    if not os.path.exists(path):
        return {}
    # Scoped to `PAPER_DATASETS` like `cost_preference` above and like
    # `benchmark_other_report.read_accuracy_rows`, which derives the COMPARISON block from this
    # same file: the common subset these macros explain has to be the one the paper's table shows.
    datasets = fixture_datasets()
    with open(path, newline="") as f:
        rows = [r for r in csv.DictReader(f) if in_paper_scope(r["solution"], datasets)]
    # "line_only" is a scored status, not a failure - see benchmark_other_report.py::common_subset.
    scored = ("ok", "line_only")
    common = [r for r in rows if all(r[f"{t}_status"] in scored for t in COMMON_SUBSET_TOOLS)]
    if not common:
        return {}

    def mismatches(subset, tool):
        return sum(int(r[f"{tool}_line_mismatches"]) for r in subset)

    def rate(subset, tool):
        lines = sum(int(r["total_lines"]) for r in subset)
        return f"{mismatches(subset, tool) / lines * 100:.3f}" if lines else PLACEHOLDER

    worst = sorted(common, key=lambda r: -int(r["omnidiff_line_mismatches"]))
    top = worst[:COMMON_SUBSET_TOP_K]
    rest = worst[COMMON_SUBSET_TOP_K:]
    top_share = mismatches(top, "omnidiff") / mismatches(common, "omnidiff") * 100
    top_lines = sum(int(r["total_lines"]) for r in top)
    all_lines = sum(int(r["total_lines"]) for r in common)

    better = sum(
        1
        for r in common
        if int(r["omnidiff_line_mismatches"]) < int(r["git_myers_line_mismatches"])
    )
    worse = sum(
        1
        for r in common
        if int(r["omnidiff_line_mismatches"]) > int(r["git_myers_line_mismatches"])
    )
    return {
        "CommonTopK": COMMON_SUBSET_TOP_K,
        "CommonTopKMismatches": latex_number(mismatches(top, "omnidiff")),
        "CommonOmniDiffMismatches": latex_number(mismatches(common, "omnidiff")),
        "CommonTopKSharePct": f"{top_share:.0f}",
        "CommonTopKLinesPct": f"{top_lines / all_lines * 100:.0f}",
        "CommonExTopKFixtures": len(rest),
        "CommonExTopKOmniDiffRate": rate(rest, "omnidiff"),
        "CommonExTopKGitMyersRate": rate(rest, "git_myers"),
        "CommonOmniDiffPerfect": sum(1 for r in common if int(r["omnidiff_line_mismatches"]) == 0),
        "CommonGitMyersPerfect": sum(1 for r in common if int(r["git_myers_line_mismatches"]) == 0),
        "CommonOmniDiffBetter": better,
        "CommonOmniDiffWorse": worse,
    }


# The oracle paper's own per-tool figures, transcribed from Alikhanifard and Tsantalis (TOSEM
# 2025). AUTHORED because they are someone else's published measurement: there is no artifact of
# ours to read them back from, and re-deriving them would mean re-running their six tools.
# `*Sub` is their Table 12/14 (statement and sub-expression, the granularity our `all` matches);
# the statement-only Table 11/13 figures are quoted in prose where they are needed.
ORACLE_PUBLISHED = {
    "OracleRefactoringMinerPrecision": "99.7",
    "OracleRefactoringMinerRecall": "99.3",
    "OracleRefactoringMinerPerfect": "85.9",
    "OracleGumTreeSimplePrecision": "98.4",
    "OracleGumTreeSimpleRecall": "97.8",
    "OracleGumTreeSimplePerfect": "63.3",
    "OracleGumTreeGreedyPrecision": "97.5",
    "OracleGumTreeGreedyRecall": "93.1",
    "OracleGumTreeGreedyPerfect": "18.1",
}


def robustness_fixtures(research_dir):
    """Section 8's Robust target, measured: every fixture in the paper's corpus pushed through
    `diff_code` with no node cap, a per-fixture timeout, panic isolation and allocation counters.
    DERIVED from `data/performance/robustness_fixtures.csv`.

    source: `make measure-robustness-fixtures` from research/ (benchmark_diff_pairs --fixtures,
            --max-combined-nodes 1000000000 --timeout-secs 120 --iterations 5). Measured
            2026-09-11 on the MACHINE block's hardware.

    Scoped to the paper's frozen corpus, not to everything the run measured: the run walks every
    `small`/`full`/`stratified`/`defects4j` fixture *directory* on disk, which
    includes the 883 Defects4J units nobody has solved yet - robustness needs no ground truth, so
    the producer measures them, and this scope drops them again. The scope is
    the `solution` column of `data/comparison/benchmark_accuracy.csv`, the artifact the rest of
    the paper's per-fixture numbers are scored over, intersected with `_common.PAPER_DATASETS`,
    so this block describes the same NumFixtures every other rate does. The CSV row's `repository`
    column carries the dataset directory and `path` the fixture name - see the binary's
    `--fixtures` doc comment.

    `RobustnessTimeoutSeconds` is the run's own flag value, recorded here so the prose that quotes
    the budget cannot drift from the run that enforced it.
    """
    path = os.path.join(research_dir, "data", "performance", "robustness_fixtures.csv")
    in_scope = frozen_fixture_scope(research_dir)
    if not os.path.exists(path) or in_scope is None:
        return {}
    with open(path, newline="") as f:
        rows = [
            r
            for r in csv.DictReader(f)
            if r["repository"] in PAPER_DATASETS and r["path"] in in_scope
        ]
    if not rows:
        return {}

    statuses = collections.Counter(r["status"] for r in rows)
    completed = [r for r in rows if r["status"] == "ok"]
    max_side = max(max(int(r["ast_nodes_before"]), int(r["ast_nodes_after"])) for r in rows)
    max_combined = max(int(r["ast_nodes_before"]) + int(r["ast_nodes_after"]) for r in rows)
    slowest_ms = max(float(r["elapsed_ms"]) for r in completed) if completed else 0.0
    peak_bytes = (
        max(int(r["peak_memory_bytes"]) for r in completed if r["peak_memory_bytes"])
        if completed
        else 0
    )
    return {
        "RobustnessFixtures": latex_number(len(rows)),
        "RobustnessCompleted": latex_number(statuses.get("ok", 0)),
        "RobustnessTimedOut": latex_number(statuses.get("timed_out", 0)),
        "RobustnessPanicked": latex_number(statuses.get("panicked", 0)),
        "RobustnessLanguages": len({r["language"] for r in rows}),
        "RobustnessMaxNodes": latex_number(max_side),
        "RobustnessMaxCombinedNodes": latex_number(max_combined),
        "RobustnessSlowestMs": f"{slowest_ms:.1f}",
        "RobustnessPeakMemoryMb": f"{peak_bytes / 1e6:.1f}",
        "RobustnessTimeoutSeconds": 120,
    }


def robustness_full(research_dir):
    """Section 8's Robust target exercised on the whole Full corpus rather than on the fixture
    corpus: every modified code file in the corpus's recent history (the same population
    `edit_shape.csv` summarises) pushed through `diff_code` with no node cap, a 120-second
    budget and a 6 GB memory cap per process, then every non-completion re-measured on a quiet
    machine and one commit of each memory-killed file re-measured under a 24 GB cap. DERIVED
    from `data/performance/robustness_full_summary.json`, which
    `analysis/robustness_merge.py --summary-json` writes from the run's merged CSV (hundreds of
    thousands of rows, not committed; `robustness_full_exceptions.csv` next to it holds every
    pair that did not complete).

    source: `measure/overnight_benchmarks.sh` then `measure/r48_retry_killed.sh`, 2026-09-19,
            on the MACHINE block's hardware; see data/performance/PROVENANCE.md.
    """
    path = os.path.join(research_dir, "data", "performance", "robustness_full_summary.json")
    if not os.path.exists(path):
        return {}
    with open(path) as f:
        summary = json.load(f)
    counts = summary["status_counts"]
    completed = summary["completed"]
    pairs = summary["pairs"]
    ok = counts.get("ok", 0)
    # The rate is over the pairs the diff was actually attempted on: a pair whose blob could not
    # be read (a file with no grammar, or invalid UTF-8) never reached it.
    attempted = pairs - counts.get("failed_to_read", 0)
    return {
        "RobustnessFullPairs": latex_number(pairs),
        "RobustnessFullAttempted": latex_number(attempted),
        "RobustnessFullLanguages": summary["languages"],
        "RobustnessFullCompleted": latex_number(ok),
        "RobustnessFullCompletedPct": f"{ok / attempted * 100:.2f}" if attempted else "0",
        "RobustnessFullUnreadable": latex_number(counts.get("failed_to_read", 0)),
        "RobustnessFullTimedOut": latex_number(counts.get("timed_out", 0)),
        "RobustnessFullPanicked": latex_number(counts.get("panicked", 0)),
        "RobustnessFullKilled": latex_number(counts.get("killed", 0)),
        "RobustnessFullKilledFiles": summary["killed_distinct_files"],
        "RobustnessFullKilledFilesCompletedUnderBigCap": summary[
            "killed_files_completed_under_big_cap"
        ],
        "RobustnessFullLargestPairNodes": latex_number(summary["largest_pair_combined_nodes"]),
        "RobustnessFullMaxCompletedNodes": latex_number(completed["max_combined_nodes"]),
        "RobustnessFullMaxSideNodes": latex_number(completed["max_side_nodes"]),
        "RobustnessFullPFiftyMs": f"{completed['elapsed_ms']['p50']:.1f}",
        "RobustnessFullPNinetyNineMs": latex_number(round(completed["elapsed_ms"]["p99"])),
        "RobustnessFullMaxMs": latex_number(round(completed["elapsed_ms"]["max"])),
        "RobustnessFullPeakMemoryMb": latex_number(
            round(completed["peak_memory_bytes"]["max"] / 1e6)
        ),
        "RobustnessFullMemoryCapGb": 6,
        "RobustnessFullBigMemoryCapGb": 24,
        "RobustnessFullTimeoutSeconds": 120,
    }


def astdiff_oracle(research_dir):
    """Section 7's external check: OmniDiff's node mapping scored against an oracle nobody on this
    project wrote. DERIVED from `data/comparison/astdiff_oracle_defects4j.csv`.

    source: `make measure-astdiff-oracle` from research/ (benchmark_astdiff_oracle). Measured
            2026-10-17, against oracle commit 6e926908 as before.

    The oracle is Alikhanifard and Tsantalis' AST node-mapping benchmark (TOSEM 2025), Defects4J
    half: 800 bug-fixing changes over 996 Java compilation units, each a complete list of which
    before-side node maps to which after-side node, built by hand over six person-months.

    **`OracleResolutionRate` travels with every rate here.** The oracle's unit is an Eclipse JDT
    node and ours is a tree-sitter node; the two meet only where a record's character span is one
    some tree-sitter node also has. Records that do not resolve - JDT's synthetic
    `METHOD_INVOCATION_RECEIVER`, the `TextElement`s inside a Javadoc that tree-sitter reads as one
    comment - are dropped from the reference set. That is the part of the oracle we could not ask,
    and a precision quoted without it would be a rate over an unstated population.

    `all` keeps every record that resolves (their Table 12/14 granularity, statement and
    sub-expression); `statement` keeps only records whose JDT type is a statement, declaration or
    block (their Table 11/13).
    """
    path = os.path.join(research_dir, "data", "comparison", "astdiff_oracle_defects4j.csv")
    if not os.path.exists(path):
        return {}
    with open(path, newline="") as f:
        rows = list(csv.DictReader(f))
    if not rows:
        return {}

    def rate(numerator, denominator):
        return 100.0 * numerator / denominator if denominator else 0.0

    values = {
        "OracleCases": latex_number(len({r["case"] for r in rows})),
        "OracleUnits": latex_number(len(rows)),
        "OracleRecords": latex_number(sum(int(r["oracle_records"]) for r in rows)),
        "OracleResolutionRate": f"{rate(sum(int(r['oracle_resolved']) for r in rows), sum(int(r['oracle_records']) for r in rows)):.1f}",
    }
    for granularity, stem in (("all", "Oracle"), ("statement", "OracleStatement")):
        tp = sum(int(r[f"{granularity}_tp"]) for r in rows)
        fp = sum(int(r[f"{granularity}_fp"]) for r in rows)
        fn = sum(int(r[f"{granularity}_fn"]) for r in rows)
        # Perfect is per *case*, and a case is perfect only when every compilation unit in it is -
        # the same definition `benchmark_astdiff_oracle` prints and the same one the oracle paper's
        # own tables use. Counting it per unit would report a different number for the same word.
        case_perfect = {}
        for row in rows:
            unit_perfect = int(row[f"{granularity}_fp"]) == 0 and int(row[f"{granularity}_fn"]) == 0
            case_perfect[row["case"]] = case_perfect.get(row["case"], True) and unit_perfect
        values.update(
            {
                f"{stem}Mappings": latex_number(
                    sum(int(r[f"{granularity}_oracle_scored"]) for r in rows)
                ),
                f"{stem}Precision": f"{rate(tp, tp + fp):.2f}",
                f"{stem}Recall": f"{rate(tp, tp + fn):.2f}",
                f"{stem}Perfect": f"{rate(sum(case_perfect.values()), len(case_perfect)):.1f}",
            }
        )
    return values


def astdiff_oracle_human(research_dir):
    """Section 8.1's second half: our own hand-authored mapping scored against the same oracle, over
    the compilation units we have solved. DERIVED from
    `data/comparison/astdiff_oracle_defects4j_human.csv`.

    source: `make measure-astdiff-oracle-human` from research/ (benchmark_astdiff_oracle
            --human-mappings src/test/data/diffs/defects4j). Measured 2026-10-17, over 335 units.

    Two ground truths against each other, which is the only reading of the corpus that does not
    depend on our own annotation discipline. Neither is a verdict on the other, so precision here is
    the share of our pairs the oracle also records and recall the share of the oracle's we do.

    `OracleHumanOmniDiff*` is the control, and the number is unreadable without it: it is omnidiff's
    own agreement with the oracle **over the same units**, so the two rows differ only in whose
    mapping is being scored. Read from the whole-corpus CSV, restricted to the rows the human run
    covers.

    `OracleHumanRecordsSolved`/`OracleHumanRecordsRest` are the selection caveat, as medians of
    `oracle_records`: the solved units are not a draw, they are how far annotation has got, and they
    run far shorter than the rest.
    """
    human_path = os.path.join(
        research_dir, "data", "comparison", "astdiff_oracle_defects4j_human.csv"
    )
    all_path = os.path.join(research_dir, "data", "comparison", "astdiff_oracle_defects4j.csv")
    if not (os.path.exists(human_path) and os.path.exists(all_path)):
        return {}
    with open(human_path, newline="") as f:
        human = list(csv.DictReader(f))
    with open(all_path, newline="") as f:
        every = list(csv.DictReader(f))
    if not human or not every:
        return {}

    solved = {(r["case"], r["file"]) for r in human}
    control = [r for r in every if (r["case"], r["file"]) in solved]
    rest = [r for r in every if (r["case"], r["file"]) not in solved]

    def rate(numerator, denominator):
        return 100.0 * numerator / denominator if denominator else 0.0

    def scores(rows, granularity, stem):
        tp = sum(int(r[f"{granularity}_tp"]) for r in rows)
        fp = sum(int(r[f"{granularity}_fp"]) for r in rows)
        fn = sum(int(r[f"{granularity}_fn"]) for r in rows)
        return {
            f"{stem}Precision": f"{rate(tp, tp + fp):.2f}",
            f"{stem}Recall": f"{rate(tp, tp + fn):.2f}",
            f"{stem}Disagreements": latex_number(fp + fn),
            # The two halves of `Disagreements`, separately. Section 8.1's argument turns on the
            # split rather than the total - a pair one account claims and the oracle does not
            # (`fp`) is an invention, a pair the oracle records and the account misses (`fn`) is an
            # omission, and the two rows differ far more in the first than the second.
            f"{stem}FalsePositives": latex_number(fp),
            f"{stem}FalseNegatives": latex_number(fn),
            f"{stem}Mappings": latex_number(
                sum(int(r[f"{granularity}_oracle_scored"]) for r in rows)
            ),
        }

    values = {
        "OracleHumanUnits": latex_number(len(human)),
        "OracleHumanCases": latex_number(len({r["case"] for r in human})),
        "OracleHumanRecordsSolved": latex_number(
            round(statistics.median(int(r["oracle_records"]) for r in human))
        ),
        "OracleHumanRecordsRest": latex_number(
            round(statistics.median(int(r["oracle_records"]) for r in rest))
        ),
    }
    values.update(scores(human, "all", "OracleHuman"))
    values.update(scores(human, "statement", "OracleHumanStatement"))
    values.update(scores(control, "all", "OracleHumanOmniDiff"))
    values.update(scores(control, "statement", "OracleHumanOmniDiffStatement"))
    return values


# The content families of `src/diff/content.rs` (`Family::name`), in the order the paper's table
# lists them, with the stem each family's macros carry. `documents` is the PDF family and
# `catalogs` the compiled message catalogs; the stems say what a reader of `main.tex` would call
# them.
CONTENT_FAMILIES = [
    ("pictures", "Pictures"),
    ("cursors", "Cursors"),
    ("fonts", "Fonts"),
    ("archives", "Archives"),
    ("catalogs", "Catalogs"),
    ("documents", "Pdfs"),
]

# Which machine's `data/performance/content_speed/<machine>.csv` the paper's content timings are
# read from. `server` is the MACHINE block's hardware, which every other corpus-wide measurement in
# the paper ran on (2026-10-06, single-shot). `laptop.csv` holds the same pairs re-timed on
# 2026-11-07 as the median of three runs - src/test/README.md's figures - and is not comparable
# with it (`data/performance/PROVENANCE.md`: compare figures within one file, never across two).
CONTENT_SPEED_MACHINE = "server"

# The content census's per-repository cap: each repository weighs min(1, CAP / its changes), the
# expected outcome of sampling CAP of its changes. The figure data/corpus_stats/PROVENANCE.md and
# src/test/README.md quote ("at most 1,000 per repository"); a parameter of the reading, not a
# measurement.
CONTENT_CENSUS_CAP = 1000


def _rank_percentile(sorted_values, p):
    """`benchmark_content`'s own percentile (the value at rank ceil(p/100 * n)), so a figure here
    equals the one that binary prints for the same file."""
    rank = -(-p * len(sorted_values) // 100)
    return sorted_values[min(max(rank, 1), len(sorted_values)) - 1]


def change_census(research_dir):
    """How many of the files commits change git itself calls binary, over the 50-commit window of
    Section 3.2. DERIVED from `data/corpus_stats/change_census.csv`, whose `binary_changes` column
    is git's own verdict (`--numstat` prints `-`): a file counted there is one `git diff` shows as
    "Binary files differ" and nothing more.

    source: `make measure-change-census MODE=full`, 2026-10-02; see
            data/corpus_stats/PROVENANCE.md ("The change census").
    """
    path = os.path.join(research_dir, "data", "corpus_stats", "change_census.csv")
    if not os.path.exists(path):
        return {}
    with open(path, newline="") as f:
        rows = list(csv.DictReader(f))
    changes = sum(int(r["changes"]) for r in rows)
    binary = sum(int(r["binary_changes"]) for r in rows)

    # The code share of RA1.1 is over the changes git reads as text, by the `code::tip` category
    # of each extension (`Code(...)`), not over every changed file: the edit-shape walk's
    # `EditsCodeSharePct` divides by all edits, binary ones included, which is not "within text".
    # `.glif` (UFO glyph sources) is reported separately because nine font repositories commit
    # hundreds of thousands of them and pull the share down on their own.
    def text_changes(r):
        return int(r["changes"]) - int(r["binary_changes"])

    text = sum(text_changes(r) for r in rows)
    code = sum(text_changes(r) for r in rows if r["category"].startswith("Code"))
    glif = [r for r in rows if r["key"] == ".glif"]
    glif_changes = sum(text_changes(r) for r in glif)
    return {
        "ChangeCensusChanges": latex_number(changes),
        "ChangeCensusBinary": latex_number(binary),
        "ChangeCensusBinaryPct": f"{binary / changes * 100:.1f}",
        "ChangeCensusTextPct": f"{(changes - binary) / changes * 100:.1f}",
        "ChangeCensusCodeOfTextPct": f"{code / text * 100:.1f}",
        "ChangeCensusGlifChanges": latex_number(glif_changes),
        "ChangeCensusGlifRepos": sum(int(r["repositories"]) for r in glif),
        "ChangeCensusGlifOfTextPct": f"{glif_changes / text * 100:.1f}",
        "ChangeCensusCodeOfTextNoGlifPct": f"{code / (text - glif_changes) * 100:.1f}",
    }


def content_census(research_dir):
    """How much of what commits change OmniDiff diffs as text or by its content, every change
    judged by OmniDiff itself from its blobs. DERIVED from `data/corpus_stats/content_census.csv`
    (per key and outcome) and `content_census_repositories.csv` (per repository and outcome).

    An outcome is `text`, a content family that diffed, `failed:<family>` (sniffs as the family and
    does not decode), `binary` (nothing OmniDiff reads), or `missing` (a submodule entry, or a path
    `git log` names that the tree does not hold): `missing` is not a file and is left out of every
    denominator here, as it is in the PROVENANCE's own figures. The capped share weights each
    repository by min(1, 1000 / its changes), so that the one repository whose 50 commits touch
    159,244 files does not decide it.

    source: `make measure-content-census MODE=full`, 2026-10-04; see
            data/corpus_stats/PROVENANCE.md ("The content census").
    """
    by_key = os.path.join(research_dir, "data", "corpus_stats", "content_census.csv")
    by_repo = os.path.join(research_dir, "data", "corpus_stats", "content_census_repositories.csv")
    if not (os.path.exists(by_key) and os.path.exists(by_repo)):
        return {}

    def diffed(outcome):
        return outcome != "binary" and not outcome.startswith("failed:")

    outcomes = collections.Counter()
    with open(by_key, newline="") as f:
        for r in csv.DictReader(f):
            if r["outcome"] != "missing":
                outcomes[r["outcome"]] += int(r["changes"])
    total = sum(outcomes.values())
    text = outcomes["text"]
    shown = sum(v for o, v in outcomes.items() if diffed(o))

    repositories = collections.defaultdict(collections.Counter)
    with open(by_repo, newline="") as f:
        for r in csv.DictReader(f):
            if r["outcome"] != "missing":
                repositories[r["repository"]][r["outcome"]] += int(r["changes"])
    weighted_shown = weighted_total = 0.0
    entirely = 0
    family_repositories = collections.Counter()
    for counts in repositories.values():
        n = sum(counts.values())
        weight = min(1.0, CONTENT_CENSUS_CAP / n)
        d = sum(v for o, v in counts.items() if diffed(o))
        weighted_shown += weight * d
        weighted_total += weight * n
        entirely += d == n
        for outcome in counts:
            if outcome != "text" and diffed(outcome):
                family_repositories[outcome] += 1
        # The table's first and last rows: repositories with a text change, and with a change
        # OmniDiff does not read (binary, or a family's bytes that fail to decode).
        family_repositories["text"] += "text" in counts
        family_repositories["left"] += any(not diffed(o) for o in counts)

    values = {
        "ContentCensusChanges": latex_number(total),
        "ContentCensusRepos": latex_number(len(repositories)),
        "ContentCensusReposEntirely": latex_number(entirely),
        "ContentCensusShownPct": f"{shown / total * 100:.1f}",
        "ContentCensusShownCappedPct": f"{weighted_shown / weighted_total * 100:.1f}",
        "ContentCensusTextPct": f"{text / total * 100:.1f}",
        "ContentCensusFamiliesPct": f"{(shown - text) / total * 100:.1f}",
        "ContentCensusFamilies": latex_number(shown - text),
        "ContentCensusLeftPct": f"{(total - shown) / total * 100:.1f}",
        "ContentCensusText": latex_number(text),
        "ContentCensusLeft": latex_number(total - shown),
        "ContentCensusTextRepos": latex_number(family_repositories["text"]),
        "ContentCensusLeftRepos": latex_number(family_repositories["left"]),
        "ContentCensusCapPerRepo": latex_number(CONTENT_CENSUS_CAP),
    }
    for family, stem in CONTENT_FAMILIES:
        values[f"ContentCensus{stem}"] = latex_number(outcomes[family])
        values[f"ContentCensus{stem}Repos"] = latex_number(family_repositories[family])
    return values


def content_speed(research_dir):
    """Speed per content family: one single-shot `content::diff` per sampled pair, from the bytes
    in memory, decoding included (unpacking, drawing glyphs and pages). DERIVED from
    `data/performance/content_speed/<CONTENT_SPEED_MACHINE>.csv`; only `diffed` rows are timed, as
    in `benchmark_content` itself, and the two pictures the ICO decoder refuses are counted apart.

    source: `make benchmark-content` on the MACHINE block's hardware, 2026-10-06; see
            data/performance/PROVENANCE.md (`content_speed/server.csv`).
    """
    path = os.path.join(
        research_dir, "data", "performance", "content_speed", f"{CONTENT_SPEED_MACHINE}.csv"
    )
    if not os.path.exists(path):
        return {}
    times = collections.defaultdict(list)
    sampled = collections.Counter()
    not_diffed = 0
    with open(path, newline="") as f:
        for r in csv.DictReader(f):
            sampled[r["family"]] += 1
            if r["outcome"] == "diffed":
                times[r["family"]].append(float(r["elapsed_ms"]))
            else:
                not_diffed += 1

    def ms(value):
        return f"{value:.1f}" if value < 100 else latex_number(round(value))

    values = {}
    pooled = []
    for family, stem in CONTENT_FAMILIES:
        t = sorted(times.get(family, []))
        if not t:
            continue
        pooled += t
        values[f"ContentSample{stem}Pairs"] = latex_number(sampled[family])
        values[f"ContentSpeed{stem}Pairs"] = latex_number(len(t))
        values[f"ContentSpeed{stem}PFifty"] = ms(_rank_percentile(t, 50))
        values[f"ContentSpeed{stem}PNinety"] = ms(_rank_percentile(t, 90))
        values[f"ContentSpeed{stem}PNinetyNine"] = ms(_rank_percentile(t, 99))
        values[f"ContentSpeed{stem}UnderHundredPct"] = (
            f"{sum(x < 100 for x in t) / len(t) * 100:.0f}"
        )
        values[f"ContentSpeed{stem}UnderSecondPct"] = (
            f"{sum(x < 1000 for x in t) / len(t) * 100:.0f}"
        )
    pooled.sort()
    if pooled:
        values["ContentSamplePairs"] = latex_number(sum(sampled.values()))
        values["ContentSpeedPairs"] = latex_number(len(pooled))
        values["ContentSpeedNotDiffed"] = not_diffed
        values["ContentSpeedPFifty"] = ms(_rank_percentile(pooled, 50))
        values["ContentSpeedUnderSecondPct"] = (
            f"{sum(x < 1000 for x in pooled) / len(pooled) * 100:.1f}"
        )
    return values


def content_change_size(research_dir):
    """Size of a change to content other than code, per family: the median size of the larger
    file of a sampled pair, and the median share of the content's own units that changed (pixels
    of a picture or cursor, members of a container), over the pairs that have such a count.
    DERIVED from `data/corpus_stats/content_change_size.csv`.

    source: `make measure-content-change-size`, 2026-11-14; see data/corpus_stats/PROVENANCE.md
            ("The size of changes to other content").
    """
    path = os.path.join(research_dir, "data", "corpus_stats", "content_change_size.csv")
    if not os.path.exists(path):
        return {}
    sizes = collections.defaultdict(list)
    shares = collections.defaultdict(list)
    with open(path, newline="") as f:
        for r in csv.DictReader(f):
            sizes[r["family"]].append(max(int(r["before_bytes"]), int(r["after_bytes"])))
            if r["changed_units"] != "" and int(r["total_units"]) > 0:
                shares[r["family"]].append(int(r["changed_units"]) / int(r["total_units"]))
    values = {}
    for family, stem in CONTENT_FAMILIES:
        if not sizes.get(family):
            continue
        size, share = sorted(sizes[family]), sorted(shares.get(family, []))
        values[f"ContentSize{stem}Pairs"] = latex_number(len(size))
        values[f"ContentSize{stem}KbPFifty"] = latex_number(
            round(_rank_percentile(size, 50) / 1000)
        )
        values[f"ContentSize{stem}Counted"] = latex_number(len(share))
        if share:
            values[f"ContentSize{stem}SharePFiftyPct"] = f"{_rank_percentile(share, 50) * 100:.1f}"
            values[f"ContentSize{stem}UnderFivePct"] = (
                f"{sum(x < 0.05 for x in share) / len(share) * 100:.0f}"
            )
    return values


def content_accuracy(research_dir):
    """Accuracy per content family: the engine's verdicts (how much a change changed, on the
    six-level scale of `content::Level`) against the verdicts a human gave on each judged fixture
    in `src/test/data/<family>/`. Perfect is every verdict equal, near-perfect every one within one
    level. DERIVED from `data/quality/content_accuracy.csv`.

    source: `benchmark_content --accuracy-csv`, 2026-11-09; see data/quality/PROVENANCE.md.
    """
    path = os.path.join(research_dir, "data", "quality", "content_accuracy.csv")
    if not os.path.exists(path):
        return {}
    with open(path, newline="") as f:
        rows = list(csv.DictReader(f))
    values = {}

    def tally(stem, subset):
        judged = len(subset)
        perfect = sum(r["perfect"] == "true" for r in subset)
        near = sum(r["near_perfect"] == "true" for r in subset)
        values[f"ContentAcc{stem}Judged"] = latex_number(judged)
        values[f"ContentAcc{stem}Perfect"] = latex_number(perfect)
        values[f"ContentAcc{stem}PerfectPct"] = f"{perfect / judged * 100:.0f}"
        values[f"ContentAcc{stem}NearPerfectPct"] = f"{near / judged * 100:.0f}"

    for family, stem in CONTENT_FAMILIES:
        subset = [r for r in rows if r["family"] == family]
        if subset:
            tally(stem, subset)
    if rows:
        tally("All", rows)
        values["ContentAccVerdicts"] = latex_number(sum(int(r["verdicts"]) for r in rows))
    return values


# The six levels of the content ground truth, weakest first. The first three are strengths of
# "nothing deliberate changed"; the last three are kinds of "something did".
CONTENT_LEVELS = ["invisible", "imperceptible", "artifacts", "edited", "redrawn", "replaced"]
CONTENT_NOTHING_LEVELS = CONTENT_LEVELS[:3]


def content_verdicts(repo_root):
    """How the annotators judged the content changes, from the `human_content.json` files of
    `src/test/data/<family>/`: the level of each judged pair (the part of `verdict` before the
    first `+`; the rest are tags such as `resized`) and of each judged member. DERIVED from the
    ground truth alone - no engine output is read - which is what lets these stand in a research
    answer: every one of these pairs differs in its bytes, so the share judged at one of the
    three "nothing" levels is the share of byte deltas a reader has nothing to see in."""
    pairs = collections.Counter()
    members = collections.Counter()
    for family, _ in CONTENT_FAMILIES:
        pattern = os.path.join(repo_root, "src", "test", "data", family, "*", "human_content.json")
        for path in glob.glob(pattern):
            with open(path) as f:
                judged = json.load(f)
            if not judged.get("verdict"):
                continue
            pairs[judged["verdict"].split("+")[0]] += 1
            for verdict in (judged.get("members") or {}).values():
                if isinstance(verdict, str):
                    members[verdict.split("+")[0]] += 1
    if not pairs:
        return {}

    def pct(part, whole):
        return f"{part / whole * 100:.1f}" if whole else PLACEHOLDER

    total = sum(pairs.values())
    member_total = sum(members.values())
    nothing = sum(pairs[level] for level in CONTENT_NOTHING_LEVELS)
    member_nothing = sum(members[level] for level in CONTENT_NOTHING_LEVELS)
    values = {
        "ContentVerdictPairs": total,
        "ContentVerdictNothing": nothing,
        "ContentVerdictNothingPct": pct(nothing, total),
        "ContentVerdictMembers": member_total,
        "ContentVerdictMembersNothing": member_nothing,
        "ContentVerdictMembersNothingPct": pct(member_nothing, member_total),
    }
    for level in CONTENT_LEVELS:
        values[f"ContentVerdict{level.capitalize()}"] = pairs[level]
        values[f"ContentVerdict{level.capitalize()}Pct"] = pct(pairs[level], total)
    return values


def rendering_accuracy(research_dir):
    """OmniDiff against the ground truth at the two levels the paper's tool section reports, on
    the current corpus, scoped to `PAPER_DATASETS`.

    * Mapping: per fixture of `data/quality/optimal_solutions_benchmark.csv`, whether no visible
      node is mapped differently from the human mapping, and whether at most 1% of them are.
    * Painting: per fixture and graded case of `data/quality/painting_attribution.csv`
      (`painting_failure_census`), whether no byte is painted differently from the hand painting
      (`real_bytes` is zero), and whether at most 1% of the fixture's bytes are. The cases are
      `human_mapping::GradedCase`: `minimal`, `extended`, and `single` for a lone painting that names
      no preset, which both presets have to reproduce.

    DERIVED. Both files are written by the product's own gates, so they follow the corpus; the
    count they are over is emitted beside each rate."""
    datasets = fixture_datasets()
    values = {}
    path = os.path.join(research_dir, "data", "quality", "optimal_solutions_benchmark.csv")
    if os.path.exists(path):
        with open(path, newline="") as f:
            rows = [
                r
                for r in csv.DictReader(f)
                if r["human_unsolved"] == "false" and in_paper_scope(r["solution"], datasets)
            ]
        zero = sum(int(r["visible_mismatches"]) == 0 for r in rows)
        within = sum(float(r["visible_mismatch_pct"]) <= 1.0 for r in rows)
        times = sorted(float(r["elapsed_ms"]) for r in rows)
        values |= {
            "MappingFixtures": latex_number(len(rows)),
            "MappingZeroVisible": latex_number(zero),
            "MappingZeroVisiblePct": f"{zero / len(rows) * 100:.1f}",
            "MappingWithinOne": latex_number(within),
            "MappingWithinOnePct": f"{within / len(rows) * 100:.1f}",
            "MappingUnderHundredMsPct": f"{sum(t < 100 for t in times) / len(times) * 100:.1f}",
        }
    path = os.path.join(research_dir, "data", "quality", "painting_attribution.csv")
    if os.path.exists(path):
        with open(path, newline="") as f:
            rows = [r for r in csv.DictReader(f) if in_paper_scope(r["fixture"], datasets)]
        for case in ("minimal", "extended", "single"):
            of_case = [r for r in rows if r["preset"] == case]
            if not of_case:
                continue
            zero = sum(int(r["real_bytes"]) == 0 for r in of_case)
            within = sum(int(r["real_bytes"]) * 100 <= int(r["total_bytes"]) for r in of_case)
            # What the renderer alone leaves: the human mapping, rendered, against the painting.
            ideal = sum(int(r["renderer_bytes"]) == 0 for r in of_case)
            stem = f"Painting{case.capitalize()}"
            values |= {
                f"{stem}Fixtures": latex_number(len(of_case)),
                f"{stem}Zero": latex_number(zero),
                f"{stem}ZeroPct": f"{zero / len(of_case) * 100:.1f}",
                f"{stem}WithinOne": latex_number(within),
                f"{stem}WithinOnePct": f"{within / len(of_case) * 100:.1f}",
                f"{stem}IdealZero": latex_number(ideal),
                f"{stem}IdealZeroPct": f"{ideal / len(of_case) * 100:.1f}",
            }
    return values


def embedded_fixtures(repo_root):
    """How many of the paper's fixtures carry ground truth for code embedded in a string of
    another language (`src/diff/embedded.rs`): a non-empty `embedded` list in the fixture's
    `human_mapping.json`, each entry a mapping of the decoded string's own AST. DERIVED from those
    files directly, scoped to `PAPER_DATASETS` like every other fixture count here."""
    fixtures = 0
    layers = 0
    languages = set()
    for dataset in PAPER_DATASETS:
        pattern = os.path.join(
            repo_root, "src", "test", "data", "diffs", dataset, "*", "human_mapping.json"
        )
        for path in glob.glob(pattern):
            with open(path) as f:
                embedded = json.load(f).get("embedded") or []
            if embedded:
                fixtures += 1
                layers += len(embedded)
                languages.update(e.get("language") for e in embedded if e.get("language"))
    return {
        "EmbeddedFixtures": fixtures,
        "EmbeddedLayers": layers,
        "EmbeddedLanguages": len(languages),
    }


def build(
    empirical_lines,
    rq1_lines,
    comparison_lines,
    ambiguity_lines,
    rendering_lines,
    shape_lines,
    edit_shape_lines,
    sampling,
    cost,
    concentration,
    robustness,
    robustness_full_values,
    oracle,
    oracle_human,
    content,
    growth_lines,
    preset_lines,
    invariant_lines,
    accuracy,
):
    """Returns the complete variables.tex as a list of lines."""
    out = [
        "% Auto-generated by research/analysis/paper_variables.py. Do not edit by hand.",
        "% Regenerate: (cd research && make paper-variables), or via `make introductory-paper` /",
        "% `make introductory-paper-empirical` in research/, which run it for you.",
        "% papers/introductory-paper/figures/variables.tex is a symlink to this file.",
        "%",
        "% Every number in that paper is a macro defined here - see this script's module doc",
        "% comment for which of these blocks are read back from a measurement artifact and which",
        "% are transcribed with their provenance recorded alongside them.",
        "",
        "% --- Empirical study: corpus size, per-file size percentiles, bytes-AST correlation.",
        "% Generated by analysis/file_stats.py from stats.sqlite; refresh with",
        "% `make measure-file-stats MODE=<tiny|small|full>` then re-run this script.",
    ]

    out += emit_block(
        empirical_lines,
        EMPIRICAL_MACROS,
        "empirical",
        "make measure-file-stats MODE=<mode>",
    )

    out += [
        "",
        "% --- RQ1: whole-tree APTED against a 1-second budget, by artifact category.",
        "% Generated by analysis/apted_only_report.py from data/rq1/; refresh with",
        "% `make apted-budget-report` (fast, existing data) or `make measure-apted-budget` (full re-measurement).",
    ]
    out += emit_block(rq1_lines, RQ_ONE_MACROS, "RQ1", "make apted-budget-report")

    out += [
        "",
        "% --- Per-tool line-level agreement and wall-clock percentiles. Generated by",
        "% analysis/benchmark_other_report.py from data/comparison/benchmark_accuracy.csv",
        "% (accuracy) and benchmark_other.csv (timing); refresh with `make timing-report`",
        "% (fast, existing data), or `make measure-tools-accuracy` / `make measure-tools-timing` to",
        "% re-measure. Rates carry no percent sign; the paper adds \\%.",
    ]
    out += emit_block(
        comparison_lines,
        COMPARISON_MACROS,
        "comparison",
        "make timing-report",
    )

    out += [
        "",
        "% --- RQ3: how often the ground truth itself admits no unique mapping (multi-map groups),",
        "% corpus-wide and per repository list. Generated by analysis/ambiguity_report.py from the",
        "% mapping JSON files themselves; refresh with `make ambiguity-report`. Rates carry no",
        "% percent sign.",
    ]
    out += emit_block(
        ambiguity_lines,
        AMBIGUITY_MACROS,
        "ambiguity",
        "make ambiguity-report",
    )

    out += [
        "",
        "% --- What reaches the reader: the share of AST nodes a rendered diff can display at all,",
        "% and how often the human-painted text ground truth records two correct renderings of one",
        "% change. Generated by analysis/rendering_report.py from the mapping JSON files and",
        "% data/quality/optimal_solutions_benchmark.csv; refresh with `make rendering-report`.",
    ]
    out += emit_block(
        rendering_lines,
        RENDERING_MACROS,
        "rendering",
        "make rendering-report",
    )

    out += [
        "",
        "% --- Change-shape census: how often each shape RQ3 asks about occurs in the ground-truth",
        "% corpus, and how often OmniDiff maps a fixture containing it with zero mismatches.",
        "% Generated by analysis/human_mapping_shapes_report.py from",
        "% data/quality/human_mapping_analysis.csv; refresh with `make shapes-report`.",
    ]
    out += emit_block(shape_lines, SHAPE_MACROS, "change-shape", "make shapes-report")

    out += [
        "",
        "% --- Shape of real-world file edits: how many lines a commit touches, across how many",
        "% files, and what fraction of a file an edit changes. Generated by",
        "% analysis/edit_shape_stats.py from the cloned corpus itself; refresh with",
        "% `make measure-edit-shape MODE=<tiny|small|full>`. Rates carry no percent sign.",
    ]
    out += emit_block(
        edit_shape_lines,
        EDIT_SHAPE_MACROS,
        "measure-edit-shape",
        "make measure-edit-shape MODE=<mode>",
    )

    # Corpus size and node accuracy. NodeMismatches and NodeAccuracyPct are derived here rather
    # than transcribed separately: three independent literals for one measurement can drift apart,
    # and the paper states all three.
    matched = CORPUS["NodesMatched"]
    total = CORPUS["NodesTotal"]
    visible_matched = CORPUS_VISIBLE["VisibleNodesMatched"]
    visible_total = CORPUS_VISIBLE["VisibleNodesTotal"]
    out += [
        "",
        "% --- Ground-truth corpus and AST-node accuracy (AUTHORED - see script's CORPUS block).",
        command("NumFixtures", latex_number(CORPUS["NumFixtures"])),
        command("NumFixtureLanguages", CORPUS["NumFixtureLanguages"]),
        command("NodesMatched", latex_number(matched)),
        command("NodesTotal", latex_number(total)),
        command("NodeMismatches", latex_number(total - matched)),
        command("NodeAccuracyPct", f"{matched / total * 100:.2f}"),
        command("VisibleNodesMatched", latex_number(visible_matched)),
        command("VisibleNodesTotal", latex_number(visible_total)),
        command("VisibleNodeMismatches", latex_number(visible_total - visible_matched)),
        command("VisibleNodeAccuracyPct", f"{visible_matched / visible_total * 100:.2f}"),
        "",
        "% --- Ablation deltas, in mismatches (AUTHORED - see script's ABLATION block). Signed;",
        "% used inside math mode in the paper's table. Positive = disabling the pass hurt accuracy.",
    ]
    out += [command(name, value) for name, value in ABLATION.items()]
    out += [command(name, value) for name, value in ABLATION_VISIBLE.items()]

    out += [
        "",
        "% --- Robustness run over the fixture corpus: no node cap, per-fixture timeout, panic",
        "% isolation (DERIVED from data/performance/robustness_fixtures.csv, scoped to the paper's",
        "% corpus - see `robustness_fixtures`). Refresh with `make measure-robustness-fixtures`.",
    ]
    out += [command(name, value) for name, value in robustness.items()]

    out += [
        "",
        "% Section 8, Robustness on the whole Full corpus: every modified code file in the",
        "% corpus's recent history, no node cap, a 120 s budget and a 6 GB cap per process, with",
        "% every non-completion re-measured on a quiet machine and one commit of each",
        "% memory-killed file re-measured under 24 GB (DERIVED from",
        "% data/performance/robustness_full_summary.json - see `robustness_full`). Refresh with",
        "% measure/overnight_benchmarks.sh then measure/r48_retry_killed.sh; see",
        "% data/performance/PROVENANCE.md.",
    ]
    out += [command(name, value) for name, value in robustness_full_values.items()]

    out += [
        "",
        "% --- The external AST node-mapping oracle (Alikhanifard & Tsantalis, TOSEM 2025),",
        "% Defects4J half: OmniDiff scored against ground truth nobody on this project wrote",
        "% (DERIVED from data/comparison/astdiff_oracle_defects4j.csv - see `astdiff_oracle`).",
        "% Refresh with `make measure-astdiff-oracle`. Their own per-tool figures below are",
        "% transcribed from their paper.",
    ]
    out += [command(name, value) for name, value in oracle.items()]
    out += [command(name, value) for name, value in ORACLE_PUBLISHED.items()]

    out += [
        "",
        "% --- The same oracle, with *our own* hand-authored mapping scored against it instead of",
        "% omnidiff's, over the units solved so far, plus omnidiff over the same units as the",
        "% control (DERIVED from data/comparison/astdiff_oracle_defects4j_human.csv - see",
        "% `astdiff_oracle_human`). Refresh with `make measure-astdiff-oracle-human`.",
    ]
    out += [command(name, value) for name, value in oracle_human.items()]

    out += [
        "",
        "% --- Design targets and fixed descriptive facts (AUTHORED - see script's TARGETS block).",
    ]
    out += [command(name, value) for name, value in TARGETS.items()]

    out += [
        "",
        "% --- Measurement machine (AUTHORED - see script's MACHINE block).",
    ]
    out += [command(name, value) for name, value in MACHINE.items()]
    out += [command(name, value) for name, value in TIMING_MACHINE.items()]

    out += [
        "",
        "% --- Corpus construction: how the fixture corpus was sampled, what was rejected, and what",
        "% survived (DERIVED from src/test/data/sample.csv, the committed record of every sampling",
        "% decision - see `sampling_provenance`). No refresh command: the record is in the",
        "% repository, so these track it on every run of this script.",
    ]
    out += [command(name, value) for name, value in sorted(sampling.items())]

    out += [
        "",
        "% --- Cost comparison: how often the human mapping is costlier than a mapping the harness's",
        "% own matcher found, and how often the two tie at different mappings (DERIVED from",
        "% data/quality/optimal_solutions_benchmark.csv, the same artifact the CORPUS block is",
        "% totalled from - see `cost_preference`). Refresh with the benchmark's --csv run.",
    ]
    out += [command(name, value) for name, value in cost.items()]

    out += [
        "",
        "% --- Why OmniDiff's pooled line rate rises on the common subset: the concentration of its",
        "% mismatches in a few very long fixtures, and the per-fixture reading that does not reorder",
        "% (DERIVED from data/comparison/benchmark_accuracy.csv - see `common_subset_concentration`).",
    ]
    out += [command(name, value) for name, value in concentration.items()]

    out += [
        "",
        "% --- Content other than code: what commits change that is not text (DERIVED from",
        "% data/corpus_stats/change_census.csv - see `change_census`), how much of it OmniDiff",
        "% diffs as text or by content (content_census.csv and content_census_repositories.csv -",
        "% `content_census`), how fast per family (data/performance/content_speed/, the machine",
        "% CONTENT_SPEED_MACHINE names - `content_speed`), how accurate against the judged",
        "% fixtures (data/quality/content_accuracy.csv - `content_accuracy`), and how many code",
        "% fixtures carry ground truth for code inside a string (`embedded_fixtures`), and how",
        "% the annotators judged the content changes (`content_verdicts`).",
    ]
    out += [command(name, value) for name, value in content.items()]

    out += [
        "",
        "% --- The dataset as a living corpus: when each fixture's ground truth and first painting",
        "% were committed, and which fixtures trace to a reported issue. Generated by",
        "% analysis/dataset_growth.py from data/quality/dataset_growth.csv; refresh with",
        "% `make dataset-growth-report` (fast) or `make measure-dataset-growth` (walks git).",
    ]
    out += emit_block(growth_lines, GROWTH_MACROS, "dataset-growth", "make dataset-growth-report")
    out += [
        "",
        "% --- The project the dataset belongs to (AUTHORED - see script's PROJECT block).",
    ]
    out += [command(name, value) for name, value in PROJECT.items()]

    out += [
        "",
        "% --- Minimal against Extended: the three painting cases and what the Extended hand painting",
        "% adds to the Minimal one. Generated by analysis/preset_report.py from the mapping files",
        "% and data/quality/preset_census.csv; refresh with `make preset-report` (fast) or",
        "% `make measure-presets`.",
    ]
    out += emit_block(preset_lines, PRESET_MACROS, "preset", "make preset-report")

    out += [
        "",
        "% --- The ground-truth invariants held against the hand paintings, two edit scripts",
        "% painted as they stand, and two mappings through the renderer. Generated by",
        "% analysis/invariants_report.py from data/quality/invariant_gap_census.csv; refresh with",
        "% `make invariants-report` (fast) or `make measure-invariants`.",
    ]
    out += emit_block(invariant_lines, INVARIANT_MACROS, "invariants", "make invariants-report")
    out += [
        "",
        "% --- The repair of the ground truth's own violations (AUTHORED - INVARIANT_REPAIR).",
    ]
    out += [command(name, value) for name, value in INVARIANT_REPAIR.items()]

    out += [
        "",
        "% --- OmniDiff against the ground truth on the current corpus: fixtures with no visible",
        "% node mapped differently, and fixtures with no byte painted differently, per graded",
        "% case (DERIVED from data/quality/optimal_solutions_benchmark.csv and",
        "% painting_attribution.csv - see `rendering_accuracy`).",
    ]
    out += [command(name, value) for name, value in accuracy.items()]

    return out


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    research_dir = os.path.dirname(here)
    repo_root = os.path.dirname(research_dir)
    plots = os.path.join(research_dir, "plots")
    # plots/ is the single source of truth: papers/introductory-paper/figures/variables.tex is a
    # symlink to this file, so there is exactly one copy and no copy step to keep in sync.
    output_path = os.path.join(plots, "variables.tex")

    empirical, empirical_source = read_generated_block(
        os.path.join(plots, "variables_empirical.tex"),
        output_path,
        EMPIRICAL_MACROS,
        "make measure-file-stats MODE=<mode>",
    )
    rq1, rq1_source = read_generated_block(
        os.path.join(plots, "variables_rq1.tex"),
        output_path,
        RQ_ONE_MACROS,
        "make apted-budget-report",
    )
    comparison, comparison_source = read_generated_block(
        os.path.join(plots, "variables_comparison.tex"),
        output_path,
        COMPARISON_MACROS,
        "make timing-report",
    )
    ambiguity, ambiguity_source = read_generated_block(
        os.path.join(plots, "variables_ambiguity.tex"),
        output_path,
        AMBIGUITY_MACROS,
        "make ambiguity-report",
    )
    rendering, rendering_source = read_generated_block(
        os.path.join(plots, "variables_rendering.tex"),
        output_path,
        RENDERING_MACROS,
        "make rendering-report",
    )
    shapes, shapes_source = read_generated_block(
        os.path.join(plots, "variables_shapes.tex"),
        output_path,
        SHAPE_MACROS,
        "make shapes-report",
    )
    edit_shape, edit_shape_source = read_generated_block(
        os.path.join(plots, "variables_edits.tex"),
        output_path,
        EDIT_SHAPE_MACROS,
        "make measure-edit-shape MODE=<mode>",
    )

    growth, _ = read_generated_block(
        os.path.join(plots, "variables_growth.tex"),
        output_path,
        GROWTH_MACROS,
        "make dataset-growth-report",
    )
    presets, _ = read_generated_block(
        os.path.join(plots, "variables_presets.tex"),
        output_path,
        PRESET_MACROS,
        "make preset-report",
    )
    invariants, _ = read_generated_block(
        os.path.join(plots, "variables_invariants.tex"),
        output_path,
        INVARIANT_MACROS,
        "make invariants-report",
    )

    # \NumFixtures{} (authored, CORPUS), \AmbiguityScored{} and \PaintingScored{} (generated, from
    # the fixture sets ambiguity_report.py and rendering_report.py actually measured) are three
    # names for the corpus size. They agree today and the paper quotes all three; a refresh that
    # moves one and not the others would print two different corpus sizes in one paper, which is
    # exactly the drift this whole file exists to prevent - so say so loudly rather than letting it
    # through.
    def scored_by(lines, macro):
        prefix = "\\newcommand{\\" + macro + "}"
        return next(
            (line.split("}{")[1].rstrip("}") for line in (lines or []) if line.startswith(prefix)),
            None,
        )

    for block, macro, refresh in (
        (ambiguity, "AmbiguityScored", "make ambiguity-report"),
        (rendering, "PaintingScored", "make rendering-report"),
    ):
        scored = scored_by(block, macro)
        if scored is not None and scored != str(CORPUS["NumFixtures"]):
            print(
                f"WARNING: corpus size disagreement - NumFixtures={CORPUS['NumFixtures']} "
                f"(authored) vs {macro}={scored} (generated). Re-run "
                f"`analyze_human_mappings --csv` and `{refresh}`, then update CORPUS."
            )

    # The three names above agreeing proves only that they were generated together - all three go
    # stale as a set, and did: NumFixtures sat at 468 while the corpus grew past 500, so the check
    # passed while the paper printed a number the repository had outgrown. Compare against the
    # corpus on disk, which is the one figure here that cannot be stale.
    #
    # A warning, not an error: a paper is legitimately written against a frozen corpus state, and
    # the measured blocks (NodesMatched, NodesTotal and friends) come from one run that must be
    # refreshed together or not at all. What must not happen is nobody noticing.
    #
    # Scoped to `PAPER_DATASETS`, like every number here: the corpus on disk also holds the
    # hand-written `handmade` fixtures, which the product benchmark scores and the paper does not.
    ground_truth_fixtures = sum(
        len(
            glob.glob(
                os.path.join(
                    repo_root, "src", "test", "data", "diffs", dataset, "*", "human_mapping.json"
                )
            )
        )
        for dataset in PAPER_DATASETS
    )
    if ground_truth_fixtures and ground_truth_fixtures != CORPUS["NumFixtures"]:
        print(
            f"WARNING: NumFixtures={CORPUS['NumFixtures']} (authored) but the corpus on disk now "
            f"holds {ground_truth_fixtures} fixtures with a human_mapping.json. Every CORPUS entry "
            f"comes from one `analyze_human_mappings` run, so refresh them together - re-run it "
            f"and update the whole block - rather than editing NumFixtures alone."
        )

    sampling = sampling_provenance(repo_root)
    if not sampling:
        print("note: no src/test/data/sample.csv; corpus-construction macros will be placeholders")
    cost = cost_preference(research_dir)
    if not cost:
        print(
            "note: no data/quality/optimal_solutions_benchmark.csv; cost-comparison macros will be "
            "placeholders"
        )
    concentration = common_subset_concentration(research_dir)
    if not concentration:
        print(
            "note: no data/comparison/benchmark_accuracy.csv; common-subset concentration macros "
            "will be placeholders"
        )
    else:
        # The subset these are computed over must be the same 262 fixtures the COMPARISON block's
        # \CommonFixtures names, or Section 8 would explain a number Table 4 never printed.
        common_fixtures = scored_by(comparison, "CommonFixtures")
        counted = concentration["CommonExTopKFixtures"] + concentration["CommonTopK"]
        if common_fixtures is not None and common_fixtures != str(counted):
            print(
                f"WARNING: common-subset disagreement - CommonFixtures={common_fixtures} "
                f"(benchmark_other_report.py) vs {counted} counted here. COMMON_SUBSET_TOOLS has "
                f"drifted from that script's PAPER_MACRO_STEMS."
            )

    oracle = astdiff_oracle(research_dir)
    if not oracle:
        print(
            "WARNING: no oracle run found (data/comparison/astdiff_oracle_defects4j.csv) - the "
            "Oracle* macros will be absent. Run `make measure-astdiff-oracle`."
        )

    oracle_human = astdiff_oracle_human(research_dir)
    if not oracle_human:
        print(
            "WARNING: no human-mapping oracle run found "
            "(data/comparison/astdiff_oracle_defects4j_human.csv) - the OracleHuman* macros will "
            "be absent. Run `make measure-astdiff-oracle-human`."
        )

    robustness = robustness_fixtures(research_dir)
    if not robustness:
        print(
            "WARNING: no robustness run found (data/performance/robustness_fixtures.csv) - the "
            "Robustness* macros will be absent. Run `make measure-robustness-fixtures`."
        )

    full = robustness_full(research_dir)
    if not full:
        print(
            "WARNING: no whole-corpus robustness summary found "
            "(data/performance/robustness_full_summary.json) - the RobustnessFull* macros will be "
            "absent. See data/performance/PROVENANCE.md for the run that produces it."
        )

    content = {}
    for name, part in (
        ("change census", change_census(research_dir)),
        ("content census", content_census(research_dir)),
        ("content speed", content_speed(research_dir)),
        ("content change size", content_change_size(research_dir)),
        ("content accuracy", content_accuracy(research_dir)),
    ):
        if not part:
            print(
                f"WARNING: no {name} data found - its Content*/ChangeCensus* macros will be absent."
            )
        content.update(part)
    content.update(embedded_fixtures(repo_root))
    content.update(content_verdicts(repo_root))
    accuracy = rendering_accuracy(research_dir)

    lines = build(
        empirical,
        rq1,
        comparison,
        ambiguity,
        rendering,
        shapes,
        edit_shape,
        sampling,
        cost,
        concentration,
        robustness,
        full,
        oracle,
        oracle_human,
        content,
        growth,
        presets,
        invariants,
        accuracy,
    )

    os.makedirs(os.path.dirname(output_path), exist_ok=True)
    with open(output_path, "w") as f:
        f.write("\n".join(lines) + "\n")

    macro_count = sum(1 for line in lines if line.startswith("\\newcommand"))
    print(
        f"{macro_count} paper variables written to {output_path} "
        f"(empirical block from: {empirical_source}; RQ1 block from: {rq1_source}; "
        f"comparison block from: {comparison_source}; ambiguity block from: {ambiguity_source}; "
        f"rendering block from: {rendering_source}; shape block from: {shapes_source}; "
        f"measure-edit-shape block from: {edit_shape_source})"
    )


if __name__ == "__main__":
    main()
