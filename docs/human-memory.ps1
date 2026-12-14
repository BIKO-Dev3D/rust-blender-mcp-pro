param([string[]]$Sides=@('official','pro'),[string]$Mode='bench',[int]$Times=10)
$ErrorActionPreference='Stop'
function Get-BenchmarkProcesses {
 foreach($name in 'blender','rust-blender-mcp','python','blender-mcp'){
  [System.Diagnostics.Process]::GetProcessesByName($name)
 }
}
foreach($side in $Sides){
 $exclude=@(Get-BenchmarkProcesses | Select-Object -ExpandProperty Id)
 $out="target/human-study/$side-$Mode"
 $stream=[System.IO.StreamWriter]::new("$PWD/$out-memory.csv")
 $stream.WriteLine("utc_ms,blender_bytes,server_bytes,pids")
 try {
  $p=Start-Process -FilePath node -ArgumentList @("docs/human-bench.mjs",$side,$Mode,$Times) -WindowStyle Hidden -PassThru -RedirectStandardOutput "$out.log" -RedirectStandardError "$out.err"
  $ticks=0
  while(!$p.HasExited){
   if(($ticks++ % 10) -eq 0){$current=@(Get-BenchmarkProcesses | Where-Object {$exclude -notcontains $_.Id} | Select-Object -ExpandProperty Id)}
   $bl=0L;$sv=0L;$ids=@()
   foreach($processId in $current){
    $proc=$null
    try{
     $proc=[System.Diagnostics.Process]::GetProcessById($processId)
     $ids+=$proc.Id
     if($proc.ProcessName -eq "blender"){$bl+=$proc.WorkingSet64}else{$sv+=$proc.WorkingSet64}
    }catch [System.InvalidOperationException]{}catch [System.ArgumentException]{}finally{if($proc){$proc.Dispose()}}
   }
   $stream.WriteLine("$([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()),$bl,$sv,$($ids -join ' ')")
   Start-Sleep -Milliseconds 3
  }
  Write-Output "$side $($p.ExitCode)"
  Get-Content "$out.err" -Tail 5
 }finally{$stream.Dispose()}
}


