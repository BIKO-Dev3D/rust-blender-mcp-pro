param([string[]]$Sides=@('official','rust','pro'),[string]$Mode='run',[int]$Times=10)
$ErrorActionPreference='Stop'
function Get-BenchmarkProcesses {
 foreach($name in 'blender','rust-blender-mcp','python','blender-mcp'){
  [System.Diagnostics.Process]::GetProcessesByName($name)
 }
}
foreach($side in $Sides){
 $exclude=@(Get-BenchmarkProcesses | Select-Object -ExpandProperty Id)
 $out="target/final-$side-$Mode"
 $stream=[System.IO.StreamWriter]::new("$PWD/$out-memory.csv")
 $stream.WriteLine("utc_ms,blender_bytes,server_bytes,pids")
 try {
  $p=Start-Process -FilePath node -ArgumentList @("docs/pro-bench.mjs",$side,$Mode,$Times) -WindowStyle Hidden -PassThru -RedirectStandardOutput "$out.log" -RedirectStandardError "$out.err"
  while(!$p.HasExited){
   $bl=0L;$sv=0L;$ids=@()
   foreach($proc in Get-BenchmarkProcesses){
    try{
     if($exclude -contains $proc.Id){continue}
     $ids+=$proc.Id
     if($proc.ProcessName -eq "blender"){$bl+=$proc.WorkingSet64}else{$sv+=$proc.WorkingSet64}
    }catch [System.InvalidOperationException]{}finally{$proc.Dispose()}
   }
   $stream.WriteLine("$([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()),$bl,$sv,$($ids -join ' ')")
   Start-Sleep -Milliseconds 25
  }
  Write-Output "$side $($p.ExitCode)"
  Get-Content "$out.err" -Tail 5
 }finally{$stream.Dispose()}
}
