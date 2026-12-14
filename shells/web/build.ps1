# Builds the web version into shells/web/dist.
# Needs: rustup target wasm32-unknown-unknown. Installs wasm-bindgen-cli when missing.
$ErrorActionPreference = 'Stop'

$here = $PSScriptRoot
$root = (Resolve-Path (Join-Path $here '..\..')).Path
$dist = Join-Path $here 'dist'
Push-Location $root
try {
    # Release profile for the web build only.
    $env:CARGO_PROFILE_RELEASE_OPT_LEVEL = 's'
    $env:CARGO_PROFILE_RELEASE_LTO = 'true'
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'

    rustup target add wasm32-unknown-unknown | Out-Null
    cargo build -p web --release --target wasm32-unknown-unknown
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

    # wasm-bindgen-cli must match the wasm-bindgen crate version in Cargo.lock exactly.
    $lock = Get-Content (Join-Path $root 'Cargo.lock') -Raw
    $want = [regex]::Match($lock, 'name = "wasm-bindgen"\r?\nversion = "([^"]+)"').Groups[1].Value
    $have = ''
    if (Get-Command wasm-bindgen -ErrorAction SilentlyContinue) {
        $have = ((wasm-bindgen --version) -split ' ')[1]
    }
    if ($have -ne $want) {
        Write-Host "installing wasm-bindgen-cli $want (found '$have')"
        cargo install wasm-bindgen-cli --version $want --locked
        if ($LASTEXITCODE -ne 0) { throw 'wasm-bindgen-cli install failed' }
    }

    if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
    New-Item -ItemType Directory -Force $dist | Out-Null
    wasm-bindgen --target web --no-typescript --out-dir $dist --out-name stellings `
        (Join-Path $root 'target\wasm32-unknown-unknown\release\stellings.wasm')
    if ($LASTEXITCODE -ne 0) { throw 'wasm-bindgen failed' }

    if (Get-Command wasm-opt -ErrorAction SilentlyContinue) {
        Write-Host 'running wasm-opt'
        $wasm = Join-Path $dist 'stellings_bg.wasm'
        wasm-opt -Os --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext `
            --enable-mutable-globals --enable-reference-types --enable-multivalue -o $wasm $wasm
        if ($LASTEXITCODE -ne 0) { throw 'wasm-opt failed' }
    }

    Copy-Item (Join-Path $here 'index.html'), (Join-Path $here 'loader.js'), (Join-Path $here 'manifest.webmanifest') $dist
    Copy-Item (Join-Path $here 'pages/privacy.html'), (Join-Path $here 'pages/privacy-choices.html'), (Join-Path $here 'pages/support.html') $dist
    # stamp a build id into the URLs so cached files from older builds are never mixed with new ones
    $buildId = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds().ToString()
    foreach ($f in 'index.html', 'loader.js') {
        $p = Join-Path $dist $f
        [IO.File]::WriteAllText($p, ([IO.File]::ReadAllText($p) -replace '__BUILD__', $buildId))
    }

    $src = Join-Path $root 'assets'
    $dst = Join-Path $dist 'assets'
    function Copy-Asset([string]$rel) {
        $to = Join-Path $dst $rel
        New-Item -ItemType Directory -Force (Split-Path $to) | Out-Null
        Copy-Item (Join-Path $src $rel) $to
    }
    $fonts = @('fonts/Fredoka.ttf', 'fonts/Fredoka-Bold.ttf', 'fonts/OFL.txt')
    foreach ($f in $fonts) { Copy-Asset $f }
    $sprites = @()
    foreach ($j in Get-ChildItem (Join-Path $src 'full') -Filter *.json | Sort-Object Name) {
        $meta = (Get-Content $j.FullName -Raw | ConvertFrom-Json).meta
        if (-not $meta -or -not $meta.image) { continue }
        $sprites += [ordered]@{ json = "full/$($j.Name)"; image = "full/$($meta.image)" }
        Copy-Asset "full/$($j.Name)"
        Copy-Asset "full/$($meta.image)"
    }
    $levels = @(Get-ChildItem (Join-Path $src 'levels') -Filter *.json | Sort-Object Name | ForEach-Object { "levels/$($_.Name)" })
    foreach ($l in $levels) { Copy-Asset $l }
    $terrain = @(Get-ChildItem (Join-Path $src 'terrain') -Filter *.png | Sort-Object Name | ForEach-Object { "terrain/$($_.Name)" })
    foreach ($t in $terrain) { Copy-Asset $t }
    $manifest = [ordered]@{ font = $fonts[0]; bold_font = $fonts[1]; sprites = $sprites; levels = $levels; terrain = $terrain }
    if (Test-Path (Join-Path $src 'ambient/ambient.json')) {
        Copy-Asset 'ambient/ambient.json'
        Copy-Asset 'ambient/ambient.png'
        $manifest.ambient = [ordered]@{ json = 'ambient/ambient.json'; image = 'ambient/ambient.png' }
    }
    $json = $manifest | ConvertTo-Json -Depth 4
    [System.IO.File]::WriteAllText((Join-Path $dst 'manifest.json'), $json + "`n", [System.Text.Encoding]::ASCII)
    Write-Host "manifest: $($sprites.Count) atlas pages, $($levels.Count) levels, $($terrain.Count) terrain textures"
    Write-Host "built $dist"
}
finally {
    Pop-Location
}
