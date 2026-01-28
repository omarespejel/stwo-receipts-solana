#!/usr/bin/env bash
set -euo pipefail

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "This setup script is intended for GitHub Codespaces (Linux)."
  exit 1
fi

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

echo "==> Updating OS packages"
sudo apt-get update
sudo apt-get install -y \
  build-essential pkg-config libssl-dev clang cmake protobuf-compiler jq

echo "==> Installing Rust toolchain"
if ! command -v cargo >/dev/null 2>&1; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y
fi
if [[ -f "$HOME/.cargo/env" ]]; then
  # shellcheck disable=SC1090
  source "$HOME/.cargo/env"
fi

echo "==> Installing Node.js (via nvm)"
if ! command -v node >/dev/null 2>&1; then
  if [[ -s /usr/local/share/nvm/nvm.sh ]]; then
    # shellcheck disable=SC1091
    source /usr/local/share/nvm/nvm.sh
  else
    curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.39.7/install.sh | bash
    export NVM_DIR="$HOME/.nvm"
    # shellcheck disable=SC1091
    source "$NVM_DIR/nvm.sh"
  fi
  nvm install --lts
  nvm use --lts
fi

echo "==> Installing Solana CLI (2.3.11)"
need_solana_install=0
if command -v solana >/dev/null 2>&1; then
  solana_version="$(solana --version | cut -d' ' -f2 || true)"
  if [[ "$solana_version" != "2.3.11" ]]; then
    need_solana_install=1
  fi
else
  need_solana_install=1
fi
if [[ "$need_solana_install" == "1" ]]; then
  sh -c "$(curl -sSfL https://release.solana.com/v2.3.11/install)"
fi
export PATH="$HOME/.local/share/solana/install/active_release/bin:$PATH"
if [[ -f "$HOME/.bashrc" ]]; then
  solana_path_line='export PATH="$HOME/.local/share/solana/install/active_release/bin:$PATH"'
  case ":$PATH:" in
    *":$HOME/.local/share/solana/install/active_release/bin:"*) ;;
    *) echo "$solana_path_line" >> "$HOME/.bashrc" ;;
  esac
fi

echo "==> Installing Anchor CLI"
if ! command -v anchor >/dev/null 2>&1; then
  cargo install --git https://github.com/coral-xyz/anchor anchor-cli
fi

echo "==> Installing Light Protocol CLI"
if ! command -v light >/dev/null 2>&1; then
  npm install -g @lightprotocol/zk-compression-cli@beta
fi

echo "==> Installing Scarb (Cairo)"
if ! command -v scarb >/dev/null 2>&1; then
  curl -sSfL https://raw.githubusercontent.com/software-mansion/starkup/master/install.sh | bash
  if [[ -f "$HOME/.bashrc" ]]; then
    # shellcheck disable=SC1090
    source "$HOME/.bashrc"
  fi
  starkup
fi

echo "==> Installing JS dependencies for Anchor program"
cd "$ROOT_DIR/solana/receipt_program"
npm install

echo "==> Done"
cat <<'EOF'
Next steps:
  ./scripts/roundtrip.sh

  cd solana/receipt_program
  anchor build

Light CPI tests (requires Light validator):
  light test-validator --sbf-program \
    Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkgMQi9Z6xCU target/deploy/receipt_program.so
  ANCHOR_PROVIDER_URL=http://127.0.0.1:8899 LIGHT_TEST_VALIDATOR=1 anchor test --skip-local-validator
EOF
