[CmdletBinding(DefaultParameterSetName = 'Synthetic')]
param(
    [Parameter(ParameterSetName = 'Synthetic')]
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\dynamic-island.exe'),
    [Parameter(ParameterSetName = 'Live', Mandatory)]
    [int]$ProcessId,
    [Parameter(ParameterSetName = 'Live')]
    [string]$Label = 'Live (uncontrolled)',
    [ValidateRange(5, 120)]
    [int]$Seconds = 20,
    [ValidateRange(0, 20)]
    [int]$Warmup = 4
)
$ErrorActionPreference = 'Stop'

function Get-Sample([int]$Id) {
    $p = Get-Process -Id $Id -ErrorAction Stop
    [pscustomobject]@{
        CpuSeconds = $p.TotalProcessorTime.TotalSeconds
        WorkingSetMiB = $p.WorkingSet64 / 1MB
        PrivateMiB = $p.PrivateMemorySize64 / 1MB
    }
}
function Measure-Island([int]$Id, [string]$Scenario) {
    if ($Warmup -gt 0) { Start-Sleep -Seconds $Warmup }
    $logical = [Environment]::ProcessorCount
    $first = Get-Sample $Id
    $samples = @($first)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    for ($i = 0; $i -lt $Seconds; $i++) {
        Start-Sleep -Seconds 1
        $samples += Get-Sample $Id
    }
    $clock.Stop()
    $end = $samples[-1]
    $wall = $clock.Elapsed.TotalSeconds
    [pscustomobject]@{
        Scenario = $Scenario
        DurationSeconds = [Math]::Round($wall, 2)
        Samples = $samples.Count
        WorkingSetAvgMiB = [Math]::Round(($samples | Measure-Object WorkingSetMiB -Average).Average, 2)
        WorkingSetPeakMiB = [Math]::Round(($samples | Measure-Object WorkingSetMiB -Maximum).Maximum, 2)
        PrivateAvgMiB = [Math]::Round(($samples | Measure-Object PrivateMiB -Average).Average, 2)
        CpuTotalMachinePct = [Math]::Round(100 * ($end.CpuSeconds - $first.CpuSeconds) / ($wall * $logical), 3)
        LogicalProcessors = $logical
    }
}
if ($PSCmdlet.ParameterSetName -eq 'Live') {
    # Only query, never stop or interact with an existing user-owned process.
    Measure-Island $ProcessId $Label
} else {
    $path = (Resolve-Path -LiteralPath $Exe).Path
    foreach ($mode in @('idle', 'media')) {
        # Launch a separate bounded benchmark process, not a second normal Island.
        $hold = $Warmup + $Seconds + 8
        $child = Start-Process -FilePath $path -ArgumentList @('--benchmark', $mode, $hold) -WindowStyle Hidden -PassThru
        try {
            Measure-Island $child.Id ("Synthetic hidden-window " + $mode)
        } finally {
            $child.Refresh()
            if (!$child.HasExited) {
                # Only the benchmark child we launched here, never the normal app.
                $child.Kill()
                $child.WaitForExit()
            }
            $child.Dispose()
        }
    }
}
