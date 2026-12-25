param([string]$Bin="$PSScriptRoot\target\release")
$ErrorActionPreference='Stop'
$case=(New-Item -ItemType Directory "$PSScriptRoot\lab\invalid-$([guid]::NewGuid())").FullName
$env:SMILEY_HOME="$case\data"
$c="$Bin\smileyctl.exe"
if((& $c status) -notmatch '^host=0x0 '){throw 'Lab busy'}
'broken'|Set-Content "$case\broken.mp4"
$result=& $c import "$case\broken.mp4"
if($LASTEXITCODE -or $result -notmatch '([a-f0-9]{64})'){throw 'Failed to prepare bad clip'}
$id=$Matches[1]
try{
 & $c select $id --always
 $last=''
 foreach($i in 1..50){
  Start-Sleep -Seconds 1
  $state=& $c status
  if($state -ne $last){$state;$last=$state}
  if($state -match 'Stopped after 4 errors'){break}
 }
 Get-Content "$env:SMILEY_HOME\video-error.txt"
 if($state -notmatch 'Stopped after 4 errors.*Video playback failed'){throw 'Retries or user feedback failed'}
}finally{
 & $c quit
 Start-Sleep -Seconds 2
 & $c status
}
