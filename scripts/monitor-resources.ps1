#requires -Version 5.1
[CmdletBinding(DefaultParameterSetName = 'Name')]
param(
    [Parameter(Mandatory = $true, ParameterSetName = 'Id')]
    [ValidateRange(1, 2147483647)]
    [int]$ProcessId,

    [Parameter(ParameterSetName = 'Name')]
    [ValidateNotNullOrEmpty()]
    [string]$ProcessName,

    [ValidateRange(0.1, 3600)]
    [double]$IntervalSeconds = 1,

    [ValidateRange(0, 2147483647)]
    [int]$Samples = 0
)

$ErrorActionPreference = 'Stop'
$target = $null
$candidates = @()
try {
    if ($env:OS -ne 'Windows_NT') {
        throw 'This monitor requires Windows PowerShell 5.1 or PowerShell on Windows.'
    }

    if ($PSCmdlet.ParameterSetName -eq 'Id') {
        try {
            $target = [System.Diagnostics.Process]::GetProcessById($ProcessId)
        } catch {
            throw "No accessible running process with PID $ProcessId. Check Get-Process and permissions."
        }
    } else {
        $names = @('zrust-notify-cpui', 'Zrust.NotifyCpui')
        if ($PSBoundParameters.ContainsKey('ProcessName')) {
            $names = @($ProcessName -replace '(?i)\.exe$', '')
        }
        # GetProcessesByName uses an exact name, not a wildcard or command line.
        $candidates = @(foreach ($name in $names) {
            [System.Diagnostics.Process]::GetProcessesByName($name)
        })
        if ($candidates.Count -eq 0) {
            throw "No running process named $($names -join ' / '). Start the app first or pass -ProcessId."
        }
        if ($candidates.Count -ne 1) {
            $choices = ($candidates | Sort-Object Id | ForEach-Object {
                '{0} (PID {1})' -f $_.ProcessName, $_.Id
            }) -join ', '
            throw "Multiple matching processes: $choices. Select one with -ProcessId."
        }
        $target = $candidates[0]
    }

    $logicalCpuCount = [Environment]::ProcessorCount
    $target.Refresh()
    if ($target.HasExited) {
        throw 'The selected process exited before the first sample.'
    }
    $previousCpuSeconds = $target.TotalProcessorTime.TotalSeconds
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $previousSeconds = $clock.Elapsed.TotalSeconds
    $sampleCount = 0

    Write-Host ('Monitoring {0} (PID {1}); {2} logical CPUs; Ctrl+C to stop.' -f $target.ProcessName, $target.Id, $logicalCpuCount)
    Write-Host 'CPU_pct = share of total CPU capacity; RAM_MiB = resident working set (includes shared pages).'

    while ($Samples -eq 0 -or $sampleCount -lt $Samples) {
        Start-Sleep -Milliseconds ([int][Math]::Round($IntervalSeconds * 1000))
        $target.Refresh()
        if ($target.HasExited) {
            Write-Host 'Selected process exited; monitoring stopped.'
            exit 0
        }
        $cpuSeconds = $target.TotalProcessorTime.TotalSeconds
        $nowSeconds = $clock.Elapsed.TotalSeconds
        $workingSetBytes = $target.WorkingSet64
        $elapsedSeconds = $nowSeconds - $previousSeconds

        [pscustomobject]@{
            Time = Get-Date -Format 'HH:mm:ss'
            PID = $target.Id
            CPU_pct = [Math]::Round(100 * ($cpuSeconds - $previousCpuSeconds) / $elapsedSeconds / $logicalCpuCount, 2)
            RAM_MiB = [Math]::Round($workingSetBytes / 1MB, 2)
            Window_s = [Math]::Round($elapsedSeconds, 3)
        }
        $previousCpuSeconds = $cpuSeconds
        $previousSeconds = $nowSeconds
        $sampleCount++
    }
    exit 0
} catch {
    # A process can exit between Refresh/HasExited and a counter read.
    $exited = $false
    if ($null -ne $target) {
        try { $exited = $target.HasExited } catch { $exited = $false }
    }
    if ($exited) {
        Write-Host 'Selected process exited; monitoring stopped.'
        exit 0
    }
    Write-Error $_.Exception.Message -ErrorAction Continue
    exit 1
} finally {
    if ($null -ne $target) { $target.Dispose() }
    foreach ($candidate in $candidates) {
        if (-not [object]::ReferenceEquals($candidate, $target)) { $candidate.Dispose() }
    }
}
