param([int]$Minutes=3)
$ErrorActionPreference='Stop'
$env:SMILEY_HOME="$PSScriptRoot\lab\data"
$ctl="$PSScriptRoot\target\release\smileyctl.exe"
$picture=(& $ctl list | Where-Object {$_ -match ' \| Image \| thumbnail$'} | Select-Object -First 1)
if (!$picture) { throw 'Import a test thumbnail.jpg first' }
if ((& $ctl status) -notmatch '^host=0x0 '){throw "Lab already running"}
function Get-TestChild{
 $line=& $ctl status
 if ($line -notmatch 'Playing . pid (\d+)'){throw $line}
 $player=Get-Process -Id ([int]$Matches[1])
 if ($player.Path -ne "$PSScriptRoot\target\release\smiley-image.exe"){throw 'Unexpected player'}
 return $player
}
try{
 & $ctl select $picture.Substring(0,64) --always
 Start-Sleep -Seconds 2
 $player=Get-TestChild
 Write-Host "Simulating unexpected exit of test image player $($player.Id)"
 $player.Kill()
 Start-Sleep -Seconds 5
 $new=Get-TestChild
 if ($new.Id -eq $player.Id){throw 'Recovery failed'}
 Write-Host "New player $($new.Id)"
 $hostProcess=Get-Process smiley-host | Where-Object Path -eq "$PSScriptRoot\target\release\smiley-host.exe"
 if (@($hostProcess).Count -ne 1){throw 'Expected one lab host'}
 $samples=foreach($i in 0..($Minutes*6)){
  $hostProcess.Refresh();$new.Refresh()
  if($hostProcess.HasExited -or $new.HasExited){throw 'Early exit'}
  [pscustomobject]@{Seconds=10*$i;HostWS=$hostProcess.WorkingSet64/1MB;HostPrivate=$hostProcess.PrivateMemorySize64/1MB;HostHandles=$hostProcess.HandleCount;HostCPU=$hostProcess.CPU;PlayerWS=$new.WorkingSet64/1MB;PlayerPrivate=$new.PrivateMemorySize64/1MB;PlayerHandles=$new.HandleCount;PlayerCPU=$new.CPU}
  if($i -lt $Minutes*6){Start-Sleep -Seconds 10}
 }
 $samples | Export-Csv "$PSScriptRoot\lab\soak.csv"
 # Only terminate our own freshly created lab instance. Check its job cleans up the child.
 if((Get-CimInstance Win32_Process -Filter "ProcessId=$($new.Id)").ParentProcessId -ne $hostProcess.Id){throw 'Wrong parent'}
 $hostProcess.Kill()
 if (!$new.WaitForExit(5000)){throw 'Orphaned child'}
 Write-Host 'Job closed cleanly'
}finally{if ((& $ctl status) -notmatch '^host=0x0 '){& $ctl quit}}

