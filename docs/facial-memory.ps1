param([string[]]$Sides=@('official','pro'),[string]$Mode='bench',[int]$Times=5)
$root=if($env:FACE_ADAPTIVE){"target/facial-adaptive"}else{"target/facial-study"}
$ErrorActionPreference='Stop'
function Get-BenchmarkProcesses {
 foreach($name in 'blender','rust-blender-mcp','python','blender-mcp'){
  [System.Diagnostics.Process]::GetProcessesByName($name)
 }
}
foreach($side in $Sides){
 $exclude=@(Get-BenchmarkProcesses | Select-Object -ExpandProperty Id)
 $out="$root/$side-$Mode"
 $stream=[System.IO.StreamWriter]::new("$PWD/$out-memory.csv")
 $stream.WriteLine("utc_ms,blender_bytes,server_bytes,pids")
 try {
  $p=Start-Process -FilePath node -ArgumentList @("docs/facial-bench.mjs",$side,$Mode,$Times) -WindowStyle Hidden -PassThru -RedirectStandardOutput "$out.log" -RedirectStandardError "$out.err"
  $ticks=0
  while(!$p.HasExited){
   if(($ticks++ % 10) -eq 0){$current=@(Get-BenchmarkProcesses | Where-Object {$exclude -notcontains $_.Id} | Select-Object -ExpandProperty Id)}
   $bl=0L;$sv=0L;$ids=@()
   $chosen=0
   if(Test-Path "$root/$side.pid"){$chosen=[int](Get-Content "$root/$side.pid" -ErrorAction SilentlyContinue)}
   
   foreach($processId in $current){
    $proc=$null
    try{
     $proc=[System.Diagnostics.Process]::GetProcessById($processId)
     if($proc.ProcessName -eq "blender" -and $proc.Id -ne $chosen){continue}
     if($side -eq "official" -and $proc.ProcessName -eq "rust-blender-mcp"){continue}
     if($side -eq "pro" -and $proc.ProcessName -notin "blender","rust-blender-mcp"){continue}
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




