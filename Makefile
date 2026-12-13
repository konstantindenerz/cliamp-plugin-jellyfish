.PHONY: build test check install

build:
	cliamp plugins build .

test:
	cargo fmt --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked

check: test build
	cliamp plugins check jellyfish.wasm
	cliamp plugins test jellyfish.wasm

install: check
	cliamp plugins install ./jellyfish.wasm
