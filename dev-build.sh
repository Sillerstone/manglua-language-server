#!/usr/bin/env bash
set -euo pipefail

cd tree-sitter-manglua
export PATH="$HOME/.cargo/bin:$PATH"
tree-sitter generate

cd ../manglua-ls
cargo build

cd ../manglua-ls-vscode
bun compile
