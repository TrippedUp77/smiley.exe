param([string]$Bin="$PSScriptRoot\target\release",[string]$Label="rc",[int]$Soak=0)
$ErrorActionPreference="Stop"
$env:SMILEY_HOME="$PSScriptRoot\lab\data"
$c="$Bin\smileyctl.exe"
if((& $c status) -notmatch '^host=0x0 '){throw 'Lab busy'}
$native=(Get-Item "$env:SMILEY_HOME\library\6e5436c1*").Name
if((Get-FileHash "$env:SMILEY_HOME\library\$native\files\RedRaptor.exe").Hash -ne 'DD3205E11AFB1C24E8FDBE5654A520CDC999FCE1312E68D7744E05A64E4E2B38'){throw 'Unrecognized test player'}
$cfg="$env:SMILEY_HOME\settings.json"
$original=[IO.File]::ReadAllBytes($cfg)
$csv="$PSScriptRoot\lab\$Label.csv"
if(Test-Path $csv){throw 'Choose new label'}
function Measure-Set($case,$round,$count){
 Start-Sleep -Seconds 5
 $status=& $c status
 "$case $round $status"
 $tree=@(Get-Process Smiley,smiley-host -ErrorAction Ignore|Where-Object { $_.Path -in "$Bin\Smiley.exe","$Bin\smiley-host.exe"})
 if($case -notin 'Tray','Library'){
  if($status -notmatch 'Playing .*pid (\d+).*3840 . 2400'){throw $status}
  $tree+=Get-Process -Id ([int]$Matches[1])
  if($case -eq 'Web'){
   $procs=Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'"
   do{$sub=$procs|Where-Object {$_.ParentProcessId -in $tree.Id -and $_.ProcessId -notin $tree.Id};foreach($proc in $sub){$tree+=Get-Process -Id $proc.ProcessId -ErrorAction Ignore}}while($sub)
  }
 }
 $clock=[Diagnostics.Stopwatch]::StartNew()
 for($i=0;$i -le $count;$i++){
  if($i){Start-Sleep -Seconds 1}
  $gpu=Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -ErrorAction SilentlyContinue
  $time=$clock.ElapsedMilliseconds
  foreach($proc in $tree){
   if(!$proc){continue}
   $proc.Refresh()
   if($proc.HasExited){continue}
   $g=$gpu|Where-Object Name -Like "pid_$($proc.Id)_*"
   [pscustomobject]@{work=$case;round=$round;i=$i;ms=$time;proc=$proc.ProcessName;id=$proc.Id;ws=$proc.WorkingSet64;private=$proc.PrivateMemorySize64;cpu=$proc.TotalProcessorTime.TotalMilliseconds;handles=$proc.HandleCount;gpu=($g|Measure-Object UtilizationPercentage -Maximum).Maximum}|Export-Csv $csv -Append
  }
 }
}
try{
 foreach($r in 1,2){
  $conf=Get-Content $cfg -Raw|ConvertFrom-Json
  $conf.selected=''
  $conf|ConvertTo-Json|Set-Content $cfg
  & $c reload
  Measure-Set Tray $r 5
  $gui=Start-Process "$Bin\Smiley.exe" -WindowStyle Normal -PassThru
  Measure-Set Library $r 5
  [void]$gui.CloseMainWindow()
  if(!$gui.WaitForExit(5000)){throw 'GUI alive'}
  foreach($case in 'Native','Video','Web'){
   $id=switch($case){Native{$native}Video{(Get-Item "$env:SMILEY_HOME\library\fdf397*").Name}Web{(Get-Item "$env:SMILEY_HOME\library\0486fa*").Name}}
   & $c select $id --always --trust-this-digest
   if($LASTEXITCODE){throw "Failed $case"}
   Measure-Set $case $r 5
  }
 }
 if($Soak){
  $video=(Get-Item "$env:SMILEY_HOME\library\d934f*").Name
  & $c select $video --always
  Start-Sleep -Seconds 2
  & $c set $video brightness 110|Out-Null
  & $c set $video saturation 60|Out-Null
  if($LASTEXITCODE){throw "Cannot apply filters"}
  Measure-Set Soak 1 $Soak
  & $c reset $video|Out-Null
 }
}finally{
 & $c quit
 Start-Sleep -Seconds 2
 [IO.File]::WriteAllBytes($cfg,$original)
 & $c status
}
