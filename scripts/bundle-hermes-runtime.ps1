#Requires -Version 5.1
<#
.SYNOPSIS
  Bundle portable Python 3.11 + NousResearch hermes-agent[acp] into src-tauri/resources/hermes-runtime
  for offline-ready Tauri desktop packaging.
#>
param(
  [string]$HermesVersion = "",
  [string]$OutputDir = "",
  [switch]$DevMode
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
if ([string]::IsNullOrWhiteSpace($OutputDir)) {
  if ($DevMode) {
    $OutputDir = Join-Path $RepoRoot ".hermes-runtime"
  } else {
    $OutputDir = Join-Path $RepoRoot "src-tauri\resources\hermes-runtime"
  }
}

$VenvDir = Join-Path $OutputDir "venv"
$PythonCacheDir = Join-Path $OutputDir "python"

Write-Host "[ls-agent] Bundling Hermes Agent offline runtime into: $OutputDir"
if (-not (Get-Command uv -ErrorAction SilentlyContinue)) {
  throw "uv is required to build the offline Hermes runtime. Install via: pip install uv"
}

New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
New-Item -ItemType Directory -Force -Path $PythonCacheDir | Out-Null

$env:UV_PYTHON_INSTALL_DIR = $PythonCacheDir
uv python install 3.11
uv venv $VenvDir --python 3.11 --relocatable

$PkgSpec = if ([string]::IsNullOrWhiteSpace($HermesVersion)) {
  "hermes-agent[acp]"
} else {
  "hermes-agent[acp]==$HermesVersion"
}

uv pip install --python (Join-Path $VenvDir "Scripts\python.exe") $PkgSpec

$AcpBin = Join-Path $VenvDir "Scripts\hermes-acp.exe"
if (-not (Test-Path $AcpBin)) {
  Write-Warning "hermes-acp.exe not found in Scripts; runtime will fall back to python.exe -m acp_adapter.entry"
} else {
  Write-Host "[ls-agent] Verified bundled executable: $AcpBin"
}

Write-Host "[ls-agent] Offline Hermes runtime ready."
