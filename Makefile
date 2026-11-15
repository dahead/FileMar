# Shortcuts for building, checking, installing and packing filemar on Linux. Every target only calls the scripts in
# scripts/ or cargo; the scripts do the work. On Windows use the PowerShell scripts (scripts\build.ps1, test.ps1,
# install.ps1, deploy.ps1) instead.
#
#   make                       this list
#   make build                 release build into publish/ (filemar, filemar-plugin-host, plugins/)
#   make install               build, then install for the current user (~/.local); the plugins that come with
#                              filemar are off, ARGS="--enable-plugins" turns them on
#   make deploy NOTES="..."    public build (fat LTO), then pack publish/ into dist/ (tarball, AppImage if found, update manifest)
#
# Extra options go through ARGS, e.g. `make test ARGS="--release --pull"`, `make deploy ARGS="--deb"`.

SHELL := /usr/bin/env bash
.DEFAULT_GOAL := help

ARGS ?=
NOTES ?=
# The config folder filemar reads plugins from (core store::config_dir): FILEMAR_CONFIG_DIR, else the XDG one.
CONFIG_DIR ?= $(or $(FILEMAR_CONFIG_DIR),$(or $(XDG_CONFIG_HOME),$(HOME)/.config)/filemar)

.PHONY: help build debug run test quick fmt clippy i18n bench bench-baseline install install-system uninstall \
	uninstall-system plugins install-plugins deploy release clean

help: ## this list
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  make %-18s %s\n", $$1, $$2}'

build: ## release build of filemar, its plugin host and its plugins into publish/
	scripts/build.sh

debug: ## debug build (cargo build)
	cargo build

run: ## build and start the release build
	cargo run --release -p filemar

test: ## full check: fmt, clippy, tests, build, self-test in a headless sway (ARGS: --release, --pull, ...)
	scripts/test.sh $(ARGS)

quick: ## fmt, clippy and the tests only
	scripts/test.sh --quick $(ARGS)

fmt: ## format all code
	cargo fmt --all

clippy: ## clippy on all targets
	cargo clippy --all-targets

i18n: ## take new UI texts from the source into the translation catalogs (then translate them in de.po)
	cargo run -q -p filemar-i18n -- update

bench: ## benchmarks compared with this machine's baseline (fails at > 10 % slower)
	scripts/bench.sh

bench-baseline: ## benchmarks stored as this machine's new baseline
	scripts/bench.sh --save-baseline

install: build ## build, then install for the current user (~/.local; ARGS: --enable-plugins)
	publish/install.sh --user $(ARGS)

install-system: ## install publish/ for all users (/usr/local); run `make build` first, then `sudo make install-system`
	@[[ -x publish/filemar ]] || { echo "publish/filemar is missing: run 'make build' first (not as root)" >&2; exit 1; }
	publish/install.sh --system $(ARGS)

uninstall: ## remove the user install (settings stay)
	scripts/install.sh --user --uninstall

uninstall-system: ## remove the system install (as root; settings stay)
	scripts/install.sh --system --uninstall

plugins: ## build and pack filemar's own plugins into dist/plugins/
	python3 scripts/plugins.py build $(ARGS)

install-plugins: ## build the plugins and unpack them into the config folder's plugins/ (CONFIG_DIR=...)
	python3 scripts/plugins.py build --profile release --install "$(CONFIG_DIR)/plugins" $(ARGS)

deploy: ## public build (--dist, fat LTO), then pack publish/ into dist/ (NOTES="text", ARGS: --appimage, --deb)
	scripts/build.sh --dist
	scripts/deploy.sh $(if $(NOTES),--notes "$(NOTES)") $(ARGS)

release: ## release ZIPs of HEAD (or ARGS: <tag>, --tag, --skip-tests, --src-only) into dist/
	scripts/release.sh $(ARGS)

clean: ## remove publish/ and cargo's target/ (the next build compiles GPUI again)
	rm -rf publish
	cargo clean
