param(
  [switch]$Check,
  [switch]$NoBuild,
  [switch]$NoNex,
  [int]$Port = 8080,
  [string]$PublicHost = "127.0.0.1",
  [string]$DataDir = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if ($DataDir) { $data = [System.IO.Path]::GetFullPath($DataDir) } else { $data = Join-Path $root "data" }
$secretsFile = Join-Path $data "dev-secrets.env"
$secretNames = @("RCORD_TOTP_SECRET", "RCORD_VOICE_TOKEN_SECRET", "RCORD_ATTACHMENT_URL_SECRET", "RCORD_METRICS_TOKEN", "RCORD_OAUTH_ENC_KEY")
$serverExe = Join-Path $root "target\debug\rcord-server.exe"
$voiceExe = Join-Path $root "target\debug\rcord-voice.exe"
$uiDist = Join-Path $root "apps\desktop\ui\dist"
$nexScript = Join-Path $root "bots\nex-rcord\run-nex.ps1"

function New-DevSecret {
  $bytes = New-Object byte[] 32
  $generator = [System.Security.Cryptography.RandomNumberGenerator]::Create()
  try { $generator.GetBytes($bytes) } finally { $generator.Dispose() }
  -join ($bytes | ForEach-Object { $_.ToString("x2") })
}

function Get-DevSecrets {
  $stored = @{}
  if (Test-Path $secretsFile) {
    foreach ($line in Get-Content $secretsFile) {
      if ($line -match '^([A-Z_]+)=(\S+)$') { $stored[$Matches[1]] = $Matches[2] }
    }
  }
  $missing = @($secretNames | Where-Object { -not $stored.ContainsKey($_) })
  if ($missing.Count -gt 0) {
    foreach ($name in $missing) { $stored[$name] = New-DevSecret }
    New-Item -ItemType Directory -Force $data | Out-Null
    $secretNames | ForEach-Object { "$_=$($stored[$_])" } | Set-Content -Encoding ascii $secretsFile
    Write-Host "Wrote development secrets to $secretsFile. Keep this file: RCORD_TOTP_SECRET seals the TOTP secrets of $data\rcord.db, which then refuses to start without it."
  }
  $chosen = @{}
  foreach ($name in $secretNames) {
    $current = [Environment]::GetEnvironmentVariable($name)
    if ([string]::IsNullOrWhiteSpace($current)) { $chosen[$name] = $stored[$name] } else { $chosen[$name] = $current }
  }
  $chosen
}

function Stop-Started($processes) {
  foreach ($process in $processes) {
    if ($process -and -not $process.HasExited) {
      Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
      $process.WaitForExit(5000) | Out-Null
    }
  }
}

$cleaner = Join-Path $PSScriptRoot "clean-target.ps1"
if (Test-Path $cleaner) {
  try {
    & $cleaner -TriggerGB 20 -MaxSizeGB 15
  } catch {
    Write-Host "clean-target could not run ($_); rcord starts anyway."
  }
}

if (-not $NoBuild) {
  Push-Location $root
  try {
    cargo build -p rcord-server -p rcord-voice
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE (on error 4551, follow section 10 of ETAT_PROJET.md, never change a security setting)" }
  } finally {
    Pop-Location
  }
}
foreach ($exe in @($serverExe, $voiceExe)) {
  if (-not (Test-Path $exe)) { throw "$exe is missing: run without -NoBuild" }
}

$secrets = Get-DevSecrets
$withNex = -not $NoNex
if ($withNex -and (Test-Path $nexScript)) {
  & $nexScript -Prepare
  if ($LASTEXITCODE -ne 0) { Write-Host "Nex, the official bot, could not be prepared: rcord-server still tries to start it with the system Python (use -NoNex to skip it)." }
}
New-Item -ItemType Directory -Force (Join-Path $data "attachments") | Out-Null
$uiDir = ""
if (Test-Path (Join-Path $uiDist "index.html")) { $uiDir = $uiDist }
$settings = [ordered]@{
  RCORD_HTTP_BIND = "127.0.0.1:$Port"
  RCORD_ALLOWED_ORIGINS = ""
  RCORD_TRUSTED_PROXIES = ""
  RCORD_PROXY_SECRET = ""
  RCORD_UI_DIR = $uiDir
  DATABASE_URL = "sqlite://" + ($data -replace '\\', '/') + "/rcord.db?mode=rwc"
  RCORD_DATA_DIR = $data
  RCORD_ATTACHMENT_DIR = Join-Path $data "attachments"
  RCORD_VOICE_BIND = "0.0.0.0:50000"
  RCORD_VOICE_CONTROL_BIND = "127.0.0.1:50001"
  RCORD_VOICE_CONTROL_ADDR = "127.0.0.1:50001"
  RCORD_PUBLIC_HOST = $PublicHost
  RCORD_VOICE_PUBLIC_PORT = "50000"
  RUST_LOG = "info,rcord_server=debug,rcord_voice=debug"
  RCORD_OFFICIAL_BOT_AUTOSTART = $(if ($withNex) { "1" } else { "0" })
}
if ([string]::IsNullOrWhiteSpace([Environment]::GetEnvironmentVariable("NEX_DATA_DIR"))) { $settings["NEX_DATA_DIR"] = Join-Path $data "nex" }
if ([string]::IsNullOrWhiteSpace([Environment]::GetEnvironmentVariable("NEX_LOG_DIR"))) { $settings["NEX_LOG_DIR"] = Join-Path $data "nex-logs" }
foreach ($name in $secretNames) { $settings[$name] = $secrets[$name] }
$resolver = [Environment]::GetEnvironmentVariable("RCORD_DNS_RESOLVER")
if ([string]::IsNullOrWhiteSpace($resolver)) {
  $resolver = Get-DnsClientServerAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
    ForEach-Object { $_.ServerAddresses } |
    Where-Object { $_ -and $_ -notlike "127.*" } |
    Select-Object -First 1
}
if ($resolver) { $settings["RCORD_DNS_RESOLVER"] = "$resolver" }
$publicUrl = [Environment]::GetEnvironmentVariable("RCORD_PUBLIC_URL")
if ([string]::IsNullOrWhiteSpace($publicUrl)) { $publicUrl = "http://127.0.0.1:$Port" }
$settings["RCORD_PUBLIC_URL"] = $publicUrl
foreach ($entry in $settings.GetEnumerator()) {
  [Environment]::SetEnvironmentVariable($entry.Key, $entry.Value, "Process")
}

$started = @()
$code = 0
try {
  if ($Check) {
    $voiceLog = Join-Path $data "run-local-voice.log"
    $serverLog = Join-Path $data "run-local-server.log"
    $voice = Start-Process -FilePath $voiceExe -PassThru -NoNewWindow -RedirectStandardOutput $voiceLog -RedirectStandardError "$voiceLog.err"
    $started += $voice
    $server = Start-Process -FilePath $serverExe -PassThru -NoNewWindow -RedirectStandardOutput $serverLog -RedirectStandardError "$serverLog.err"
    $started += $server
    $health = $null
    for ($attempt = 0; $attempt -lt 80 -and $null -eq $health; $attempt++) {
      if ($server.HasExited) { break }
      try { $health = Invoke-WebRequest -UseBasicParsing -TimeoutSec 2 "http://127.0.0.1:$Port/health" } catch { Start-Sleep -Milliseconds 250 }
    }
    if ($null -eq $health) {
      Get-Content "$serverLog.err" -Tail 20 -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "server: $_" }
      throw "rcord-server did not answer on http://127.0.0.1:$Port/health"
    }
    $instance = Invoke-RestMethod -TimeoutSec 5 "http://127.0.0.1:$Port/api/v1/instance"
    if ($voice.HasExited) { throw "rcord-voice exited early, see $voiceLog.err" }
    Write-Host "rcord-server answers on http://127.0.0.1:$Port (health: $($health.Content), registration: $($instance.registration_mode)), rcord-voice is running."
    if ($withNex) {
      $ready = $null
      for ($attempt = 0; $attempt -lt 120 -and $null -eq $ready; $attempt++) {
        $ready = Get-Content $serverLog, "$serverLog.err" -ErrorAction SilentlyContinue | Select-String -SimpleMatch -Pattern "command(s) synchronised" | Select-Object -First 1
        if ($null -eq $ready) { Start-Sleep -Milliseconds 500 }
      }
      if ($ready) { Write-Host "Nex, the official bot, was started by rcord-server and synchronised its commands." } else { Write-Host "Nex did not report ready within 60 s: see $serverLog and $serverLog.err." }
    }
    $stockfish = [Environment]::GetEnvironmentVariable("RCORD_STOCKFISH_PATH")
    if ([string]::IsNullOrWhiteSpace($stockfish)) { $stockfish = Get-Command stockfish -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1 | ForEach-Object { $_.Source } }
    if ($stockfish -and (Test-Path -LiteralPath $stockfish -PathType Leaf)) {
      Write-Host "Stockfish: $stockfish, the chess bots from 1350 to 2400 Elo are available."
    } else {
      Write-Host "Stockfish not found (RCORD_STOCKFISH_PATH or PATH): the chess bots from 1350 to 2400 Elo stay disabled; the 400 and 800 Elo bots and the Connect Four bots work without it."
    }
    $warnings = @(Get-Content "$serverLog.err", $serverLog -ErrorAction SilentlyContinue | Select-String -SimpleMatch -Pattern "WARN" | ForEach-Object { $_.Line })
    $warnings | ForEach-Object { Write-Host "server: $_" }
  } else {
    $voice = Start-Process -FilePath $voiceExe -PassThru -NoNewWindow
    $started += $voice
    $server = Start-Process -FilePath $serverExe -PassThru -NoNewWindow
    $started += $server
    if ($uiDir) {
      Write-Host "Open http://127.0.0.1:$Port (interface served from $uiDir)."
    } else {
      Write-Host "API on http://127.0.0.1:$Port. Run 'npm run dev' in apps\desktop\ui and open http://localhost:1420 (allowed by the empty RCORD_ALLOWED_ORIGINS)."
    }
    if ($withNex) { Write-Host "rcord-server starts Nex, the official bot, and stops it with itself." }
    Write-Host "Press Ctrl+C to stop rcord-server, rcord-voice and Nex."
    $server.WaitForExit()
    $code = $server.ExitCode
  }
} catch {
  Write-Host $_
  $code = 1
} finally {
  Stop-Started $started
}
exit $code
