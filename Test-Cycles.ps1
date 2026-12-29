param([Parameter(Mandatory)][string]$Bin,[string]$Label="candidate",[int]$Count=10)
$ErrorActionPreference='Stop'
$env:SMILEY_HOME=(New-Item -ItemType Directory "$PSScriptRoot\lab\cycles-$([guid]::NewGuid())").FullName
$c="$Bin\smileyctl.exe"
if((& $c status) -notmatch '^host=0x0 '){throw 'Busy lab'}
$v=(Get-Item "$Bin\Smiley.exe").VersionInfo.ProductVersion
Set-Content "$env:SMILEY_HOME\release-notes-$v.seen" $v -NoNewline
$ids=foreach($f in 'middle.mp4','middle.webm'){
 $msg=& $c import "$PSScriptRoot\lab\loop-test\$f"
 if($msg -notmatch '([a-f0-9]{64})'){throw 'Import failed'}
 $Matches[1]
}
function Get-Player {
 $state=& $c status
 if($state -notmatch 'Playing .*pid (\d+)'){throw $state}
 Get-Process -Id ([int]$Matches[1])
}
try{
 & $c select $ids[0] --always
 Start-Sleep -Seconds 3
 $player=Get-Player
 $bg=Get-Process smiley-host |Where-Object Path -eq "$Bin\smiley-host.exe"
 if(@($bg).Count -ne 1){throw 'Wrong host'}
 $rows=foreach($i in 1..$Count){
  & $c select $ids[($i%2)] --always
  Start-Sleep -Milliseconds 1550
  if(!$player.HasExited){throw 'Previous player still open'}
  $player=Get-Player
  & $c pause
  Start-Sleep -Milliseconds 360
  if((& $c status) -notmatch 'Paused'){throw 'Pause failed'}
  & $c resume
  Start-Sleep -Milliseconds 520
  if((Get-Player).Id -ne $player.Id){throw 'Unexpected restart'}
  $gui=Start-Process "$Bin\Smiley.exe" -WindowStyle Normal -PassThru
  Start-Sleep -Milliseconds 1150
  foreach($proc in $bg,$player,$gui){
   $proc.Refresh()
   if($proc.HasExited){throw 'Unexpected exit'}
   [pscustomobject]@{cycle=$i;role=$proc.ProcessName;privateMiB=[math]::Round($proc.PrivateMemorySize64/1MB,2);workingMiB=[math]::Round($proc.WorkingSet64/1MB,2);handles=$proc.HandleCount;threads=$proc.Threads.Count}
  }
  if(!$gui.CloseMainWindow() -or !$gui.WaitForExit(3000)){throw 'GUI close failed'}
 }
 $rows|Export-Csv "$PSScriptRoot\lab\$Label.csv"
 $rows|Where-Object cycle -in 1,2,$Count|Format-Table
}finally{
 & $c quit
 Start-Sleep -Seconds 2
 if(!$bg.HasExited -or !$player.HasExited){throw 'Cleanup failed'}
}
