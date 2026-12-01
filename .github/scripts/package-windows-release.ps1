param(
    [Parameter(Mandatory)]
    [ValidatePattern('^v[0-9]+\.[0-9]+\.[0-9]+$')]
    [string]$Tag,

    [string]$BuildDirectory = 'target/release'
)

$ErrorActionPreference = 'Stop'

$skiaLicenses = @(Get-ChildItem -LiteralPath "$BuildDirectory/build" -Directory -Filter 'skia-bindings*' |
    Get-ChildItem -Recurse -File -Filter LICENSE_SKIA)
if (!$skiaLicenses.Count) { throw 'Could not find the Skia license from the Windows release build.' }
$skiaLicense = $skiaLicenses | Get-FileHash | Sort-Object Hash -Unique

$metadata = cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$nodes = @{}
foreach ($node in $metadata.resolve.nodes) { $nodes[$node.id] = $node }

$runtimeIds = [Collections.Generic.HashSet[string]]::new()
$pending = [Collections.Generic.Queue[string]]::new()
foreach ($member in $metadata.workspace_members) { $pending.Enqueue($member) }
while ($pending.Count) {
    $id = $pending.Dequeue()
    if (!$runtimeIds.Add($id)) { continue }
    foreach ($dependency in $nodes[$id].deps) {
        if ($dependency.dep_kinds.Where({ $null -eq $_.kind }).Count) {
            $pending.Enqueue($dependency.pkg)
        }
    }
}

$packageDirectory = "target/weight-tracker-$Tag-windows-x64"
$archive = "$packageDirectory.zip"
New-Item -ItemType Directory -Path $packageDirectory -Force | Out-Null
$packageFiles = @('LICENSE', 'blt_unlock_gui.exe', 'blt_unlock.exe', 'THIRD-PARTY-NOTICES.txt')
Copy-Item -LiteralPath LICENSE, "$BuildDirectory/blt_unlock_gui.exe", "$BuildDirectory/blt_unlock.exe" -Destination $packageDirectory

$noticePattern = '^(?:licen[cs]es?|notice|copying|copyright)(?:[._-]|$)'
& {
    'Third-party notices for the Windows x64 build'
    'This file lists Rust runtime dependencies, their declared licenses, and the notices supplied with the packages.'
    ''
    'Native Skia'
    foreach ($license in $skiaLicense) { Get-Content -LiteralPath $license.Path -Raw }

    $metadata.packages | Where-Object { $_.source -and $runtimeIds.Contains($_.id) } | Sort-Object name, version | ForEach-Object {
        $package = $_
        $root = Split-Path -Parent $package.manifest_path
        $notices = @(
            if ($package.license_file) { Get-Item -LiteralPath (Join-Path $root $package.license_file) }
            foreach ($item in (Get-ChildItem -LiteralPath $root | Where-Object Name -Match $noticePattern)) {
                if ($item.PSIsContainer) { Get-ChildItem -LiteralPath $item.FullName -Recurse -File } else { $item }
            }
            if ($package.name -eq 'epaint_default_fonts') { Get-Item -LiteralPath (Join-Path $root 'fonts/UFL.txt') }
        )

        ''
        "=== $($package.name) $($package.version) ==="
        if ($package.license) { "Declared license: $($package.license)" }
        if ($package.repository) { "Source: $($package.repository)" }
        foreach ($notice in ($notices | Sort-Object FullName -Unique)) {
            "--- $($notice.Name) ---"
            Get-Content -LiteralPath $notice.FullName -Raw
        }
    }
} | Set-Content -LiteralPath "$packageDirectory/THIRD-PARTY-NOTICES.txt" -Encoding utf8

Compress-Archive -LiteralPath ($packageFiles | ForEach-Object { Join-Path $packageDirectory $_ }) -DestinationPath $archive -Force
