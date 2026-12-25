param([string]$Bin="$PSScriptRoot\dist\Smiley",[string]$Label="after")
$ErrorActionPreference="Stop"
$env:SMILEY_HOME="$PSScriptRoot\lab\grid-baseline"
$c="$Bin\smileyctl.exe"
$id=(Get-Content "$env:SMILEY_HOME\settings.json" -Raw|ConvertFrom-Json).selected
if ((Get-FileHash "$env:SMILEY_HOME\library\$id\files\RedRaptor.exe").Hash -ne "DD3205E11AFB1C24E8FDBE5654A520CDC999FCE1312E68D7744E05A64E4E2B38" -or (& $c status) -notmatch '^host=0x0 '){throw 'Check fixture or test session'}
try{
 & $c select $id --always
 $ui=Start-Process "$Bin\Smiley.exe" -WindowStyle Normal -PassThru
 Start-Sleep -Seconds 6
 $status=& $c status
 $status
 if($status -notmatch 'Playing .*pid (\d+)'){throw 'No native playback'}
 $eye=Get-Process -Id ([int]$Matches[1])
 $hp=Get-Process smiley-host|Where-Object Path -eq "$Bin\smiley-host.exe"
 $tree=@($ui,$hp,$eye)
 $data=foreach($n in 0..10){
  foreach($proc in $tree){
   $proc.Refresh()
   [pscustomobject]@{sample=$n;name=$proc.ProcessName;ws=[math]::Round($proc.WorkingSet64/1MB,2);private=[math]::Round($proc.PrivateMemorySize64/1MB,2);cpu=$proc.TotalProcessorTime.TotalMilliseconds;handles=$proc.HandleCount;threads=$proc.Threads.Count}
  }
  if($n -lt 10){Start-Sleep -Seconds 1}
 }
 $data|Export-Csv "$PSScriptRoot\lab\$Label.csv" -NoTypeInformation
 $data|Where-Object sample -in 0,10|Format-Table
 try{
 $gpu=Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine
 foreach ($proc in $tree){$row=$gpu|Where-Object Name -Like "pid_$($proc.Id)_*";"$($proc.ProcessName) GPU rows $($row.Count), max $(($row|Measure-Object UtilizationPercentage -Maximum).Maximum)"}
 }catch{"GPU counter unavailable"}
}finally{& $c quit;Start-Sleep -Seconds 2; & $c status}
