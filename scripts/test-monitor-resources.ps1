#requires -Version 5.1
# Scoped smoke checks. Starts only disposable PowerShell workers and stops them in finally.
$ErrorActionPreference = 'Stop'
$monitor = Join-Path $PSScriptRoot 'monitor-resources.ps1'
$workers = @()
$breakpoints = @()
$monitorAst = $null
$passed = 0

function Assert-Check([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

try {
    foreach ($script in @($monitor, $PSCommandPath)) {
        $tokens = $null
        $parseErrors = $null
        $ast = [System.Management.Automation.Language.Parser]::ParseFile($script, [ref]$tokens, [ref]$parseErrors)
        Assert-Check ($parseErrors.Count -eq 0) "Syntax errors in $script"
        if ($script -eq $monitor) { $monitorAst = $ast }
    }
    $passed++
    Write-Host 'PASS syntax'

    $shell = (Get-Process -Id $PID).Path
    $busyCode = '$buffer = New-Object byte[] (32MB); for ($i = 0; $i -lt $buffer.Length; $i += 4096) { $buffer[$i] = 1 }; while ($true) { $null = [Math]::Sqrt(12345) }'
    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($busyCode))
    $busy = Start-Process -FilePath $shell -ArgumentList @('-NoProfile', '-NonInteractive', '-EncodedCommand', $encoded) -PassThru -WindowStyle Hidden
    $workers += $busy
    $deadline = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 100
        $busy.Refresh()
        Assert-Check (-not $busy.HasExited) 'CPU/RAM worker exited during startup'
    } while (($busy.TotalProcessorTime.TotalSeconds -lt 0.2 -or $busy.WorkingSet64 -lt 40MB) -and $deadline.Elapsed.TotalSeconds -lt 10)
    Assert-Check ($deadline.Elapsed.TotalSeconds -lt 10) 'CPU/RAM worker failed to become ready'

    # Observe immediately after the monitor's initial CPU/time baseline and each
    # sample's CPU/time reads. Resolve statements through the AST, not line numbers.
    # The worker Process object and monotonic clock below are independent of the
    # monitor's counters/percentages; invocation startup/teardown is outside both.
    $baselineBoundary = $monitorAst.Find({ param($node)
        $node -is [System.Management.Automation.Language.AssignmentStatementAst] -and
        $node.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and
        $node.Left.VariablePath.UserPath -eq 'sampleCount'
    }, $true)
    $sampleBoundary = $monitorAst.Find({ param($node)
        $node -is [System.Management.Automation.Language.AssignmentStatementAst] -and
        $node.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and
        $node.Left.VariablePath.UserPath -eq 'workingSetBytes'
    }, $true)
    Assert-Check ($null -ne $baselineBoundary -and $null -ne $sampleBoundary) 'Monitor measurement boundaries were not found'
    $reference = @{ Process = $busy; StartCpu = $null; EndCpu = $null; StartTick = 0L; EndTick = 0L; SampleCount = 0 }
    $breakpoints += Set-PSBreakpoint -Script $monitor -Line $baselineBoundary.Extent.StartLineNumber -Action ({
        $reference.Process.Refresh()
        $reference.StartCpu = $reference.Process.TotalProcessorTime.TotalSeconds
        $reference.StartTick = [Diagnostics.Stopwatch]::GetTimestamp()
    }.GetNewClosure())
    $breakpoints += Set-PSBreakpoint -Script $monitor -Line $sampleBoundary.Extent.StartLineNumber -Action ({
        $reference.Process.Refresh()
        $reference.EndCpu = $reference.Process.TotalProcessorTime.TotalSeconds
        $reference.EndTick = [Diagnostics.Stopwatch]::GetTimestamp()
        $reference.SampleCount++
    }.GetNewClosure())
    try {
        $rows = @(& $monitor -ProcessId $busy.Id -IntervalSeconds 0.2 -Samples 3)
        $monitorExit = $LASTEXITCODE
    } finally {
        $breakpoints | Remove-PSBreakpoint
        $breakpoints = @()
    }
    Assert-Check ($monitorExit -eq 0 -and $rows.Count -eq 3) 'Finite PID sampling failed'
    Assert-Check ($null -ne $reference.StartCpu -and $null -ne $reference.EndCpu -and $reference.SampleCount -eq 3) 'Reference CPU boundary snapshots were not captured'
    $referenceCpu = $reference.EndCpu - $reference.StartCpu
    $referenceSeconds = ($reference.EndTick - $reference.StartTick) / [double][Diagnostics.Stopwatch]::Frequency
    Assert-Check ([Math]::Abs(($rows | Measure-Object Window_s -Sum).Sum - $referenceSeconds) -lt 0.15) 'Reference and monitor elapsed windows do not match'
    $reconstructedCpu = 0.0
    foreach ($row in $rows) {
        Assert-Check ($row.PID -eq $busy.Id) 'Sample PID mismatch'
        Assert-Check ($row.Window_s -ge 0.18 -and $row.RAM_MiB -gt 32) 'Invalid elapsed time or resident memory'
        Assert-Check ($row.CPU_pct -ge 0 -and $row.CPU_pct -le 110) 'Invalid normalized CPU percentage'
        $reconstructedCpu += $row.CPU_pct * $row.Window_s * [Environment]::ProcessorCount / 100
    }
    Assert-Check (($rows | Measure-Object CPU_pct -Maximum).Maximum -gt 0) 'Busy worker produced no CPU measurement'
    Assert-Check ([Math]::Abs($reconstructedCpu - $referenceCpu) -lt 0.15) 'CPU delta is not normalized by logical CPU count and actual elapsed time'
    $passed++
    Write-Host ('PASS PID/finite/CPU/RAM: {0} rows, CPU reconstructed {1:N6}s, reference delta {2:N6}s; monitor window {3:N3}s, reference window {4:N3}s' -f $rows.Count, $reconstructedCpu, $referenceCpu, ($rows | Measure-Object Window_s -Sum).Sum, $referenceSeconds)

    $missingName = 'zrust-monitor-missing-' + [Guid]::NewGuid().ToString('N')
    $failure = @(& $monitor -ProcessName $missingName -Samples 1 2>&1)
    Assert-Check ($LASTEXITCODE -eq 1 -and ($failure | Out-String) -match 'No running process named') 'Missing-name behavior failed'
    $passed++
    Write-Host 'PASS not-running name (expected exit 1)'

    $failure = @(& $monitor -ProcessId 2147483647 -Samples 1 2>&1)
    Assert-Check ($LASTEXITCODE -eq 1 -and ($failure | Out-String) -match 'No accessible running process') 'Missing-PID behavior failed'
    $passed++
    Write-Host 'PASS not-running PID (expected exit 1)'

    # The test host and busy worker have the same exact executable name.
    $failure = @(& $monitor -ProcessName $busy.ProcessName -Samples 1 2>&1)
    $failureText = $failure | Out-String
    Assert-Check ($LASTEXITCODE -eq 1 -and $failureText -match 'Multiple matching processes' -and $failureText.Contains("PID $($busy.Id)") -and $failureText.Contains("PID $PID")) 'Ambiguous-name behavior failed'
    $passed++
    Write-Host 'PASS multiple matches require explicit PID (expected exit 1)'

    $ending = Start-Process -FilePath $shell -ArgumentList @('-NoProfile', '-NonInteractive', '-Command', 'Start-Sleep -Seconds 2') -PassThru -WindowStyle Hidden
    $workers += $ending
    $rows = @(& $monitor -ProcessId $ending.Id -IntervalSeconds 0.1 -Samples 100)
    Assert-Check ($LASTEXITCODE -eq 0 -and $rows.Count -gt 0 -and $rows.Count -lt 100) 'Target-exit behavior failed'
    $ending.Refresh()
    Assert-Check $ending.HasExited 'Monitor returned before the worker exited'
    $passed++
    Write-Host 'PASS target exit stops monitor (exit 0)'

    Write-Host "$passed/6 scoped checks passed."
    exit 0
} catch {
    Write-Error $_.Exception.Message -ErrorAction Continue
    exit 1
} finally {
    $breakpoints | Remove-PSBreakpoint
    foreach ($worker in $workers) {
        try {
            if (-not $worker.HasExited) { $worker.Kill(); $worker.WaitForExit() }
        } finally { $worker.Dispose() }
    }
}
