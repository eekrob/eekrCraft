param(
    [Parameter(Mandatory)]
    [ValidatePattern('^v[0-9]+\.[0-9]+\.[0-9]+(-(beta|nightly)\.[0-9]+)?$')]
    [string]$Tag,
    [string]$Repository = 'eekrob/eekrCraft',
    [string]$OutputDirectory,
    [switch]$UseExistingBundle
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$project = Split-Path -Parent $PSScriptRoot
$version = $Tag.Substring(1)
$config = Join-Path ([System.IO.Path]::GetTempPath()) "eekrcraft-release-$([Guid]::NewGuid()).json"
$files = if ($OutputDirectory) { [System.IO.Path]::GetFullPath($OutputDirectory) } else { Join-Path $project 'release' }

if (!$UseExistingBundle -and ([string]::IsNullOrWhiteSpace($env:TAURI_SIGNING_PRIVATE_KEY) -or
    [string]::IsNullOrWhiteSpace($env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD))) {
    throw 'Set the Tauri updater signing secrets before building a release.'
}
Push-Location $project
try {
    if (!$UseExistingBundle) {
        @{
            version = $version
            bundle = @{ createUpdaterArtifacts = $true }
        } | ConvertTo-Json | Set-Content -LiteralPath $config -Encoding utf8NoBOM
        npm run tauri build -- --ci --config $config -- --locked
    }
    & (Join-Path $PSScriptRoot 'collect-windows-release.ps1') -Version $version -SetupOnly -OutputDirectory $files
    $setup = Join-Path $files 'eekrCraft-Setup.exe'
    $signatureFile = "$setup.sig"
    $signature = (Get-Content -LiteralPath $signatureFile -Raw).Trim()
    $decoded = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($signature))
    if (($decoded -split '\s+') -cnotcontains "version:$version") {
        throw 'The updater signature does not bind the requested release version.'
    }

    $releaseNotes = "Список изменений и известные ограничения приведены в описании релиза $Tag."
    $changeLog = Get-Content -LiteralPath (Join-Path $project 'CHANGELOG.md') -Raw
    if ($changeLog -match '(?ms)^## .+?\r?\n(.*?)(?=^## |\z)') {
        $releaseNotes = $Matches[1].Trim()
    }
    $releaseNotes | Set-Content -LiteralPath (Join-Path $files 'release-notes.md') -Encoding utf8NoBOM
    $update = @{
        version = $version
        notes = $releaseNotes
        pub_date = [DateTimeOffset]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
        platforms = @{
            'windows-x86_64' = @{
                url = "https://github.com/$Repository/releases/download/$Tag/eekrCraft-Setup.exe"
                signature = $signature
            }
        }
    }
    $update | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $files 'latest.json') -Encoding utf8NoBOM
    'eekrCraft-Setup.exe','eekrCraft-Setup.exe.sig','latest.json' | ForEach-Object {
        $hash = (Get-FileHash -LiteralPath (Join-Path $files $_) -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $_"
    } | Set-Content -LiteralPath (Join-Path $files 'SHA256SUMS.txt') -Encoding utf8NoBOM
} finally {
    Pop-Location
    Remove-Item -LiteralPath $config -ErrorAction SilentlyContinue
}
