[CmdletBinding()]
param(
    [ValidateRange(1, 100)]
    [int] $WarmPairs = 12,

    [ValidateRange(0, 10000)]
    [int] $SettleMs = 1500,

    [string] $ReleaseDirectory = (Join-Path $PSScriptRoot '../target/release'),

    [string] $OutputDirectory = (Join-Path $PSScriptRoot '../target/ui-benchmark')
)

$ErrorActionPreference = 'Stop'
$frontends = @(
    @{ Name = 'egui'; File = 'blt_unlock_gui.exe'; Arguments = '--benchmark-dashboard' }
    @{ Name = 'Slint'; File = 'blt_unlock_slint.exe'; Arguments = '' }
)
foreach ($frontend in $frontends) {
    $frontend.Path = (Resolve-Path -LiteralPath (Join-Path $ReleaseDirectory $frontend.File)).Path
}
[void] (New-Item -ItemType Directory -Force -Path $OutputDirectory)

function Measure-Dashboard($Frontend, [int] $Pair) {
    $launch = [Diagnostics.ProcessStartInfo]::new($Frontend.Path, $Frontend.Arguments)
    $launch.UseShellExecute = $false
    $launch.CreateNoWindow = $true
    $launch.RedirectStandardOutput = $true
    $launch.RedirectStandardError = $true
    $launch.EnvironmentVariables['SLINT_BACKEND'] = 'winit-femtovg'

    $timer = [Diagnostics.Stopwatch]::StartNew()
    $process = [Diagnostics.Process]::Start($launch)
    try {
        $messages = $process.StandardError.ReadToEndAsync()
        $frame = $process.StandardOutput.ReadLineAsync()
        if (-not $frame.Wait(15000)) {
            throw "$($Frontend.Name) did not submit a frame within 15 seconds."
        }
        $startup = $timer.Elapsed.TotalMilliseconds
        if ($frame.Result -ne 'dashboard-frame-submitted') {
            $diagnostic = $frame.Result
            if ($process.HasExited) { $diagnostic = "exit $($process.ExitCode) $($messages.Result)" }
            throw "$($Frontend.Name) exited or returned an unexpected startup marker ($diagnostic)."
        }

        Start-Sleep -Milliseconds $SettleMs
        $process.Refresh()
        if ($process.HasExited) {
            throw "$($Frontend.Name) exited before the memory sample."
        }
        [pscustomobject] @{
            Frontend = $Frontend.Name
            Pair = $Pair
            StartupMs = [math]::Round($startup, 2)
            WorkingSetMiB = [math]::Round($process.WorkingSet64 / 1MB, 2)
            PrivateMiB = [math]::Round($process.PrivateMemorySize64 / 1MB, 2)
        }
    } finally {
        if (-not $process.HasExited) {
            if (-not $process.CloseMainWindow() -or -not $process.WaitForExit(3000)) {
                $process.Kill()
                $process.WaitForExit()
            }
        }
        $process.Dispose()
    }
}

$samplesPath = Join-Path $OutputDirectory 'samples.csv'
for ($pair = 0; $pair -le $WarmPairs; $pair++) {
    # Alternate which framework launches first in each pair.
    $order = @(0, 1)
    if ($pair % 2 -eq 1) {
        $order = @(1, 0)
    }
    foreach ($index in $order) {
        $sample = Measure-Dashboard $frontends[$index] $pair
        $sample | Export-Csv -LiteralPath $samplesPath -NoTypeInformation -Append:($pair -ne 0 -or $index -ne 0)
        $sample
        Start-Sleep -Milliseconds 150
    }
}
