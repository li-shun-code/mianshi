#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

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

echo "==> 构建 macOS 桌面安装包 (.app / .dmg)..."
npm run tauri build

echo ""
echo "✅ 构建完成！产物位置："
echo "   src-tauri/target/release/bundle/macos/"
echo "   src-tauri/target/release/bundle/dmg/"
