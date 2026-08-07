SOLANA_BIN := $(HOME)/.local/share/solana/install/active_release/bin
export PATH := $(SOLANA_BIN):$(PATH)

.PHONY: test build judge-demo deploy-devnet clean

test:            ## host unit tests + end-to-end runtime test
	cargo test

build:           ## build the deployable SBF program
	cargo build-sbf

judge-demo:      ## one-command demo: tests + runtime proof + build
	./demo.sh

deploy-devnet:   ## deploy to devnet (needs a funded key: solana airdrop 2)
	cargo build-sbf
	solana program deploy target/deploy/loyalty_mesh.so

clean:
	cargo clean
