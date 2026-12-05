param(
  [double]$MaxSizeGB = 15,
  [double]$TriggerGB = 0,
  [int]$KeepDays = 7,
  [switch]$DryRun,
  [string]$TargetDir = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if ($TargetDir) { $target = [System.IO.Path]::GetFullPath($TargetDir) } else { $target = Join-Path $root "target" }
$limit = [long]($MaxSizeGB * 1GB)
if ($TriggerGB -gt 0) { $trigger = [long]($TriggerGB * 1GB) } else { $trigger = $limit }
$cutoff = (Get-Date).AddDays(-$KeepDays)
$script:unreadable = 0
$script:failed = 0
$hashPattern = '^(?<stem>.+)-(?<hash>[0-9a-f]{16})(?<ext>\..*)?$'
$finalKinds = @("test-integration-test-", "test-lib-", "test-bin-", "test-bench-", "test-example-", "bench-", "example-", "bin-")

function Format-Size([long]$Bytes) {
  "{0:N2} GB" -f ($Bytes / 1GB)
}

function Get-TreeStats([string]$Path) {
  $size = [long]0
  $newest = [datetime]::MinValue
  $file = New-Object System.IO.FileInfo $Path
  if ($file.Exists) {
    return [pscustomobject]@{ Size = $file.Length; Newest = $file.LastWriteTime }
  }
  $start = New-Object System.IO.DirectoryInfo $Path
  if (-not $start.Exists) {
    return [pscustomobject]@{ Size = $size; Newest = $newest }
  }
  $pending = New-Object System.Collections.Generic.Stack[System.IO.DirectoryInfo]
  $pending.Push($start)
  while ($pending.Count -gt 0) {
    $dir = $pending.Pop()
    try {
      foreach ($entry in $dir.GetFiles()) {
        $size += $entry.Length
        if ($entry.LastWriteTime -gt $newest) { $newest = $entry.LastWriteTime }
      }
      foreach ($sub in $dir.GetDirectories()) {
        if (($sub.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -eq 0) { $pending.Push($sub) }
      }
    } catch {
      $script:unreadable++
    }
  }
  [pscustomobject]@{ Size = $size; Newest = $newest }
}

function Test-ProfileDir([System.IO.DirectoryInfo]$Dir) {
  foreach ($marker in @(".fingerprint", ".cargo-lock", ".cargo-build-lock")) {
    if (Test-Path -LiteralPath (Join-Path $Dir.FullName $marker)) { return $true }
  }
  $false
}

function Get-ProfileDirs {
  $found = New-Object System.Collections.Generic.List[System.IO.DirectoryInfo]
  foreach ($first in (New-Object System.IO.DirectoryInfo $target).GetDirectories()) {
    if (Test-ProfileDir $first) {
      $found.Add($first)
      continue
    }
    foreach ($second in $first.GetDirectories()) {
      if (Test-ProfileDir $second) { $found.Add($second) }
    }
  }
  $found
}

function Test-InUse([string]$Path) {
  if (-not (Test-Path -LiteralPath $Path)) { return $false }
  try {
    $stream = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None)
    $stream.Dispose()
    $false
  } catch {
    $true
  }
}

function Get-Workspace {
  $ErrorActionPreference = "Continue"
  $packages = @{}
  $crates = @{}
  $known = $false
  try {
    Push-Location $root
    try {
      $lines = & cargo metadata --no-deps --format-version 1 --offline 2>$null
      $exitCode = $LASTEXITCODE
    } finally {
      Pop-Location
    }
    if ($exitCode -eq 0 -and $lines) {
      $metadata = ($lines -join "`n") | ConvertFrom-Json
      foreach ($package in $metadata.packages) {
        $packages[$package.name] = $true
        foreach ($entry in $package.targets) {
          $crates[($entry.name -replace '-', '_')] = $true
          if ($entry.kind -contains "custom-build") { $crates["build_script_build"] = $true }
        }
      }
      $known = $true
    }
  } catch {
    $known = $false
  }
  [pscustomobject]@{ Known = $known; Packages = $packages; Crates = $crates }
}

function Get-FinalTarget([string[]]$Kinds) {
  if ($Kinds.Count -eq 0) { return $null }
  $names = @()
  foreach ($kind in $Kinds) {
    $match = $finalKinds | Where-Object { $kind.StartsWith($_) } | Select-Object -First 1
    if (-not $match) { return $null }
    $names += ($kind.Substring($match.Length) -replace '-', '_')
  }
  $names
}

function New-Candidate([string]$Tier, [string[]]$Paths, [long]$Size, [datetime]$Newest, [string]$Label) {
  [pscustomobject]@{ Tier = $Tier; Paths = $Paths; Size = $Size; Newest = $Newest; Label = $Label }
}

function Get-UnitShape([string]$Text) {
  $parts = @()
  foreach ($field in @('"features":"(?:[^"\\]|\\.)*"', '"target":[0-9]+', '"profile":[0-9]+', '"path":[0-9]+', '"rustflags":\[[^\]]*\]', '"config":[0-9]+', '"compile_kind":[0-9]+')) {
    if ($Text -match $field) { $parts += $Matches[0] }
  }
  $parts -join ";"
}

function New-Unit([string]$Package) {
  [pscustomobject]@{
    Package = $Package
    Kinds = New-Object System.Collections.Generic.List[string]
    Shapes = New-Object System.Collections.Generic.List[string]
    Compiler = ""
    CompilerTime = [datetime]::MinValue
    Paths = New-Object System.Collections.Generic.List[string]
    Size = [long]0
    Newest = [datetime]::MinValue
    Stems = @{}
    Outputs = @{}
  }
}

function Add-Fingerprints($Unit, [System.IO.DirectoryInfo]$Dir) {
  foreach ($entry in $Dir.GetFiles()) {
    if ($entry.Extension -ne ".json") { continue }
    $Unit.Kinds.Add($entry.BaseName)
    try {
      $text = [System.IO.File]::ReadAllText($entry.FullName)
      if ($text -match '^\{"rustc":(?<rustc>[0-9]+)') {
        $Unit.Compiler = $Matches.rustc
        if ($entry.LastWriteTime -gt $Unit.CompilerTime) { $Unit.CompilerTime = $entry.LastWriteTime }
      }
      $Unit.Shapes.Add((Get-UnitShape $text))
    } catch {
      $script:unreadable++
    }
  }
}

function Set-UnitStats($Unit, [string]$Path) {
  $stats = Get-TreeStats $Path
  $Unit.Paths.Add($Path)
  $Unit.Size += $stats.Size
  if ($stats.Newest -gt $Unit.Newest) { $Unit.Newest = $stats.Newest }
}

function Get-HotCandidates([System.IO.DirectoryInfo]$ProfileDir, $Workspace) {
  $candidates = New-Object System.Collections.Generic.List[object]
  $units = @{}
  $fingerprints = Join-Path $ProfileDir.FullName ".fingerprint"
  $deps = Join-Path $ProfileDir.FullName "deps"
  $build = Join-Path $ProfileDir.FullName "build"
  $incremental = Join-Path $ProfileDir.FullName "incremental"

  if (Test-Path -LiteralPath $fingerprints) {
    foreach ($dir in (New-Object System.IO.DirectoryInfo $fingerprints).GetDirectories()) {
      if (-not ($dir.Name -match $hashPattern)) { continue }
      $hash = $Matches.hash
      $unit = New-Unit $Matches.stem
      Add-Fingerprints $unit $dir
      Set-UnitStats $unit $dir.FullName
      $units[$hash] = $unit
    }
  }

  if (Test-Path -LiteralPath $deps) {
    foreach ($entry in (New-Object System.IO.DirectoryInfo $deps).GetFiles()) {
      if (-not ($entry.Name -match $hashPattern)) { continue }
      $hash = $Matches.hash
      $stem = $Matches.stem
      if ($entry.Extension -eq ".rlib" -or $entry.Extension -eq ".rmeta") { $stem = $stem -replace '^lib', '' }
      if (-not $units.ContainsKey($hash)) { $units[$hash] = New-Unit "" }
      $unit = $units[$hash]
      $unit.Paths.Add($entry.FullName)
      $unit.Size += $entry.Length
      $unit.Stems[$stem] = $true
      $unit.Outputs[$entry.Extension] = $true
      if ($entry.LastWriteTime -gt $unit.Newest) { $unit.Newest = $entry.LastWriteTime }
    }
  }

  if (Test-Path -LiteralPath $build) {
    foreach ($dir in (New-Object System.IO.DirectoryInfo $build).GetDirectories()) {
      if ($dir.Name -match $hashPattern) {
        $hash = $Matches.hash
        if ($units.ContainsKey($hash)) { Set-UnitStats $units[$hash] $dir.FullName }
        continue
      }
      foreach ($unitDir in $dir.GetDirectories()) {
        if ($unitDir.Name -notmatch '^[0-9a-f]{16}$') { continue }
        $fingerprintDir = New-Object System.IO.DirectoryInfo (Join-Path $unitDir.FullName "fingerprint")
        if (-not $fingerprintDir.Exists) { continue }
        $unit = New-Unit $dir.Name
        Add-Fingerprints $unit $fingerprintDir
        $outDir = New-Object System.IO.DirectoryInfo (Join-Path $unitDir.FullName "out")
        if ($outDir.Exists) {
          foreach ($entry in $outDir.GetFiles()) { $unit.Outputs[$entry.Extension] = $true }
        }
        Set-UnitStats $unit $unitDir.FullName
        $units["$($dir.Name)/$($unitDir.Name)"] = $unit
      }
    }
  }

  if ($units.Count -eq 0) {
    Write-Host "clean-target: no cargo build unit recognised in $($ProfileDir.FullName); this cargo layout is unknown to the script, so the profile is left untouched."
    return $candidates
  }

  $latestCompiler = ""
  $latestTime = [datetime]::MinValue
  foreach ($unit in @($units.Values)) {
    if ($unit.Compiler -and $unit.CompilerTime -gt $latestTime) {
      $latestTime = $unit.CompilerTime
      $latestCompiler = $unit.Compiler
    }
  }

  $identities = @{}
  foreach ($unit in @($units.Values)) {
    $kinds = @($unit.Kinds | Sort-Object)
    $shape = (@($unit.Shapes | Sort-Object) -join "|")
    $linked = $unit.Outputs.ContainsKey(".rlib") -or $unit.Outputs.ContainsKey(".exe") -or $unit.Outputs.ContainsKey(".dll") -or $unit.Outputs.ContainsKey("")
    if ($unit.Package) {
      $identity = "{0}|{1}|{2}|{3}" -f $unit.Package, ($kinds -join ","), $shape, $linked
    } else {
      $identity = "|{0}|{1}" -f ((@($unit.Stems.Keys) | Sort-Object) -join ","), $linked
    }
    $targets = Get-FinalTarget $kinds
    $isFinal = ($null -ne $targets) -or (-not $unit.Package -and ($unit.Outputs.ContainsKey(".exe") -or $unit.Outputs.ContainsKey("")))
    $orphan = ""
    if ($Workspace.Known -and $null -ne $targets -and $Workspace.Packages.ContainsKey($unit.Package)) {
      foreach ($name in $targets) {
        if (-not $Workspace.Crates.ContainsKey($name)) { $orphan = "target removed" }
      }
    }
    if ($latestCompiler -and $unit.Compiler -and $unit.Compiler -ne $latestCompiler) { $orphan = "older compiler" }
    if ($unit.Package) { $title = "{0} {1}" -f $unit.Package, ($kinds -join ",") } else { $title = (@($unit.Stems.Keys) | Sort-Object) -join "," }
    $unit | Add-Member -NotePropertyName Identity -NotePropertyValue $identity
    $unit | Add-Member -NotePropertyName Final -NotePropertyValue $isFinal
    $unit | Add-Member -NotePropertyName Orphan -NotePropertyValue $orphan
    $unit | Add-Member -NotePropertyName Title -NotePropertyValue $title
    if (-not $identities.ContainsKey($identity) -or $identities[$identity].Newest -lt $unit.Newest) { $identities[$identity] = $unit }
  }

  foreach ($unit in @($units.Values)) {
    $isNewest = [object]::ReferenceEquals($identities[$unit.Identity], $unit)
    if ($unit.Orphan) {
      $candidates.Add((New-Candidate "1" $unit.Paths.ToArray() $unit.Size $unit.Newest "$($unit.Title) ($($unit.Orphan))"))
    } elseif (-not $isNewest -and $unit.Newest -lt $cutoff) {
      $candidates.Add((New-Candidate "3" $unit.Paths.ToArray() $unit.Size $unit.Newest "$($unit.Title) (older variant)"))
    } elseif ($unit.Final -and -not $isNewest) {
      $candidates.Add((New-Candidate "5" $unit.Paths.ToArray() $unit.Size $unit.Newest "$($unit.Title) (other variant)"))
    } elseif ($unit.Final -and $unit.Newest -lt $cutoff) {
      $candidates.Add((New-Candidate "6" $unit.Paths.ToArray() $unit.Size $unit.Newest "$($unit.Title) (unused)"))
    }
  }

  if (Test-Path -LiteralPath $incremental) {
    $sessions = @()
    foreach ($dir in (New-Object System.IO.DirectoryInfo $incremental).GetDirectories()) {
      $name = $dir.Name -replace '-[0-9a-z]+$', ''
      $stats = Get-TreeStats $dir.FullName
      $newest = $stats.Newest
      if ($dir.LastWriteTime -gt $newest) { $newest = $dir.LastWriteTime }
      $sessions += [pscustomobject]@{ Name = $name; Path = $dir.FullName; Size = $stats.Size; Newest = $newest }
    }
    foreach ($group in ($sessions | Group-Object Name)) {
      $ordered = @($group.Group | Sort-Object Newest -Descending)
      $orphan = $Workspace.Known -and -not $Workspace.Crates.ContainsKey($group.Name)
      for ($index = 0; $index -lt $ordered.Count; $index++) {
        $entry = $ordered[$index]
        if ($orphan) {
          $tier = "1"
          $label = "incremental $($group.Name) (target removed)"
        } elseif ($index -gt 0 -and $entry.Newest -lt $cutoff) {
          $tier = "3"
          $label = "incremental $($group.Name) (older session)"
        } elseif ($index -gt 0) {
          $tier = "4"
          $label = "incremental $($group.Name) (older session)"
        } else {
          $tier = "7"
          $label = "incremental $($group.Name) (latest session)"
        }
        $candidates.Add((New-Candidate $tier @($entry.Path) $entry.Size $entry.Newest $label))
      }
    }
  }
  $candidates
}

function Remove-Candidate($Candidate) {
  foreach ($path in $Candidate.Paths) {
    try {
      if ([System.IO.Directory]::Exists($path)) {
        try {
          [System.IO.Directory]::Delete($path, $true)
        } catch {
          Remove-Item -LiteralPath $path -Recurse -Force -ErrorAction Stop
        }
      } elseif ([System.IO.File]::Exists($path)) {
        [System.IO.File]::Delete($path)
      }
    } catch {
      $script:failed++
    }
  }
}

if (-not (Test-Path -LiteralPath $target)) {
  Write-Host "clean-target: no target directory at $target, nothing to do."
  exit 0
}

$before = (Get-TreeStats $target).Size
Write-Host "clean-target: $target holds $(Format-Size $before) (cleaning above $(Format-Size $trigger), down to $(Format-Size $limit))."
if ($before -le $trigger) {
  Write-Host "clean-target: below the threshold, nothing to do."
  exit 0
}

$profiles = @(Get-ProfileDirs)
foreach ($profileDir in $profiles) {
  foreach ($lockName in @(".cargo-lock", ".cargo-build-lock")) {
    if (Test-InUse (Join-Path $profileDir.FullName $lockName)) {
      Write-Host "clean-target: cargo is working in $($profileDir.FullName), nothing removed. Run this script again once the build is over."
      exit 0
    }
  }
}

$sweep = Get-Command cargo-sweep -ErrorAction SilentlyContinue
if ($sweep -and -not $TargetDir) {
  $sweepArgs = @("sweep", "--maxsize", "$($MaxSizeGB)GB")
  if ($DryRun) { $sweepArgs += "--dry-run" }
  Write-Host "clean-target: cargo sweep found, running cargo $($sweepArgs -join ' ')."
  Push-Location $root
  try {
    & cargo @sweepArgs
    if ($LASTEXITCODE -ne 0) { Write-Host "clean-target: cargo sweep ended with exit code $LASTEXITCODE, falling back to the built-in cleaning." }
  } finally {
    Pop-Location
  }
  if (-not $DryRun) {
    $before = (Get-TreeStats $target).Size
    if ($before -le $limit) {
      Write-Host "clean-target: $target now holds $(Format-Size $before)."
      exit 0
    }
  }
}

$workspace = Get-Workspace
if (-not $workspace.Known) { Write-Host "clean-target: cargo metadata is unavailable, removed targets are not detected." }
$candidates = New-Object System.Collections.Generic.List[object]
foreach ($profileDir in $profiles) {
  if ($profileDir.Name -eq "debug") {
    foreach ($candidate in (Get-HotCandidates $profileDir $workspace)) { $candidates.Add($candidate) }
  } else {
    $stats = Get-TreeStats $profileDir.FullName
    if ($stats.Newest -lt $cutoff) {
      $candidates.Add((New-Candidate "2" @($profileDir.FullName) $stats.Size $stats.Newest "profile $($profileDir.FullName.Substring($target.Length + 1)) (unused for $KeepDays days)"))
    }
  }
}

$tierNames = @{
  "1" = "stale builds (removed targets, older compiler)"
  "2" = "release and cross profiles unused for $KeepDays days"
  "3" = "builds and incremental sessions superseded and unused for $KeepDays days"
  "4" = "older incremental sessions"
  "5" = "other variants of test and binary artifacts"
  "6" = "test and binary artifacts unused for $KeepDays days"
  "7" = "latest incremental sessions"
}
$floor = $before
foreach ($candidate in $candidates) { $floor -= $candidate.Size }
$pool = $candidates.ToArray()
if ($floor -gt $limit) {
  $pool = @($candidates | Where-Object { $_.Tier -ne "7" })
  Write-Host "clean-target: the limit cannot be reached without cargo clean, so the latest incremental sessions are kept."
}
$ordered = @($pool | Sort-Object @{ Expression = { $_.Tier } }, @{ Expression = { $_.Newest } })
$estimate = $before
$chosen = New-Object System.Collections.Generic.List[object]
foreach ($candidate in $ordered) {
  if ($estimate -le $limit) { break }
  $chosen.Add($candidate)
  $estimate -= $candidate.Size
}

foreach ($tier in @("1", "2", "3", "4", "5", "6", "7")) {
  $inTier = @($chosen | Where-Object { $_.Tier -eq $tier })
  if ($inTier.Count -eq 0) { continue }
  $tierSize = [long]0
  foreach ($candidate in $inTier) { $tierSize += $candidate.Size }
  Write-Host ("clean-target: tier {0}, {1}: {2} item(s), {3}." -f $tier, $tierNames[$tier], $inTier.Count, (Format-Size $tierSize))
  if ($DryRun) {
    foreach ($candidate in ($inTier | Sort-Object Size -Descending | Select-Object -First 5)) {
      Write-Host ("  {0}  {1}  {2}" -f (Format-Size $candidate.Size), $candidate.Newest.ToString("yyyy-MM-dd HH:mm"), $candidate.Label)
    }
  }
}

if ($DryRun) {
  Write-Host "clean-target: dry run, nothing removed; $target would hold about $(Format-Size ([math]::Max($estimate, 0)))."
  if ($estimate -gt $limit) { Write-Host "clean-target: the current build cache alone exceeds the limit; only cargo clean would go further." }
  exit 0
}

foreach ($candidate in $chosen) { Remove-Candidate $candidate }
$after = (Get-TreeStats $target).Size
Write-Host "clean-target: $target now holds $(Format-Size $after), $(Format-Size ($before - $after)) freed."
if ($script:failed -gt 0) { Write-Host "clean-target: $($script:failed) path(s) could not be removed (in use or locked)." }
if ($after -gt $limit) { Write-Host "clean-target: the current build cache alone exceeds the limit; only cargo clean would go further." }
exit 0
