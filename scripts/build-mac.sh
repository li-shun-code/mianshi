#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

UNIVERSAL=false
if [[ "${1:-}" == "--universal" ]]; then
  UNIVERSAL=true
fi

echo "==> 检查运行环境 (Node.js / Rust)..."
if ! command -v node >/dev/null 2>&1; then
  echo "错误：未检测到 Node.js，请先安装 Node.js 18+ (https://nodejs.org)"
  exit 1
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "错误：未检测到 Rust 工具链 (cargo)，请先执行："
  echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
  exit 1
fi

echo "==> 安装前端依赖..."
npm install

if [[ "$UNIVERSAL" == true ]]; then
  echo "==> 安装 macOS 通用架构 Rust 目标 (Apple Silicon + Intel)..."
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  echo "==> 构建 macOS Universal 通用安装包 (.app / .dmg)..."
  npm run build:mac:universal
  echo ""
  echo "✅ Universal 构建完成！产物位置："
  echo "   src-tauri/target/universal-apple-darwin/release/bundle/macos/"
  echo "   src-tauri/target/universal-apple-darwin/release/bundle/dmg/"
else
  echo "==> 构建本机架构 macOS 安装包 (.app / .dmg)..."
  npm run build:mac
  echo ""
  echo "✅ 构建完成！产物位置："
  echo "   src-tauri/target/release/bundle/macos/"
  echo "   src-tauri/target/release/bundle/dmg/"
  echo "提示：如需同时兼容 Apple Silicon 和 Intel Mac，可运行 ./scripts/build-mac.sh --universal"
fi
