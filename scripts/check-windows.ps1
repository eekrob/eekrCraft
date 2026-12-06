$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    npm run build
    cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
    cargo check --manifest-path src-tauri/Cargo.toml --locked
    cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
    cargo test --manifest-path src-tauri/Cargo.toml --locked
} finally {
    Pop-Location
}
