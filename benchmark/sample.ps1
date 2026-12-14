param([int]$ServerId,[int]$BlenderId,[string]$OutputFile)
$ErrorActionPreference = 'Stop'
$server = Get-Process -Id $ServerId
$blender = Get-Process -Id $BlenderId
$clock = [Diagnostics.Stopwatch]::StartNew()
$writer = [IO.StreamWriter]::new($OutputFile,$false)
$writer.AutoFlush = $true
$writer.WriteLine('utc,elapsed_ms,role,pid,working_set_bytes,target_interval_ms')
$first = $true
try {
    while (!$server.HasExited -and !$blender.HasExited) {
        foreach ($process in $server,$blender) {
            $process.Refresh()
            $role = if ($process.Id -eq $ServerId) {'server'} else {'blender'}
            $writer.WriteLine("$([DateTime]::UtcNow.ToString('o')),$($clock.ElapsedMilliseconds),$role,$($process.Id),$($process.WorkingSet64),25")
        }
        if ($first) { Write-Output 'ready'; $first = $false }
        Start-Sleep -Milliseconds 25
    }
} finally { $writer.Dispose() }
