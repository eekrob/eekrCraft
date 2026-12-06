[CmdletBinding()]
param(
    [string]$Version,
    [switch]$SetupOnly,
    [string]$OutputDirectory
)

$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $PSScriptRoot
$releaseBuild = Join-Path $projectRoot 'src-tauri/target/release'
if (-not $Version) {
    $Version = (Get-Content -Raw -LiteralPath (Join-Path $projectRoot 'src-tauri/tauri.conf.json') | ConvertFrom-Json).version
}
$installers = @(Get-ChildItem -LiteralPath (Join-Path $releaseBuild 'bundle/nsis') -File -Filter "eekrCraft_${Version}_*-setup.exe")
if ($installers.Count -ne 1) {
    throw 'Expected one NSIS setup file in the release build directory.'
}

$artifacts = if ($OutputDirectory) { $OutputDirectory } else { Join-Path $projectRoot 'release' }
New-Item -ItemType Directory -Force -Path $artifacts | Out-Null
$artifactSetup = Join-Path $artifacts 'eekrCraft-Setup.exe'
Copy-Item -LiteralPath $installers[0].FullName -Destination $artifactSetup -Force
$builtSignature = $installers[0].FullName + '.sig'
$artifactSignature = $artifactSetup + '.sig'
if (Test-Path -LiteralPath $builtSignature -PathType Leaf) {
    Copy-Item -LiteralPath $builtSignature -Destination $artifactSignature -Force
} elseif (Test-Path -LiteralPath $artifactSignature -PathType Leaf) {
    Remove-Item -LiteralPath $artifactSignature -Force
}
$checks = @($artifactSetup)
if (!$SetupOnly) {
    $portable = Join-Path $artifacts 'portable'
    $artifactWallpapers = Join-Path $portable 'eekrlive'
    New-Item -ItemType Directory -Force -Path $artifactWallpapers | Out-Null
    $executable = Join-Path $portable 'eekrCraft.exe'
    Copy-Item -LiteralPath (Join-Path $releaseBuild 'eekrCraft.exe') -Destination $executable -Force
    $wallpapers = @(Get-ChildItem -LiteralPath (Join-Path $releaseBuild 'eekrlive') -File -Filter '*.mp4')
    if ($wallpapers.Count -lt 5) { throw 'Expected all built-in live wallpapers.' }
    foreach ($wallpaper in $wallpapers) {
        Copy-Item -LiteralPath $wallpaper.FullName -Destination (Join-Path $artifactWallpapers $wallpaper.Name) -Force
    }
    $checks += $executable
}
Get-FileHash -Algorithm SHA256 -LiteralPath $checks
