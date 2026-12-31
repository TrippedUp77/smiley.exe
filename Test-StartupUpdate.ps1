param([Parameter(Mandatory)][string]$PreviousSetup,[string]$Fixture="$PSScriptRoot\lab\loop-test\middle.mp4")
$ErrorActionPreference='Stop'
if((Get-FileHash $PreviousSetup).Hash -ne '9E34E8AAA0273925DB2D22A5E2A6EA1A747690FEA010E2F7CF06156E73152C6C'){throw 'Expected official RC7 installer'}
$candidateSetup="$PSScriptRoot\dist\0.4.7\SmileySetup.exe"
if((Get-Item -LiteralPath $candidateSetup).VersionInfo.ProductVersion -cne '0.4.7'){throw 'Expected stable 0.4.7 installer'}
$fixturePath=(Resolve-Path -LiteralPath $Fixture).Path
$root=(New-Item -ItemType Directory "$PSScriptRoot\lab\cold-$([guid]::NewGuid())").FullName
$prev=$env:SMILEY_HOME
try{
 $env:SMILEY_HOME="$root\data"
 $p=Start-Process $PreviousSetup -ArgumentList '--quiet' -WindowStyle Hidden -PassThru -Wait
 if($p.ExitCode){throw 'Lab setup failed'}
 $program="$root\Install\Programs\Smiley"
 $old="$program\0.4.1-rc.7"
 $msg=& "$old\smileyctl.exe" import $fixturePath
 if($msg -notmatch '([a-f0-9]{64})'){throw 'Missing isolated MP4'}
 $id=$Matches[1]
 & "$old\smileyctl.exe" set $id saturation 45
 @{selected=$id;trusted=@();always=$true}|ConvertTo-Json|Set-Content "$env:SMILEY_HOME\settings.json"
 @{favorite=$true;name='Kept'}|ConvertTo-Json|Set-Content "$env:SMILEY_HOME\tag-$id.json"
 function Get-Snapshot {
  Get-ChildItem "$env:SMILEY_HOME",$old,"$root\Install\Start Menu" -File -Recurse|Where-Object Name -ne 'status.txt'|Get-FileHash
  Get-FileHash "$program\Smiley.exe","$program\smiley-host.exe","$program\launcher.sha256"
 }
 $before=Get-Snapshot
 & cargo test --release --locked --offline -p smiley --lib staged_upgrade_and_rollback -- --ignored --nocapture
 if($LASTEXITCODE){throw 'Startup transaction failed'}
 $after=Get-Snapshot
 $newIds=@('bdaecf6a865e5984478694aa117e6486d805e93721d98a51dc5408e053377806','3b83084b6b0ceb52e18c8e6379683e993661a8830236b2dfa8874b5c5b6607c6','bc06be80b08b1710498b7e3603bd323abb0165c1520a5b594e3fb04bc128eb02')
 $added=@(Compare-Object $before $after -Property Path,Hash)
 if($added.Count -ne 21){throw "Expected 21 added files, got $($added.Count)"}
 foreach($change in $added){
  if($change.SideIndicator -ne '=>'){throw 'Previous file changed'}
  $relative=[IO.Path]::GetRelativePath($env:SMILEY_HOME,$change.Path)
  if($relative -match '^(raptor|starter)-[a-f0-9]{64}\.done$|^raptors-inputfix-v1\.done$'){continue}
  if($relative -match '^library\\([a-f0-9]{64})\\files\\[^\\]+$|^tag-([a-f0-9]{64})\.json$'){
   if(($Matches[1] ?? $Matches[2]) -in $newIds){continue}
  }
  throw "Unexpected added file $relative"
 }
 foreach($newId in $newIds){if(!(Get-Content "$env:SMILEY_HOME\tag-$newId.json" -Raw|ConvertFrom-Json).favorite){throw 'Missing new favorite'}}
 "Staged upgrade, retry and rollback passed. $($before.Count) files unchanged."
}finally{$env:SMILEY_HOME=$prev}
