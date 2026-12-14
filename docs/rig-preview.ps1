# Orthographic diagram of the two rest hierarchies read back from saved .blend files.
Add-Type -AssemblyName System.Drawing
$canvas=[Drawing.Bitmap]::new(1200,680)
$g=[Drawing.Graphics]::FromImage($canvas)
$g.SmoothingMode=[Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.Clear([Drawing.Color]::FromArgb(19,27,42))
$heading=[Drawing.Font]::new("Segoe UI",17,[Drawing.FontStyle]::Bold)
$body=[Drawing.Font]::new("Segoe UI",12)
$cyan=[Drawing.Pen]::new([Drawing.Color]::FromArgb(71,211,211),3)
$orange=[Drawing.Pen]::new([Drawing.Color]::FromArgb(249,183,94),1)
$g.DrawString("Rest skeletons   /   saved Blender projects",$heading,[Drawing.Brushes]::White,30,18)
$g.DrawString("Turquoise   Rust Pro      •      Gold   Python reference      •      Lines overlap where joint positions agree",$body,[Drawing.Brushes]::LightGray,31,61)
$index=0
foreach($fixture in 'basic_human','human','basic_quadruped'){
 $pair=Get-Content "target/rig-study/$fixture-rest.json" -Raw | ConvertFrom-Json
 $center=200+400*$index
 $g.DrawString(@('Basic human','Human','Quadruped')[$index],$heading,[Drawing.Brushes]::White,$center-165,106)
 $g.DrawString("$($pair[0].Count) bones",$body,[Drawing.Brushes]::LightGray,$center-165,142)
 $axis=if($index -eq 2){1}else{0}
 $horizontal=foreach($b in $pair[0]){$b.head[$axis];$b.tail[$axis]}
 $vertical=foreach($b in $pair[0]){$b.head[2];$b.tail[2]}
 $x=$horizontal|Measure-Object -Minimum -Maximum
 $z=$vertical|Measure-Object -Minimum -Maximum
 $s=[Math]::Min(350.0/($x.Maximum-$x.Minimum),430.0/($z.Maximum-$z.Minimum))
 $cx=$center-$s*($x.Minimum+$x.Maximum)/2
 $cz=406+$s*($z.Minimum+$z.Maximum)/2
 foreach($side in 1,0){
  $pen=if($side -eq 1){$cyan}else{$orange}
  foreach($b in $pair[$side]){
   $g.DrawLine($pen,[single]($cx+$s*$b.head[$axis]),[single]($cz-$s*$b.head[2]),[single]($cx+$s*$b.tail[$axis]),[single]($cz-$s*$b.tail[2]))
  }
 }
 $index++
}
$canvas.Save("$PWD/docs/rig-preview.png",[Drawing.Imaging.ImageFormat]::Png)
$g.Dispose()
$canvas.Dispose()
