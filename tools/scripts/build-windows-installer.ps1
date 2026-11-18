param(
  [string]$OutDir = ""
)
$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$ui = Join-Path $root "apps\desktop\ui"
$desktop = Join-Path $root "apps\desktop"
$release = Join-Path $root "target\release"
if ($OutDir -eq "") { $OutDir = Join-Path $root "dist\windows" }
$version = (Get-Content (Join-Path $desktop "src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json).version
$installer = Join-Path $release "bundle\nsis\rcord_${version}_x64-setup.exe"
$portable = Join-Path $release "rcord.exe"

function Invoke-Step([string]$Name, [string]$Directory, [scriptblock]$Command) {
  Write-Host "==> $Name"
  Push-Location $Directory
  $preference = $ErrorActionPreference
  $ErrorActionPreference = "Continue"
  try {
    $output = & $Command 2>&1 | ForEach-Object {
      if ($_ -is [System.Management.Automation.ErrorRecord]) { $_.Exception.Message } else { "$_" }
    }
    $code = $LASTEXITCODE
  } finally {
    $ErrorActionPreference = $preference
    Pop-Location
  }
  $output | ForEach-Object { Write-Host $_ }
  $text = ($output | Out-String)
  if ($text -match "os error 4551" -or $text -match "\(4551\)" -or $text -match "application control policy" -or $text -match "contr.le d.application") {
    Write-Host ""
    Write-Host "Blocked by the Windows application control policy (error 4551) during: $Name"
    Write-Host "Do not change any security setting. Follow section 10 of ETAT_PROJET.md:"
    Write-Host "  - a freshly linked binary under target\ that is refused: delete only that file and run this script again;"
    Write-Host "  - a refused build script: cargo clean --release -p <crate>, then run this script again;"
    Write-Host "  - a refused makensis.exe or NSIS plugin: delete %LOCALAPPDATA%\tauri\NSIS so that Tauri downloads it again."
    exit 4551
  }
  if ($code -ne 0) {
    throw "$Name failed with exit code $code"
  }
}

if (-not (Get-Command node -ErrorAction SilentlyContinue)) { throw "Node.js is required (node and npm on PATH)" }
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw "Rust is required (cargo on PATH)" }

if (-not (Test-Path (Join-Path $ui "node_modules\@tauri-apps\cli\tauri.js"))) {
  Invoke-Step "npm install" $ui { npm install --no-audit --no-fund }
}
Invoke-Step "vite build" $ui { npm run build }
Invoke-Step "tauri build (release, desktop-gui, NSIS)" $desktop { node (Join-Path $ui "node_modules\@tauri-apps\cli\tauri.js") build --features desktop-gui }

foreach ($artifact in @($portable, $installer)) {
  if (-not (Test-Path $artifact)) { throw "missing build output: $artifact" }
}
New-Item -ItemType Directory -Force $OutDir | Out-Null
Copy-Item $portable (Join-Path $OutDir "rcord.exe") -Force
Copy-Item $installer (Join-Path $OutDir (Split-Path $installer -Leaf)) -Force
Write-Host ""
foreach ($file in Get-ChildItem $OutDir -Filter "*.exe") {
  $hash = (Get-FileHash $file.FullName -Algorithm SHA256).Hash
  $info = $file.VersionInfo
  Write-Host ("{0}  {1:N1} MiB  sha256 {2}" -f $file.Name, ($file.Length / 1MB), $hash)
  Write-Host ("    {0} {1} - {2} - {3}" -f $info.ProductName, $info.FileVersion, $info.CompanyName, $info.LegalCopyright)
}
Write-Host ""
Write-Host "Portable application: $(Join-Path $OutDir 'rcord.exe')"
Write-Host "Installer (current user, no administrator rights, with uninstall.exe): $(Join-Path $OutDir (Split-Path $installer -Leaf))"
Write-Host "The installer is not signed: Windows SmartScreen may warn before running it."
