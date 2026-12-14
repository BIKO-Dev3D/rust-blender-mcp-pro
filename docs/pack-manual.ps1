param([Parameter(Mandatory=$true)][string]$Source,[ValidateSet("manual","api")][string]$Scope="manual")
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root=(Resolve-Path -LiteralPath $Source).Path
$marker=if($Scope -eq 'api'){'bpy.types.Object.rst'}else{'copyright.rst'}
if (!(Test-Path -LiteralPath (Join-Path $root $marker)) -or !(Test-Path -LiteralPath (Join-Path $root 'index.rst'))) { throw "Expected the Blender $Scope RST root." }
$out=Join-Path $PSScriptRoot "../target/release/blender-$Scope.zip"
$temp="$out.$([guid]::NewGuid()).tmp"
$archive=[IO.Compression.ZipFile]::Open($temp,[IO.Compression.ZipArchiveMode]::Create)
try {
  $files=Get-ChildItem -LiteralPath $root -Recurse -File -Filter '*.rst' | Sort-Object FullName
  foreach($file in $files){
    $relative=$file.FullName.Substring($root.Length+1).Replace('\','/')
    [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,$file.FullName,$relative)
  }
  $entry=$archive.CreateEntry('ATTRIBUTION.txt')
  $w=[IO.StreamWriter]::new($entry.Open())
  try {
    if($Scope -eq 'api'){
      $w.WriteLine('Blender Python API reference by Blender Authors. https://docs.blender.org/api/current/')
      $w.WriteLine('Local RST snapshot from Blender MCP. Original sources retained. Example scripts excluded. Review upstream rights before redistribution.')
    }else{
    $w.WriteLine('Blender Manual by the Blender Documentation Team https://docs.blender.org/manual/en/dev/')
    $w.WriteLine('CC BY-SA 4.0 or later except as noted in copyright.rst. https://creativecommons.org/licenses/by-sa/4.0/')
    $w.WriteLine('Local RST snapshot from Blender MCP, repackaged without image assets. Search excerpts are reformatted.')
    }
  } finally {$w.Dispose()}
} finally {$archive.Dispose()}
[IO.File]::Copy($temp,$out,$true)
Remove-Item -LiteralPath $temp
Write-Output "Packed $($files.Count) RST files into $out"
