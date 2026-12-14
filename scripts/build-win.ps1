$ErrorActionPreference = "Stop"

Set-Location (Join-Path $PSScriptRoot "..")

Write-Host "==> 检查运行环境 (Node.js / Rust)..." -ForegroundColor Cyan
if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
    Write-Error "未检测到 Node.js，请先安装 Node.js 18+ (https://nodejs.org)"
    exit 1
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error "未检测到 Rust 工具链 (cargo)，请先安装 rustup (https://rustup.rs) 与 Visual Studio C++ Build Tools"
    exit 1
}

Write-Host "==> 安装前端依赖..." -ForegroundColor Cyan
npm install

Write-Host "==> 构建 Windows 桌面安装包 (.exe NSIS / .msi)..." -ForegroundColor Cyan
npm run tauri build

Write-Host ""
Write-Host "构建完成！产物位置：" -ForegroundColor Green
Write-Host "  src-tauri\target\release\bundle\nsis\"
Write-Host "  src-tauri\target\release\bundle\msi\"
