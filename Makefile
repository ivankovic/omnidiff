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

# Product-side targets: build, test, install, benchmarks, the quality gate, and release.
#
#   benchmark-   measures omnidiff alone, against src/test/data/ (accuracy and speed in one run).
#   check-       gates that fail CI, each on exactly what a benchmark- target measures. Not in
#                .githooks/pre-push: a slow hook is worse than none.
#   measure-     anything beyond omnidiff alone (other diff tools, the upstream corpus): lives in
#                research/Makefile, never here.
#
# Corpus fetching, sampling, analysis and paper builds are research/'s too
# (`cd research && make <target>`). Nothing here invokes a research/ target.

# One feature set for every local release-binary target, so alternating targets does not re-link
# the fat-LTO binary (cargo fingerprints by feature set; `stats` is a superset of `test-fixtures`).
# CI's quality job overrides it with the smaller set to keep git2/rusqlite out of its cache.
FEATURES ?= stats

# Usage: make benchmark-ablation [OUT_DIR=path]
OUT_DIR ?= research/data/ablation

# Wall-clock figures belong to the machine that measured them, so each registered machine
# (research/data/machines.csv, recognised by its CPU) keeps its own: timing baselines in
# research/data/quality/timing/<machine>.*, content speed in
# research/data/performance/content_speed/<machine>.csv. MACHINE=<name> times a run as that one.
which-machine = python3 scripts/machine.py $(MACHINE)

.PHONY: coverage size-limits test test-quick update-quick-fixtures test-rust test-mapping-site-js test-python test-homebrew build install install-hooks \
	benchmark-quality benchmark-content diff-inventory human-solver lint-python ci benchmark-ablation check-quality \
	update-quality-baseline update-timing-baseline check-painting-attribution update-painting-attribution \
	readme-pictures tui-screenshot test-viewer-js test-showcase-js check-versions deploy-checks deploy-crates \
	deploy-github deploy third-party-notices check-third-party-notices test-graphics test-lazygit \
	test-install lint-shell rpm

# Line coverage of the suite `make test` runs (`--all-features`), with a per-area summary (see
# scripts/coverage_report.py). On demand, not a gate: a threshold teaches touching lines. Rebuilds
# everything instrumented - about ten minutes and 6GB - so it runs `test` first: a coverage number
# over a failing suite measures nothing.
coverage: test
	# `--no-report` never cleans, so without this the numbers only ever climb.
	cargo llvm-cov clean --workspace
	# Otherwise nextest stops at the first failure and the instrumented run is wasted.
	cargo llvm-cov nextest --no-report --release --all-features --no-fail-fast
	cargo llvm-cov report --release --html
	cargo llvm-cov report --release --json --summary-only \
	  | python3 scripts/coverage_report.py --badge research/data/coverage/badge.json
	@echo
	@echo "Browsable report: target/llvm-cov/html/index.html"
	@echo "README badge: commit research/data/coverage/badge.json to publish this number"

# Every test, JS, Python and Rust. `--all-features` because several features gate their own tests.
# Not a substitute for `make ci`, which also proves each feature compiles alone and runs the
# clippy matrix and baseline gates. Release, because the fixture tests run real diffs.
test: test-mapping-site-js test-viewer-js test-showcase-js test-python test-rust test-graphics

# The picture view's graphics detection end to end (scripts/graphics_e2e.py): a real tmux with
# two clients attached, a kitty that answers the graphics query and a terminal that does not, and
# `omnidiff util graphics` typed through each. On the host when tmux is installed, otherwise in
# podman, in the Ubuntu the release binaries are built on.
test-graphics:
	cargo build --bin omnidiff
	@if command -v tmux >/dev/null 2>&1; then \
		python3 scripts/graphics_e2e.py target/debug/omnidiff; \
	else \
		podman run --rm -v "$(CURDIR)":/src:Z -w /src docker.io/library/ubuntu:24.04 sh -c \
			'apt-get update -qq >/dev/null && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq tmux python3 >/dev/null 2>&1 && python3 scripts/graphics_e2e.py target/debug/omnidiff'; \
	fi

# The Rust suite alone, every feature on.
test-rust:
	cargo nextest run --cargo-profile ci --all-features

# The edit loop's suite: every Rust test outside the fixtures but the corpus sweeps, and the
# fixtures src/test/data/quick_fixtures.txt names - the cheapest set that reaches every line the
# whole fixture corpus reaches beyond those tests, one per language at least - plus any fixture
# added since that list was measured (scripts/quick_fixtures_filter.py). Not a gate: `make test`
# and CI run everything.
test-quick:
	@filter=$$(python3 scripts/quick_fixtures_filter.py) || exit 1; \
	cargo nextest run --cargo-profile ci --all-features -E "$$filter"

# Rewrites src/test/data/quick_fixtures.txt from per-test coverage, measured first, at this commit
# and with a clean src/, by `make -C research measure-per-test-coverage` (a systemd unit, about ten
# minutes; start from an empty research/data/coverage/per_test/, keeping its PROVENANCE.md, so
# nothing stale is resumed). Re-run after engine changes; between runs the quick tier picks up new
# fixtures by itself.
update-quick-fixtures:
	cd research && uv run ./analysis/coverage_sets.py --area all quick \
		--write ../src/test/data/quick_fixtures.txt --measured-at $$(git rev-parse --short HEAD)

# The unit tests of research/analysis/ and scripts/, in research/'s uv environment.
# `brew install` and `brew test` of a fresh build through the Homebrew formula (scripts/brew_e2e.py).
# Without Homebrew it runs in the homebrew/brew container, which a binary built against a newer glibc
# than its Ubuntu cannot run; that is reported as a skip here and as a failure in CI.
test-homebrew:
	cargo build --locked --profile ci --bin omnidiff
	python3 scripts/brew_e2e.py --binary target/ci/omnidiff

# OmniDiff as lazygit's diff renderer, end to end (scripts/lazygit_e2e/run.py): the real lazygit
# in tmux in podman, typed into as a user would, beside git's own diff and delta. Builds omnidiff
# in the container from OMNIDIFF_SRC (default: this checkout), mounted read-only. Not part of
# `make test`: it needs podman and the network for the image's first build.
OMNIDIFF_SRC ?= $(CURDIR)
test-lazygit:
	python3 scripts/lazygit_e2e/run.py --omnidiff-src "$(OMNIDIFF_SRC)" $(LAZYGIT_E2E_ARGS)

# The one-line installer (packaging/install.sh), end to end (scripts/install_e2e.py): run as
# `curl | sh` delivers it in containers of Debian, Ubuntu, Alpine, Fedora and Arch, with and
# without a terminal to ask about the apt repository's signing key. Installs the released
# omnidiff, not this checkout's. Not part of `make test`: it needs podman and the network.
test-install:
	python3 scripts/install_e2e.py $(INSTALL_E2E_ARGS)

# shellcheck over the installer, as POSIX sh, and over the RPM build script, as bash. From
# PATH, else from its container image.
lint-shell:
	@if command -v shellcheck >/dev/null 2>&1; then \
		shellcheck --shell=sh packaging/install.sh; \
		shellcheck --shell=bash scripts/build_rpm.sh; \
	elif command -v podman >/dev/null 2>&1; then \
		podman run --rm -v "$(CURDIR)/packaging:/mnt:ro" docker.io/koalaman/shellcheck:stable \
			--shell=sh /mnt/install.sh; \
		podman run --rm -v "$(CURDIR)/scripts:/mnt:ro" docker.io/koalaman/shellcheck:stable \
			--shell=bash /mnt/build_rpm.sh; \
	else \
		echo "make lint-shell needs shellcheck (or podman, to run its image)" >&2; exit 1; \
	fi

# The EL 10 RPM (RHEL 10 / Rocky Linux 10 / AlmaLinux 10), built the way release.yml's rpm job
# builds it: scripts/build_rpm.sh inside a Rocky Linux 10 container, so the package's automatic
# Requires stop at EL 10's glibc 2.39 rather than the host's - this host's glibc is newer, and
# a binary linked against it would not install on EL 10. Rust and the cargo caches persist in
# the omnidiff-rpm-home volume between runs, and CARGO_TARGET_DIR points into that volume so
# container and host artifacts never share a target dir. The package lands in
# target/rpm-dist/. Needs podman and the network for the image's first pull.
rpm:
	@command -v podman >/dev/null 2>&1 || { echo "make rpm needs podman" >&2; exit 1; }
	podman run --rm -v "$(CURDIR)":/src:Z -w /src -v omnidiff-rpm-home:/root \
		-e CARGO_TARGET_DIR=/root/target \
		docker.io/rockylinux:10 bash scripts/build_rpm.sh

test-python:
	cd research && uv run pytest -q

# The mapping site's JS (assets/mapping_site/): embedded via include_str!, so Rust never runs it.
# Covers the logic under the DOM wiring, including the node paths that must agree with
# `helper::path_for_node`.
test-mapping-site-js:
	node assets/mapping_site/index.test.js
	node assets/mapping_site/viewer.test.js
	node assets/mapping_site/reviewed.test.js

# The showcase viewer's logic (assets/viewer/model.js), ported from the TUI and pinned to it test
# by test; its only coverage, since Rust only embeds it.
test-viewer-js:
	node assets/viewer/model.test.js

# The GitHub Pages showcase shim (assets/showcase/showcase.js); Rust only embeds it.
test-showcase-js:
	node assets/showcase/showcase.test.js

# $(FEATURES) because the research targets built on this run stats-gated binaries.
build:
	cargo build --release --features $(FEATURES)

# Installs this working tree, uncommitted changes included, over whatever `omnidiff` is on PATH.
install:
	cargo install --path . --force

# One-time per clone: makes git use the checked-in .githooks/ (the fast subset of CI).
install-hooks:
	git config core.hooksPath .githooks
	@echo "hooks enabled (git config core.hooksPath .githooks):"
	@echo "  pre-commit - formats the Rust and Python a commit stages (cargo fmt / ruff format),"
	@echo "               re-staging only files with no further unstaged changes, and regenerates"
	@echo "               src/test/data/diffs.csv when a commit touches the fixture corpus, so the"
	@echo "               checked-in inventory never goes stale (.githooks/pre-commit)"
	@echo "  pre-push   - fmt + clippy + ruff + site JS tests, CI's fast subset (.githooks/pre-push)"

# Scores diff accuracy and speed against the hand-authored ground truth in src/test/data/.
benchmark-quality:
	$(BENCH_QUALITY) --csv

# Speed and accuracy of content diffs per family, src/test/README.md's figures for content other than code.
# Times the samples under src/test/data/samples/ (git-ignored: sample_test_diffs --content, then
# materialize_test_diffs) and writes research/data/performance/content_speed/<machine>.csv.
benchmark-content:
	@machine=$$($(which-machine)) || exit 1; \
	echo "Timing content on $$machine"; \
	cargo run --release --features $(FEATURES) --bin benchmark_content -- \
		--csv research/data/performance/content_speed/$$machine.csv

# How large an input each language's diff handles - lines, nesting depth, line width, token
# length - each pair grown until the diff crashes, times out (60 s), runs out of memory (4 GiB) or
# misses its one change, then bisected. Every probe in target/size_limits.csv, a summary on stdout.
# `cargo test --features test-fixtures --test size_limits` checks the fixed sizes every language
# must pass. ARGS passes options through, e.g. ARGS="--language YAML --axis lines".
size-limits:
	cargo build --release --features $(FEATURES) --bin omnidiff --bin size_limits
	target/release/size_limits search --csv target/size_limits.csv $(ARGS)

# Regenerates the checked-in src/test/data/diffs.csv fixture inventory; re-run after changing
# fixtures or their ground truths.
diff-inventory:
	cargo run --profile ci --features $(FEATURES) --bin diff_inventory

# Opens human_solver, the TUI that builds the ground truth under src/test/data/diffs/; `O` lists
# the sampled candidates in src/test/data/samples/. CASE=<fixture> opens that fixture directly.
human-solver:
	cargo run --release --features $(FEATURES) --bin human_solver -- $(CASE)

# The README's screencast, assets/omnidiff-tour.gif, recorded from the showcase page itself in a
# headless browser (scripts/showcase_shots/run.py): the showcase is baked, opened in Playwright's
# Chromium in a podman container, and its screens saved, so the screencast cannot drift from the
# page or, through it, from the product. It is a code change as Unix diff and as OmniDiff read it,
# then a PDF, a font, a picture and an archive in the viewer, and the plain-text report. Committed,
# so it resolves on crates.io; re-run after viewer or painting changes. Needs podman, research/'s
# uv environment, and the network for the image's first build.
readme-pictures:
	cd research && uv run python ../scripts/showcase_shots/run.py

# A picture of the terminal viewer itself on a code pair, which the showcase does not have (it
# shows code in the viewer's browser port): drawn by the TUI's own widgets into an offscreen
# terminal (render_tui_screenshot) and rasterized by scripts/render_tui_screenshot.py. Not one of
# the README's pictures; writes OUT. Needs research/'s uv environment.
TUI_SCREENSHOT_CASE ?= handmade/python-refactoring
tui-screenshot:
	@test -n "$(OUT)" || { echo "usage: make tui-screenshot OUT=<file.png>"; exit 2; }
	@tmp=$$(mktemp -d) && trap 'rm -rf "$$tmp"' EXIT; \
	dir=src/test/data/diffs/$(TUI_SCREENSHOT_CASE) && \
	cargo run --release --features $(FEATURES) --bin render_tui_screenshot -- \
		"$$dir"/before.* "$$dir"/after.* --out "$$tmp/still.json" && \
	cd research && uv run python ../scripts/render_tui_screenshot.py \
		--still "$$tmp/still.json" --out "$(abspath $(OUT))"

# Regenerates THIRD-PARTY-NOTICES.md, the licenses of every crate the product binary links, from
# Cargo.lock (cargo-about, `cargo install cargo-about --features cli`). Ships beside the binary in
# every distribution and is what LICENSE-COMMERCIAL's third-party clause points at, so
# `check-third-party-notices` fails CI when a dependency change is not reflected here.
NOTICES_CONFIG := packaging/notices/about.toml
NOTICES_TEMPLATE := packaging/notices/third-party-notices.hbs
third-party-notices:
	cargo about generate -c $(NOTICES_CONFIG) $(NOTICES_TEMPLATE) -o THIRD-PARTY-NOTICES.md

check-third-party-notices:
	@tmp=$$(mktemp) && trap 'rm -f "$$tmp"' EXIT; \
	cargo about generate -c $(NOTICES_CONFIG) $(NOTICES_TEMPLATE) -o "$$tmp" && \
	if ! diff -q "$$tmp" THIRD-PARTY-NOTICES.md >/dev/null; then \
		echo "THIRD-PARTY-NOTICES.md is stale against Cargo.lock: run \`make third-party-notices\` and commit it" >&2; \
		diff "$$tmp" THIRD-PARTY-NOTICES.md | head -20 >&2; \
		exit 1; \
	fi; \
	echo "THIRD-PARTY-NOTICES.md is up to date"

# Lints and format-checks all Python (research/, scripts/, assets/) with the rules pinned in
# ruff.toml, the same set the hook and CI lint.
lint-python:
	@command -v ruff >/dev/null 2>&1 || { \
		echo "make lint-python needs \`ruff\` on PATH, which CI installs for itself." >&2; \
		echo "Install it for every repository under your user, at the version ci.yml pins:" >&2; \
		echo "    uv tool install ruff@$(RUFF_VERSION)" >&2; \
		echo "(or work inside \`nix develop\`, whose devShell already has it)" >&2; \
		exit 1; \
	}
	ruff check $(PYTHON_DIRS)
	ruff format --check $(PYTHON_DIRS)

# The version ci.yml pins ruff to, only for the message above: CI's copy decides a push. A
# research/tests/ test fails if this or CONTRIBUTING.md disagree with ci.yml.
RUFF_VERSION := 0.16.4

PYTHON_DIRS := research scripts assets

# Runs every command .github/workflows/ci.yml runs, read from ci.yml so it cannot drift; minutes,
# not seconds. `python3 scripts/ci_local.py --list` shows the jobs, `--job <id>` runs one.
ci:
	python3 scripts/ci_local.py

# Re-runs benchmark-quality with individual solver passes disabled, to see what each is worth.
#
# Usage: make benchmark-ablation [OUT_DIR=path]  (default: research/data/ablation)
benchmark-ablation:
	FEATURES=$(FEATURES) ./scripts/ablation_study.sh $(OUT_DIR)

QUALITY_BASELINE := research/data/quality/quality_baseline.csv
TIMING_DIR := research/data/quality/timing
BENCH_OUTPUT := target/benchmark_optimal_output.txt
# The one invocation behind benchmark-quality, check-quality and update-quality-baseline.
BENCH_QUALITY := cargo run --release --features $(FEATURES) --bin benchmark_optimal_solutions --
# The "Runtime: N ms/fixture" figure out of $(BENCH_OUTPUT), as a number.
extract-ms = grep -oE '[0-9.]+ms/fixture' $(BENCH_OUTPUT) | grep -oE '[0-9.]+'

# The quality gate: CI runs it on every push, deploy before tagging.
#
# Accuracy is compared per fixture, never aggregated: the corpus grows toward hard cases, so any
# aggregate reads new data as a regression. Fixtures without a baseline row pass. Runtime only warns
# (>2x), and only against this machine's own timing baseline: a CI runner or an unregistered
# machine has none, and skips the comparison.
#
# bash with `pipefail`, or the `| tee` would report tee's status and a red gate would pass (dash has
# no pipefail). `mkdir -p` first: tee opens its file at once and would lose the race with cargo
# creating target/ on a clean checkout, such as a CI cache miss.
check-quality: SHELL := /bin/bash
check-quality: .SHELLFLAGS := -o pipefail -c
check-quality:
	@mkdir -p $(dir $(BENCH_OUTPUT))
	@machine=$$($(which-machine)) || machine=; \
	timing=; \
	if [ -n "$$machine" ] && [ -f $(TIMING_DIR)/$$machine.csv ]; then \
		timing="--compare-timing $(TIMING_DIR)/$$machine.csv"; \
	fi; \
	echo "$(BENCH_QUALITY) --compare $(QUALITY_BASELINE) $$timing"; \
	$(BENCH_QUALITY) --compare $(QUALITY_BASELINE) $$timing | tee $(BENCH_OUTPUT) || exit 1; \
	ms=$$($(extract-ms)); \
	echo ""; \
	if [ -z "$$timing" ]; then \
		echo "Runtime: $$ms ms/fixture (no timing baseline for this machine: not compared)"; \
		exit 0; \
	fi; \
	baseline_ms=$$(grep '^MS_PER_FIXTURE=' $(TIMING_DIR)/$$machine.txt | cut -d= -f2); \
	echo "Runtime: $$ms ms/fixture (baseline on $$machine: $$baseline_ms)"; \
	over_2x=$$(awk -v ms="$$ms" -v base="$$baseline_ms" 'BEGIN { print (ms > base * 2) ? 1 : 0 }'); \
	if [ "$$over_2x" = "1" ]; then \
		echo "warning: runtime is more than 2x the baseline ($$ms ms/fixture vs $$baseline_ms ms/fixture) - investigate before deploying" >&2; \
	fi

# The painting gate and its baseline, per (fixture, preset) in painting_attribution.csv, never
# pooled. Unlike check-quality's, this baseline is a measurement: improving a painting or a mapping
# moves it legitimately, so re-run update-painting-attribution and name the ground truth that changed.
# A move with no such change is a regression.
check-painting-attribution:
	PAINTING_ATTRIBUTION_CHECK=1 cargo test --profile ci --lib --features test-fixtures \
		painting_failure_census -- --ignored --nocapture

update-painting-attribution:
	cargo test --profile ci --lib --features test-fixtures \
		painting_failure_census -- --ignored --nocapture

# Rewrites the accuracy baseline and this machine's timing baseline; never done by `deploy`. A test
# pins the accuracy columns to the `src/test/fixtures/` stubs' limits, so this cannot re-baseline an
# accuracy regression away. Not gated on check-quality, which is red exactly after a reviewed
# trade-off this exists for. Needs a registered machine, so no timing lands in another's files.
update-quality-baseline: SHELL := /bin/bash
update-quality-baseline: .SHELLFLAGS := -o pipefail -c
update-quality-baseline:
	@mkdir -p $(dir $(BENCH_OUTPUT)) $(TIMING_DIR)
	@machine=$$($(which-machine)) || exit 1; \
	$(BENCH_QUALITY) --write-baseline $(QUALITY_BASELINE) \
		--write-timing $(TIMING_DIR)/$$machine.csv | tee $(BENCH_OUTPUT) || exit 1; \
	$(write-runtime-baseline)

# Rewrites this machine's timing baseline alone, the accuracy baseline untouched: for a machine
# timed for the first time, or after a change that moved only the speed.
update-timing-baseline: SHELL := /bin/bash
update-timing-baseline: .SHELLFLAGS := -o pipefail -c
update-timing-baseline:
	@mkdir -p $(dir $(BENCH_OUTPUT)) $(TIMING_DIR)
	@machine=$$($(which-machine)) || exit 1; \
	$(BENCH_QUALITY) --write-timing $(TIMING_DIR)/$$machine.csv | tee $(BENCH_OUTPUT) || exit 1; \
	$(write-runtime-baseline)

# The tail of both update- recipes, with `$$machine` set: $(BENCH_OUTPUT)'s ms/fixture, written as
# the machine's runtime baseline.
write-runtime-baseline = \
	ms=$$($(extract-ms)); \
	{ \
		echo "\# Runtime baseline for \`make check-quality\` on $$machine - see Makefile."; \
		echo "\#"; \
		echo "\# MS_PER_FIXTURE: benchmark_optimal_solutions' own \"Runtime: ... ms/fixture\" line: the diffs"; \
		echo "\# alone, timed one at a time after the parallel grading pass."; \
		echo "\# Informational only: a >2x jump warns, it never fails a deploy. Compared only on the"; \
		echo "\# machine that recorded it, since wall-clock time varies by machine far more than any"; \
		echo "\# real regression would. Per-fixture times are in $$machine.csv beside this file."; \
		echo "\#"; \
		echo "\# The accuracy gate does NOT live here. It is per-fixture, in ../quality_baseline.csv,"; \
		echo "\# because no single number over a corpus that keeps gaining hard fixtures can tell a"; \
		echo "\# real regression apart from new data - measured, see the quality-gate section in"; \
		echo "\# src/bin/benchmark_optimal_solutions.rs."; \
		echo "MS_PER_FIXTURE=$$ms"; \
	} > $(TIMING_DIR)/$$machine.txt; \
	echo "Updated $(TIMING_DIR)/$$machine.csv and $$machine.txt (MS_PER_FIXTURE=$$ms)"

# Every packaging recipe names the version Cargo.toml does - see scripts/check_version_sync.py for
# which files repeat it by hand. Part of deploy-checks and of CI's python job.
check-versions:
	python3 scripts/check_version_sync.py

# Shared preconditions for deploy-crates/deploy-github: clean tree, HEAD at origin/main,
# check-versions and check-quality. A prerequisite rather than `$(MAKE)`, so `make deploy` runs it
# once.
deploy-checks:
	@if [ -n "$$(git status --porcelain)" ]; then \
		echo "error: working tree is dirty - commit or stash before deploying" >&2; \
		exit 1; \
	fi
	git fetch origin main
	@if [ "$$(git rev-parse HEAD)" != "$$(git rev-parse origin/main)" ]; then \
		echo "error: HEAD does not match origin/main - push your commits first" >&2; \
		exit 1; \
	fi
	$(MAKE) check-versions
	$(MAKE) check-quality

# Publishes to crates.io. `--locked` publishes exactly the resolution check-quality ran against.
deploy-crates: deploy-checks
	cargo publish --locked

# Tags v<version> and pushes it; release.yml then builds and attaches the binaries.
deploy-github: deploy-checks
	$(eval VERSION := $(shell grep -m1 '^version = ' Cargo.toml | sed -E 's/version = "(.*)"/\1/'))
	@echo "Tagging and pushing v$(VERSION)..."
	git tag v$(VERSION)
	git push origin v$(VERSION)

# crates.io first: a publish can never be undone, a tag and a Release can. Prerequisites run in
# order (without -j).
deploy: deploy-crates deploy-github

