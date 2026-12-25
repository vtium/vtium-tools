# The checks of vtium-tools, its installation and the files of its releases.
CARGO_DIR := $(or $(CARGO_TARGET_DIR),target)

# The commit of vtium that Cargo.toml pins, and cargo's checkout of it.
VTIUM_REVISION = $(shell sed -n 's/^vtium-term = .*rev = "\([0-9a-f]*\)".*/\1/p' Cargo.toml)
VTIUM_SOURCE = $(shell cargo metadata --locked --format-version 1 | sed -n 's|.*"manifest_path":"\([^"]*\)/crates/vtium-term/Cargo.toml".*|\1|p')

.PHONY: help
help: ## List the targets
	@sed -n 's/^\([a-z-]*\):.*## \(.*\)/  \1\t\2/p' $(MAKEFILE_LIST) | expand -t 22

.PHONY: check fmt clippy deny test adr-check
check: fmt clippy deny test adr-check release-test ## Run every check a pull request needs

fmt: ## Check the format
	cargo fmt --all --check

clippy: ## Check the lints
	cargo clippy --locked --workspace --all-targets -- -D warnings

# cargo-deny at one version, so that the check judges the same way on every
# machine.
DENY_VERSION = 0.20.2
deny: ## Check the license and the source of every crate in Cargo.lock against deny.toml (needs cargo-deny)
	@v=$$(cargo deny --version 2>/dev/null) || v=; [ "$$v" = "cargo-deny $(DENY_VERSION)" ] || { echo "make deny needs cargo-deny $(DENY_VERSION), and this machine has $${v:-no cargo-deny}. Install it with: cargo install --locked cargo-deny@$(DENY_VERSION)" >&2; exit 1; }
	cargo deny --locked --workspace check bans licenses sources

test: ## Run every test
	cargo test --locked --workspace

adr-check: ## Check the decision records
	docs/scripts/adr lint --check

.PHONY: pin
pin: ## Build with another vtium: REVISION=<the full hash of a commit>
	@echo '$(REVISION)' | grep -qxE '[0-9a-f]{40}' || { echo "make pin takes REVISION=<the full hash of a commit of vtium>" >&2; exit 2; }
	sed -i 's/$(VTIUM_REVISION)/$(REVISION)/' Cargo.toml
	cargo metadata --format-version 1 >/dev/null

# The program and the links that are its other names. src/main.rs looks at the
# name it was started by.
PREFIX ?= /usr/local
# The copyright notices of the crates that the program links, whose licenses
# ask that they go with each copy. vtium's tools/vendor/notices writes them,
# and its docstring says what the file holds. A package build has no checkout
# of vtium, so the vendor archive carries the tool. cargo fetch gets the
# crates that a build alone leaves out, and downloads nothing in a package
# build, which has them all.
NOTICES_TOOL = $(or $(wildcard vendor/vtium-notices/notices),$(VTIUM_SOURCE)/tools/vendor/notices)
CRATE_NOTICES = $(CARGO_DIR)/release/crate-notices.txt
.PHONY: build install install-art
build: ## Build vtium-tools for release, with the notices of its crates (needs python3)
	cargo build --locked --release -p vtium-tools
	cargo fetch --quiet --locked --target "$$(rustc --print host-tuple)"
	$(NOTICES_TOOL) write . $(CRATE_NOTICES) vtium-tools

install: ## Install the built vtium-tools under PREFIX, within DESTDIR
	@[ -s '$(CRATE_NOTICES)' ] || { echo "make install: no $(CRATE_NOTICES), the notices of the crates that vtium-tools links. make build writes it" >&2; exit 1; }
	install -Dm755 $(CARGO_DIR)/release/vtium-tools $(DESTDIR)$(PREFIX)/bin/vtium-tools
	ln -sfn vtium-tools $(DESTDIR)$(PREFIX)/bin/vt
	ln -sfn vtium-tools $(DESTDIR)$(PREFIX)/bin/vtium-clipboard
	ln -sfn vtium-tools $(DESTDIR)$(PREFIX)/bin/vticlip
	install -Dm644 -t $(DESTDIR)$(PREFIX)/share/licenses/vtium-tools LICENSE NOTICES $(CRATE_NOTICES)

# What vt art needs for its fonts on a vtium console, which is optional
# (README.md, Packaging). vtium-ansi.conf names the fonts by their paths under
# /usr, so PREFIX does not move these files.
install-art: ## Install the font sets of vt art and their fonts within DESTDIR. PX437=DIR holds the three fonts, LICENSE_FILE=FILE is the font pack's license
	@[ -d '$(PX437)' ] && [ -s '$(LICENSE_FILE)' ] || { echo "make install-art takes PX437=<the folder of the three fonts> and LICENSE_FILE=<the font pack's license>" >&2; exit 2; }
	cd '$(PX437)' && sha256sum --check --strict '$(CURDIR)/packaging/art/fonts.sha256'
	install -Dm644 -t $(DESTDIR)/etc/vtium/fonts/classic packaging/art/*.vtfrit
	install -Dm644 -t $(DESTDIR)/usr/share/vtium/batch.d packaging/art/vtium-ansi.conf
	install -Dm644 -t $(DESTDIR)/usr/share/fonts/vtium $(foreach f,EGA_8x8 EGA_8x14 VGA_8x16,'$(PX437)/Px437_IBM_$(f).ttf')
	install -Dm644 packaging/art/NOTICES.txt $(DESTDIR)/usr/share/licenses/vtium-tools/art-NOTICES.txt
	install -Dm644 '$(LICENSE_FILE)' $(DESTDIR)/usr/share/licenses/vtium-tools/CC-BY-SA-4.0.txt

# The files of a release, and what has to hold before one
# (docs/releasing.md). A name that VERSION does not give holds the commit, so
# that nobody takes a rehearsal's files for a release's.
RELEASE_DIR ?= $(CARGO_DIR)/release-files
.PHONY: release-files release-files-check release-pin release-test
release-files release-files-check: export VTIUM_VENDOR_NAME = vtium-tools
release-files release-files-check: export VTIUM_VENDOR_VERSION = $(VERSION)
release-files release-files-check: VERSION ?= $(shell sed -n 's/^version = "\(.*\)"$$/\1/p' Cargo.toml)+$(shell git rev-parse --short=12 HEAD)
# vtium's own script, which reads tools/vendor/recipe.
release-archive = export VTIUM_SOURCE='$(VTIUM_SOURCE)'; "$$VTIUM_SOURCE/tools/vendor/archive" $(1) '$(RELEASE_DIR)'
release-files: ## Write a release's files for the commit HEAD names into RELEASE_DIR=DIR: the source, the crates it builds with, their list and SHA256SUMS
	$(call release-archive,pack)

release-files-check: release-files ## Write a release's files, check them, and build vtium-tools from them with no network
	$(call release-archive,check)

release-pin: ## Check that Cargo.toml pins the commit of a released vtium
	tools/release/check pin

release-test: ## Test the checks of a release's tag and pin
	tools/release/test
