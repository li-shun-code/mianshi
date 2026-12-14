@echo off
chcp 65001 >nul
setlocal

cd /d "%~dp0\.."

echo ==^> 检查运行环境 (Node.js / Rust)...
where node >nul 2>nul
if errorlevel 1 (
    echo 错误：未检测到 Node.js，请先安装 Node.js 18+ ^(https://nodejs.org^)
    exit /b 1
)

where cargo >nul 2>nul
if errorlevel 1 (
    echo 错误：未检测到 Rust 工具链 ^(cargo^)，请先安装 rustup ^(https://rustup.rs^) 与 Visual Studio C++ Build Tools
    exit /b 1
)

echo ==^> 安装前端依赖...
call npm install
if errorlevel 1 exit /b 1

echo ==^> 构建 Windows 桌面安装包 (.exe NSIS / .msi)...
call npm run build:win
if errorlevel 1 exit /b 1

echo.
echo 构建完成！产物位置：
echo   src-tauri\target\release\bundle\nsis\
echo   src-tauri\target\release\bundle\msi\
endlocal
