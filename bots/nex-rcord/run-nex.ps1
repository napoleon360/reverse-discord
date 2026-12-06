param(
  [string]$Url = "",
  [switch]$Check,
  [switch]$Prepare,
  [switch]$Reinstall,
  [switch]$Help
)

$ErrorActionPreference = "Continue"
Set-StrictMode -Version 3.0

$nexRoot = $PSScriptRoot
$repoRoot = Split-Path -Parent (Split-Path -Parent $nexRoot)
$sdkDir = Join-Path (Join-Path $repoRoot "sdk") "python"
$venvDir = Join-Path $nexRoot ".venv"
$sdkStamp = Join-Path $venvDir "rcord-sdk.sha256"
$depsStamp = Join-Path $venvDir "nex-deps.sha256"
$projectFile = Join-Path $nexRoot "pyproject.toml"
$envFile = Join-Path $nexRoot ".env"
$defaultUrl = "http://127.0.0.1:8080"
$placeholderUrl = "https://chat.example.org"
$onWindows = [System.Environment]::OSVersion.Platform -eq [System.PlatformID]::Win32NT
$minimum = [version]"3.11"

function Show-Usage {
  Write-Host @"
run-nex.ps1 : lance Nex, le robot communautaire de rcord, depuis ce dépôt.

Utilisation :
  ./run-nex.ps1 [-Url <adresse>] [-Check] [-Prepare] [-Reinstall] [-Help]

Options :
  -Url        Adresse de l’instance rcord, sans /api. Par défaut : NEX_INSTANCE_URL ou RCORD_URL,
              puis le fichier .env de ce dossier, puis $defaultUrl.
  -Check      Vérifie Python, prépare .venv, le SDK et les dépendances, affiche l’état des
              outils (yt-dlp, Pillow, tzdata, ffmpeg, moteur JavaScript), contrôle le jeton
              et l’adresse, puis s’arrête sans lancer Nex.
  -Prepare    Prépare seulement .venv, le SDK et les dépendances, sans jeton ni adresse,
              affiche l’état des outils, puis s’arrête. tools/scripts/run-local.ps1 s’en
              sert avant de lancer rcord-server, qui lance Nex.
  -Reinstall  Recrée l’environnement .venv, réinstalle le SDK du dépôt (sdk/python) et les
              dépendances de pyproject.toml (yt-dlp, Pillow, tzdata). Sans cette option, ils
              sont réinstallés dès que sdk/python ou pyproject.toml a changé. Quand tout
              est à jour, rien n’est téléchargé : le script marche hors ligne. Si la mise à
              jour des dépendances échoue alors qu’elles sont déjà installées, les versions
              en place sont gardées et la mise à jour est retentée au lancement suivant.
  -Help       Affiche cette aide.

Jeton du robot : RCORD_BOT_TOKEN ou NEX_TOKEN, sinon NEX_TOKEN ou RCORD_BOT_TOKEN dans le fichier .env
de ce dossier. Exemple :
  `$env:RCORD_BOT_TOKEN = "le jeton du robot"
  ./run-nex.ps1

Le script vérifie que Python $minimum ou plus récent est installé, crée .venv au premier lancement,
y installe le SDK et les dépendances, puis lance « python -m nex_rcord » dans ce dossier.
Ctrl+C arrête Nex proprement. La musique en ligne (/music play) demande aussi ffmpeg dans le PATH ;
un moteur JavaScript (deno, node, bun ou quickjs) est facultatif, il ouvre les titres de YouTube
que yt-dlp ne lit pas sans lui. Le même état se lit à la main : « python -m nex_rcord doctor ».
Fonctionne avec Windows PowerShell 5.1 et PowerShell 7. Si les scripts sont bloqués :
  powershell -ExecutionPolicy Bypass -File run-nex.ps1
"@
}

function Stop-WithMessage([string]$Message, [int]$Code = 2) {
  Write-Host $Message -ForegroundColor Red
  exit $Code
}

function Read-DotEnv {
  $values = @{}
  if (Test-Path -LiteralPath $envFile) {
    foreach ($line in Get-Content -LiteralPath $envFile -Encoding UTF8 -ErrorAction Stop) {
      if ($line -match '^\s*([A-Z][A-Z0-9_]*)\s*=\s*(.*?)\s*$') {
        $value = $Matches[2]
        if ($value.Length -ge 2 -and (($value.StartsWith('"') -and $value.EndsWith('"')) -or ($value.StartsWith("'") -and $value.EndsWith("'")))) {
          $value = $value.Substring(1, $value.Length - 2)
        }
        if ($value) { $values[$Matches[1]] = $value }
      }
    }
  }
  $values
}

function First-Value([object[]]$Candidates) {
  foreach ($candidate in $Candidates) {
    if ($candidate -is [string] -and $candidate.Trim()) { return $candidate.Trim() }
  }
  ""
}

function Get-PythonVersion([string]$Exe, [string[]]$Prefix) {
  if (-not (Get-Command $Exe -ErrorAction SilentlyContinue)) { return $null }
  try {
    $printed = & $Exe @Prefix -c "import sys; print('%d.%d.%d' % sys.version_info[:3])" 2>$null
  } catch {
    return $null
  }
  if ($LASTEXITCODE -ne 0 -or -not $printed) { return $null }
  $text = "$printed".Trim()
  if ($text -notmatch '^\d+\.\d+\.\d+$') { return $null }
  [version]$text
}

function Find-Python {
  $candidates = @()
  if ($onWindows) { $candidates += , @("py", @("-3")) }
  $candidates += , @("python3", @())
  $candidates += , @("python", @())
  $seen = @()
  foreach ($candidate in $candidates) {
    $version = Get-PythonVersion $candidate[0] $candidate[1]
    if ($null -eq $version) { continue }
    if ($version -ge $minimum) { return @{ Exe = $candidate[0]; Prefix = $candidate[1]; Version = $version } }
    $seen += "$($candidate[0]) $version"
  }
  if ($seen.Count -gt 0) {
    Stop-WithMessage "Python $minimum ou plus récent est requis ; trouvé : $($seen -join ', '). Installez-le depuis https://www.python.org/downloads/ puis relancez."
  }
  Stop-WithMessage "Python est introuvable. Installez Python $minimum ou plus récent depuis https://www.python.org/downloads/ (cochez « Add python.exe to PATH »), puis relancez."
}

function Get-SdkFingerprint {
  $files = @(Get-Item -LiteralPath (Join-Path $sdkDir "pyproject.toml")) + @(Get-ChildItem -LiteralPath (Join-Path $sdkDir "rcord_bot") -Recurse -File | Sort-Object FullName)
  $hashes = ($files | ForEach-Object { (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash }) -join ""
  $bytes = [System.Text.Encoding]::ASCII.GetBytes($hashes)
  $sha = [System.Security.Cryptography.SHA256]::Create()
  try { -join ($sha.ComputeHash($bytes) | ForEach-Object { $_.ToString("x2") }) } finally { $sha.Dispose() }
}

function Get-VenvPython {
  if ($onWindows) { Join-Path $venvDir "Scripts\python.exe" } else { Join-Path $venvDir "bin/python" }
}

function Test-NexModules([string]$Python) {
  & $Python -c "import importlib.util, sys; sys.exit(0 if all(importlib.util.find_spec(name) for name in ('yt_dlp', 'PIL', 'tzdata')) else 1)" | Out-Null
  $LASTEXITCODE -eq 0
}

function Show-Tools([string]$Python) {
  $lines = @()
  $code = 1
  Push-Location -LiteralPath $nexRoot -ErrorAction Stop
  try {
    $lines = @(& $Python -B -m nex_rcord doctor)
    $code = $LASTEXITCODE
  } finally {
    Pop-Location
  }
  Write-Host "Outils de Nex :"
  foreach ($line in $lines) {
    $text = "$line"
    if ($text -match 'MISSING') { Write-Host "  $text" -ForegroundColor Yellow } else { Write-Host "  $text" }
  }
  if ($code -ne 0) {
    Write-Host "Une dépendance obligatoire de Nex manque dans $venvDir : relancez avec -Reinstall une fois en ligne." -ForegroundColor Yellow
  }
}

if ($Help) {
  Show-Usage
  exit 0
}

if (-not (Test-Path -LiteralPath (Join-Path $sdkDir "pyproject.toml"))) {
  Stop-WithMessage "Le SDK du dépôt est introuvable dans $sdkDir. Lancez ce script depuis bots/nex-rcord d’un dépôt rcord complet."
}

$token = ""
$instance = ""
if (-not $Prepare) {
  $dotEnv = Read-DotEnv
  $token = First-Value @($env:RCORD_BOT_TOKEN, $env:NEX_TOKEN, $dotEnv["NEX_TOKEN"], $dotEnv["RCORD_BOT_TOKEN"])
  if (-not $token) {
    Stop-WithMessage "Aucun jeton de robot. Définissez RCORD_BOT_TOKEN (`$env:RCORD_BOT_TOKEN = `"...`") ou renseignez NEX_TOKEN dans $envFile, puis relancez. Aide : ./run-nex.ps1 -Help"
  }
  $fileUrl = First-Value @($dotEnv["NEX_INSTANCE_URL"], $dotEnv["RCORD_URL"])
  if ($fileUrl -eq $placeholderUrl) { $fileUrl = "" }
  $instance = First-Value @($Url, $env:NEX_INSTANCE_URL, $env:RCORD_URL, $fileUrl, $defaultUrl)
  if ($instance -notmatch '^https?://') {
    Stop-WithMessage "Adresse d’instance refusée : $instance. Donnez une adresse http:// ou https://, par exemple $defaultUrl."
  }
}

$python = Find-Python
$venvPython = Get-VenvPython
if ($Reinstall -and (Test-Path -LiteralPath $venvDir)) {
  Write-Host "Suppression de l’ancien environnement $venvDir…"
  Remove-Item -LiteralPath $venvDir -Recurse -Force -ErrorAction Stop
}
if (-not (Test-Path -LiteralPath $venvPython)) {
  Write-Host "Création de l’environnement Python $($python.Version) dans $venvDir…"
  & $python.Exe @($python.Prefix) -m venv $venvDir
  if ($LASTEXITCODE -ne 0) { Stop-WithMessage "La création de .venv a échoué (code $LASTEXITCODE)." 1 }
}
$venvVersion = Get-PythonVersion $venvPython @()
if ($null -eq $venvVersion -or $venvVersion -lt $minimum) {
  Stop-WithMessage "L’environnement $venvDir utilise Python $venvVersion, trop ancien. Relancez avec -Reinstall."
}
$fingerprint = Get-SdkFingerprint
$installed = if (Test-Path -LiteralPath $sdkStamp) { (Get-Content -LiteralPath $sdkStamp -Raw).Trim() } else { "" }
& $venvPython -c "import importlib.util, sys; sys.exit(0 if importlib.util.find_spec('rcord_bot') else 1)"
if ($Reinstall -or $LASTEXITCODE -ne 0 -or $installed -ne $fingerprint) {
  Write-Host "Installation du SDK rcord_bot depuis $sdkDir…"
  & $venvPython -m pip install --disable-pip-version-check --quiet --force-reinstall --no-deps $sdkDir
  if ($LASTEXITCODE -ne 0) { Stop-WithMessage "L’installation du SDK a échoué (code $LASTEXITCODE). Vérifiez votre connexion, puis relancez avec -Reinstall." 1 }
  [System.IO.File]::WriteAllText($sdkStamp, $fingerprint)
}
if (-not (Test-Path -LiteralPath $projectFile)) {
  Stop-WithMessage "Le fichier $projectFile est introuvable : il liste les dépendances de Nex. Récupérez un dépôt rcord complet."
}
$depsFingerprint = (Get-FileHash -LiteralPath $projectFile -Algorithm SHA256).Hash.ToLowerInvariant()
$depsInstalled = if (Test-Path -LiteralPath $depsStamp) { (Get-Content -LiteralPath $depsStamp -Raw).Trim() } else { "" }
$modulesPresent = Test-NexModules $venvPython
if ($Reinstall -or -not $modulesPresent -or $depsInstalled -ne $depsFingerprint) {
  $requirements = @(& $venvPython -c "import sys, tomllib; print('\n'.join(tomllib.load(open(sys.argv[1], 'rb'))['project']['dependencies']))" $projectFile)
  if ($LASTEXITCODE -ne 0 -or $requirements.Count -eq 0) { Stop-WithMessage "La liste des dépendances de $projectFile est illisible." 1 }
  Write-Host "Installation des dépendances de Nex ($($requirements -join ', '))…"
  & $venvPython -m pip install --disable-pip-version-check --quiet --upgrade @requirements
  $pipCode = $LASTEXITCODE
  if ($pipCode -eq 0) {
    [System.IO.File]::WriteAllText($depsStamp, $depsFingerprint)
  } elseif (Test-NexModules $venvPython) {
    Write-Host "La mise à jour des dépendances de Nex a échoué (code $pipCode, machine hors ligne ?). Les versions déjà installées sont gardées ; la mise à jour sera retentée au prochain lancement." -ForegroundColor Yellow
  } else {
    Stop-WithMessage "L’installation des dépendances de Nex a échoué (code $pipCode). Vérifiez votre connexion, puis relancez avec -Reinstall." 1
  }
}
Show-Tools $venvPython

if ($Prepare) {
  Write-Host "Nex est prêt : Python $venvVersion dans $venvDir, SDK et dépendances installés."
  exit 0
}
if ($Check) {
  Write-Host "Prêt : Python $venvVersion dans $venvDir, SDK et dépendances installés, jeton trouvé. Nex se lancerait contre $instance."
  exit 0
}

$names = @("NEX_TOKEN", "NEX_INSTANCE_URL", "PYTHONIOENCODING")
$saved = @{}
foreach ($name in $names) { $saved[$name] = [System.Environment]::GetEnvironmentVariable($name, "Process") }
[System.Environment]::SetEnvironmentVariable("NEX_TOKEN", $token, "Process")
[System.Environment]::SetEnvironmentVariable("NEX_INSTANCE_URL", $instance, "Process")
[System.Environment]::SetEnvironmentVariable("PYTHONIOENCODING", "utf-8", "Process")
Write-Host "Lancement de Nex contre $instance (Ctrl+C pour l’arrêter)…"
Push-Location -LiteralPath $nexRoot -ErrorAction Stop
try {
  & $venvPython -m nex_rcord
  $code = $LASTEXITCODE
} finally {
  Pop-Location
  foreach ($name in $names) { [System.Environment]::SetEnvironmentVariable($name, $saved[$name], "Process") }
}
switch ($code) {
  0 { Write-Host "Nex s’est arrêté proprement." }
  2 { Write-Host "Configuration refusée par Nex : vérifiez le jeton, l’adresse et le fichier .env (voir le message ci-dessus)." -ForegroundColor Yellow }
  3 { Write-Host "Une autre copie de Nex tourne déjà avec ce dossier de données ou ce jeton." -ForegroundColor Yellow }
}
exit $code
