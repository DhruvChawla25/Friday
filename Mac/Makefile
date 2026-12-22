.PHONY: bump project build test uitest uitest-build lint format check dmg run clean install

XCB = xcodebuild -project Friday.xcodeproj -scheme Friday -destination 'platform=macOS,arch=arm64' -derivedDataPath build/DerivedData
XCB_UI = $(subst -scheme Friday,-scheme FridayUITests,$(XCB))

project:            ## Regenerate Friday.xcodeproj from project.yml
	xcodegen generate

build:              ## Debug build
	$(XCB) build -quiet

test:               ## Run unit tests
	$(XCB) test -quiet

uitest-build:       ## Build the UI tests without running them
	$(XCB_UI) build-for-testing -quiet

uitest:             ## Run the UI tests: takes over the screen and keyboard
	@if [ -z "$$CI" ]; then \
	  echo "⚠ This opens a test copy of Friday and types on your screen for about a minute."; \
	  echo "  Do not touch the mouse or keyboard until it ends."; \
	  if pgrep -xq Friday; then echo "✘ Quit Friday first, then run this again." >&2; exit 1; fi; \
	  printf "Continue? [y/N] "; read -r answer; [ "$$answer" = y ] || exit 1; \
	fi
	$(XCB_UI) test

lint:               ## Check formatting
	xcrun swift-format lint --strict --recursive Friday FridayTests FridayUITests

format:             ## Apply formatting
	xcrun swift-format format --in-place --recursive Friday FridayTests FridayUITests

check: lint test    ## Everything CI runs
	Scripts/check-no-network.sh

dmg:                ## Release build packaged as build/Friday.dmg
	Scripts/build-dmg.sh

install:            ## Build Release, sign with the local identity, install to /Applications
	Scripts/install-local.sh

run: build          ## Build and launch the debug app
	open build/DerivedData/Build/Products/Debug/Friday.app

bump:               ## Bump version: make bump VERSION=x.y.z [DRY=--dry-run]
	Scripts/bump-version.sh $(DRY) $(VERSION)

clean:
	rm -rf build
