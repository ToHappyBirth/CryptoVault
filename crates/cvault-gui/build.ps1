# ============================================================
# CryptoVault 构建脚本
# 编译工程 -> 清理缓存 -> 保留发布程序和安装包
# ============================================================

$ErrorActionPreference = "Stop"

$ScriptDir = $PSScriptRoot
$WorkspaceRoot = Split-Path (Split-Path $ScriptDir)
$TargetDir = Join-Path $WorkspaceRoot "target\release"
$DistDir = Join-Path $ScriptDir "dist"

Write-Host "========================================" -ForegroundColor Cyan
Write-Host " CryptoVault 构建脚本" -ForegroundColor Cyan
Write-Host "========================================" -ForegroundColor Cyan
Write-Host "工作目录: $ScriptDir" -ForegroundColor Gray
Write-Host "输出目录: $TargetDir" -ForegroundColor Gray
Write-Host ""

# 步骤 1：安装前端依赖并构建前端
Write-Host "[1/4] 安装前端依赖并构建前端..." -ForegroundColor Yellow
Set-Location $ScriptDir
pnpm install --ignore-scripts
if ($LASTEXITCODE -ne 0) {
    Write-Host "依赖安装失败！" -ForegroundColor Red
    exit 1
}
pnpm build
if ($LASTEXITCODE -ne 0) {
    Write-Host "前端构建失败！" -ForegroundColor Red
    exit 1
}
Write-Host "前端构建完成。" -ForegroundColor Green
Write-Host ""

# 步骤 2：编译 Tauri 项目
Write-Host "[2/4] 编译 Tauri 项目（cargo tauri build）..." -ForegroundColor Yellow
Write-Host "这可能需要几分钟，请耐心等待..." -ForegroundColor Gray
Set-Location $ScriptDir
cargo tauri build
if ($LASTEXITCODE -ne 0) {
    Write-Host "编译失败！" -ForegroundColor Red
    exit 1
}
Write-Host "编译完成。" -ForegroundColor Green
Write-Host ""

# 步骤 3：确认产物存在
Write-Host "[3/4] 确认产物..." -ForegroundColor Yellow

$ExePath = Join-Path $TargetDir "cvault-gui.exe"
$BundleDir = Join-Path $TargetDir "bundle"

if (-not (Test-Path $ExePath)) {
    Write-Host "错误：找不到 $ExePath" -ForegroundColor Red
    exit 1
}

Write-Host "发布程序: $ExePath" -ForegroundColor Green

if (Test-Path $BundleDir) {
    $AllFiles = Get-ChildItem $BundleDir -Recurse -File -ErrorAction SilentlyContinue
    foreach ($f in $AllFiles) {
        Write-Host "安装包: $($f.FullName)" -ForegroundColor Green
    }
} else {
    Write-Host "警告：未找到 bundle 目录" -ForegroundColor Yellow
}
Write-Host ""

# 步骤 4：清理所有构建缓存与中间产物（保留 exe 和安装包）
Write-Host "[4/4] 清理构建缓存与中间产物..." -ForegroundColor Yellow

$Cleaned = @()

# --- Rust/Cargo 构建缓存 ---

# 4a. 清理 target/debug/ 目录（调试构建产物）
$DebugDir = Join-Path $WorkspaceRoot "target\debug"
if (Test-Path $DebugDir) {
    Remove-Item $DebugDir -Recurse -Force
    $Cleaned += "target/debug/"
}

# 4b. 清理 target/release/ 下的缓存子目录（保留 cvault-gui.exe 和 bundle/）
$ReleaseCacheSubdirs = @("build", "deps", "incremental", ".fingerprint", "examples", "generated")
foreach ($sub in $ReleaseCacheSubdirs) {
    $dir = Join-Path $TargetDir $sub
    if (Test-Path $dir) {
        Remove-Item $dir -Recurse -Force
        $Cleaned += "release/$sub/"
    }
}

# 4c. 清理 .cargo-* 锁文件
Get-ChildItem -Path $TargetDir -Filter ".cargo-*" -File -ErrorAction SilentlyContinue |
    Remove-Item -Force
$Cleaned += ".cargo-* 锁文件"

# 4d. 清理 target/release/ 下的中间编译文件（.rlib/.rmeta/.d/.pdb/.exp/.lib）
Get-ChildItem -Path $TargetDir -File -ErrorAction SilentlyContinue |
    Where-Object { @(".rlib", ".rmeta", ".d", ".pdb", ".exp", ".lib") -contains $_.Extension } |
    Remove-Item -Force
$Cleaned += "中间编译文件 (.rlib/.rmeta/.d/.pdb/.exp/.lib)"

# 4e. 清理 target/ 下的临时文件和目录（Cargo.lock 保留）
Get-ChildItem -Path (Join-Path $WorkspaceRoot "target") -Directory -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -notin @("release") } |
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
$Cleaned += "target/ 下其它目录"

# --- Tauri 生成文件 ---

# 4f. 清理 src-tauri/gen/（Tauri 自动生成的代码）
$TauriGenDir = Join-Path $ScriptDir "src-tauri\gen"
if (Test-Path $TauriGenDir) {
    Remove-Item $TauriGenDir -Recurse -Force
    $Cleaned += "src-tauri/gen/"
}

# 4g. 清理 src-tauri/WixTools/（WiX 工具链缓存）
$WixToolsDir = Join-Path $ScriptDir "src-tauri\WixTools"
if (Test-Path $WixToolsDir) {
    Remove-Item $WixToolsDir -Recurse -Force
    $Cleaned += "src-tauri/WixTools/"
}

# --- 前端构建缓存 ---

# 4h. 清理前端 dist/ 目录
if (Test-Path $DistDir) {
    Remove-Item $DistDir -Recurse -Force
    $Cleaned += "dist/"
}

# 4i. 清理 node_modules/.vite（Vite 缓存）
$ViteCache = Join-Path $ScriptDir "node_modules\.vite"
if (Test-Path $ViteCache) {
    Remove-Item $ViteCache -Recurse -Force
    $Cleaned += "node_modules/.vite/"
}

# 4j. 清理 node_modules/.cache（通用缓存）
$NodeCache = Join-Path $ScriptDir "node_modules\.cache"
if (Test-Path $NodeCache) {
    Remove-Item $NodeCache -Recurse -Force
    $Cleaned += "node_modules/.cache/"
}

# 4k. 清理 node_modules/.pnpm-store（pnpm 临时存储）
$PnpmStore = Join-Path $ScriptDir "node_modules\.pnpm-store"
if (Test-Path $PnpmStore) {
    Remove-Item $PnpmStore -Recurse -Force
    $Cleaned += "node_modules/.pnpm-store/"
}

Write-Host "========================================" -ForegroundColor Cyan

# 完成
# echo -n "Q1W2E3R4T5Y6U7I8O9P0[-]=q1w2e3r4t5y6u7i8o9p0[-]=" | md5sum
Write-Host "========================================" -ForegroundColor Cyan
Write-Host " 构建完成！保留的产物：" -ForegroundColor Green
Write-Host "   EXE:  $ExePath" -ForegroundColor White
if (Test-Path $BundleDir) {
    $FinalFiles = Get-ChildItem $BundleDir -Recurse -File -ErrorAction SilentlyContinue
    foreach ($f in $FinalFiles) {
        Write-Host "   安装包: $($f.FullName)" -ForegroundColor White
    }
}
Write-Host "========================================" -ForegroundColor Cyan

# 步骤 5（可选）：清理 node_modules
$NodeModulesDir = Join-Path $ScriptDir "node_modules"
if (Test-Path $NodeModulesDir) {
    Write-Host ""
    Write-Host "是否清理 node_modules？（下次构建需重新 pnpm install）" -ForegroundColor Yellow
    $choice = Read-Host "输入 Y 清理，其它键跳过"
    if ($choice -eq "Y" -or $choice -eq "y") {
        Remove-Item $NodeModulesDir -Recurse -Force
        Write-Host "node_modules 已清理。" -ForegroundColor Green
    } else {
        Write-Host "已跳过 node_modules。" -ForegroundColor Gray
    }
}