.PHONY: help context context-cairo context-rust context-solana context-demo \
    format check-format build test test-fast test-solana demo serve-demo \
    install clean

help:
	@echo "Context generation commands:"
	@echo "  make context         - Generate full project context"
	@echo "  make context-cairo   - Generate Cairo context"
	@echo "  make context-rust    - Generate Rust tools context"
	@echo "  make context-solana  - Generate Solana program context"
	@echo "  make context-demo    - Generate demo UI context"
	@echo ""
	@echo "Development commands:"
	@echo "  make build           - Build Cairo executable"
	@echo "  make test            - Run full test suite"
	@echo "  make test-fast       - Run Rust unit tests"
	@echo "  make test-solana     - Run Solana program tests"
	@echo "  make format          - Format Cairo code"
	@echo "  make check-format    - Check Cairo formatting"
	@echo ""
	@echo "Demo commands:"
	@echo "  make demo            - Run hackathon demo flow"
	@echo "  make serve-demo      - Serve demo UI (localhost:8000)"
	@echo ""
	@echo "Setup commands:"
	@echo "  make install         - Install Solana JS dependencies"
	@echo ""
	@echo "Cleanup commands:"
	@echo "  make clean           - Remove build artifacts and context files"

# Context generation
context:
	@echo "Generating full project context..."
	@DATE=$$(date '+%Y-%m-%d_%H-%M-%S_%Z'); \
	OUTPUT_FILE="context-full-$${DATE}.xml"; \
	cp repomix.config.json repomix.config.json.bak && \
	jq ".output.filePath = \"$$OUTPUT_FILE\"" repomix.config.json > repomix.config.json.tmp && \
	mv repomix.config.json.tmp repomix.config.json && \
	(repomix --config repomix.config.json || (mv repomix.config.json.bak repomix.config.json && exit 1)) && \
	mv repomix.config.json.bak repomix.config.json && \
	rm -f repomix.config.json.tmp && \
	echo "[OK] Context written to $$OUTPUT_FILE"

context-cairo:
	@echo "Generating Cairo context..."
	@DATE=$$(date '+%Y-%m-%d_%H-%M-%S_%Z'); \
	OUTPUT_FILE="context-cairo-$${DATE}.xml"; \
	cp repomix.config.json repomix.config.json.bak && \
	jq --arg file "$$OUTPUT_FILE" \
	  '.output.filePath = $$file | .include = ["src/**", "Scarb.toml", "Scarb.lock", "README.md"]' \
	  repomix.config.json > repomix.config.json.tmp && \
	mv repomix.config.json.tmp repomix.config.json && \
	(repomix --config repomix.config.json || (mv repomix.config.json.bak repomix.config.json && exit 1)) && \
	mv repomix.config.json.bak repomix.config.json && \
	rm -f repomix.config.json.tmp && \
	echo "[OK] Context written to $$OUTPUT_FILE"

context-rust:
	@echo "Generating Rust tools context..."
	@DATE=$$(date '+%Y-%m-%d_%H-%M-%S_%Z'); \
	OUTPUT_FILE="context-rust-$${DATE}.xml"; \
	cp repomix.config.json repomix.config.json.bak && \
	jq --arg file "$$OUTPUT_FILE" \
	  '.output.filePath = $$file | .include = ["crates/**", "scripts/**", "README.md"]' \
	  repomix.config.json > repomix.config.json.tmp && \
	mv repomix.config.json.tmp repomix.config.json && \
	(repomix --config repomix.config.json || (mv repomix.config.json.bak repomix.config.json && exit 1)) && \
	mv repomix.config.json.bak repomix.config.json && \
	rm -f repomix.config.json.tmp && \
	echo "[OK] Context written to $$OUTPUT_FILE"

context-solana:
	@echo "Generating Solana program context..."
	@DATE=$$(date '+%Y-%m-%d_%H-%M-%S_%Z'); \
	OUTPUT_FILE="context-solana-$${DATE}.xml"; \
	cp repomix.config.json repomix.config.json.bak && \
	jq --arg file "$$OUTPUT_FILE" \
	  '.output.filePath = $$file | .include = ["solana/**", "README.md"]' \
	  repomix.config.json > repomix.config.json.tmp && \
	mv repomix.config.json.tmp repomix.config.json && \
	(repomix --config repomix.config.json || (mv repomix.config.json.bak repomix.config.json && exit 1)) && \
	mv repomix.config.json.bak repomix.config.json && \
	rm -f repomix.config.json.tmp && \
	echo "[OK] Context written to $$OUTPUT_FILE"

context-demo:
	@echo "Generating demo UI context..."
	@DATE=$$(date '+%Y-%m-%d_%H-%M-%S_%Z'); \
	OUTPUT_FILE="context-demo-$${DATE}.xml"; \
	cp repomix.config.json repomix.config.json.bak && \
	jq --arg file "$$OUTPUT_FILE" \
	  '.output.filePath = $$file | .include = ["demo/**", "scripts/demo.sh", "scripts/serve_demo.sh", "README.md"]' \
	  repomix.config.json > repomix.config.json.tmp && \
	mv repomix.config.json.tmp repomix.config.json && \
	(repomix --config repomix.config.json || (mv repomix.config.json.bak repomix.config.json && exit 1)) && \
	mv repomix.config.json.bak repomix.config.json && \
	rm -f repomix.config.json.tmp && \
	echo "[OK] Context written to $$OUTPUT_FILE"

# Development
build:
	@echo "Building Cairo executable..."
	@scarb build

test:
	@echo "Running full test suite..."
	@./scripts/full_test.sh

test-fast:
	@echo "Running Rust unit tests..."
	@RUSTUP_TOOLCHAIN=stable cargo test -p receipt-cli
	@RUSTUP_TOOLCHAIN=stable cargo test -p receipt-service

test-solana:
	@echo "Running Solana program tests..."
	@cd solana/receipt_program && \
	 COPYFILE_DISABLE=1 COPY_EXTENDED_ATTRIBUTES_DISABLE=1 \
	 anchor test --run tests/receipt_program.ts

format:
	@echo "Formatting Cairo code..."
	@scarb fmt

check-format:
	@echo "Checking Cairo formatting..."
	@scarb fmt --check

# Demo
demo:
	@echo "Running hackathon demo flow..."
	@./scripts/demo.sh

serve-demo:
	@echo "Serving demo UI on http://127.0.0.1:8000..."
	@./scripts/serve_demo.sh

# Setup
install:
	@echo "Installing Solana JS dependencies..."
	@cd solana/receipt_program && npm install

# Cleanup
clean:
	@echo "Cleaning generated files..."
	@rm -f context*.xml
	@rm -f context-*.xml
	@rm -f repomix.config.json.bak
	@rm -f repomix.config.json.tmp
	@rm -rf target
	@rm -rf demo/report.md demo/report.json
	@rm -rf solana/receipt_program/target
	@rm -rf solana/receipt_program/node_modules
	@rm -rf solana/receipt_program/.anchor
	@rm -rf solana/receipt_program/test-ledger
	@echo "[OK] Cleanup complete"
