# Downloads libmpv-2.dll (open-source mpv build by shinchiro/mpv-winbuild-cmake)
# into src-tauri/libmpv/. Re-run to update to the latest release.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root 'src-tauri\libmpv'
New-Item -ItemType Directory -Force $dest | Out-Null

$release = Invoke-RestMethod 'https://api.github.com/repos/shinchiro/mpv-winbuild-cmake/releases/latest' -Headers @{ 'User-Agent' = 'froggy-setup' }
# Baseline x86_64 dev package (not -v3, which needs AVX2)
$asset = $release.assets | Where-Object { $_.name -match '^mpv-dev-x86_64-\d{8}-git-[0-9a-f]+\.7z$' } | Select-Object -First 1
if (-not $asset) { throw "No mpv-dev-x86_64 asset found in release $($release.tag_name)" }
Write-Host "Downloading $($asset.name) ($([math]::Round($asset.size / 1MB, 1)) MB) from release $($release.tag_name)"

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("libmpv-" + [guid]::NewGuid())
New-Item -ItemType Directory $tmp | Out-Null
try {
    $archive = Join-Path $tmp $asset.name
    & curl.exe -L --fail -o $archive $asset.browser_download_url
    if ($LASTEXITCODE -ne 0) { throw "Download failed" }
    $out = Join-Path $tmp 'x'
    New-Item -ItemType Directory $out | Out-Null
    & tar.exe -xf $archive -C $out
    if ($LASTEXITCODE -ne 0) { throw "Extraction failed (tar could not read the .7z)" }
    $dll = Get-ChildItem $out -Recurse -Filter 'libmpv-2.dll' | Select-Object -First 1
    if (-not $dll) { throw "libmpv-2.dll not found in archive" }
    Copy-Item $dll.FullName (Join-Path $dest 'libmpv-2.dll') -Force
    Set-Content -Path (Join-Path $dest 'VERSION.txt') -Value "$($asset.name)`n$($asset.browser_download_url)" -Encoding utf8
    Write-Host "Installed $(Join-Path $dest 'libmpv-2.dll')"
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
