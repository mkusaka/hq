.PHONY: setup build check fmt lint test verify compare

setup:
	sh scripts/setup.sh

build:
	cargo +ohm build --locked

check:
	cargo +ohm check --locked --all-targets

fmt:
	cargo +ohm fmt --all

lint:
	cargo +ohm clippy --locked --all-targets -- -D warnings

test:
	cargo +ohm nextest run --locked

verify: check lint test
	cargo +ohm fmt --all -- --check

compare: build
	RHQ_BIN=target/debug/rhq sh scripts/compare.sh
