param([Parameter(Mandatory)][string]$PreviousSetup)
$ErrorActionPreference='Stop'
if((Get-FileHash $PreviousSetup).Hash -ne '1E13015AA8A619EE8BFB9AD2F32E7E37FBADFF85C836D51211FEA181BFFDB1F6'){throw 'Expected official RC6 installer'}
$root=(New-Item -ItemType Directory "$PSScriptRoot\lab\cold-$([guid]::NewGuid())").FullName
$prev=$env:SMILEY_HOME
try{
 $env:SMILEY_HOME="$root\data"
 $p=Start-Process $PreviousSetup -ArgumentList '--quiet' -WindowStyle Hidden -PassThru -Wait
 if($p.ExitCode){throw 'Lab setup failed'}
 $program="$root\Install\Programs\Smiley"
 $old="$program\0.4.1-rc.6"
 $msg=& "$old\smileyctl.exe" import "$PSScriptRoot\lab\loop-test\middle.mp4"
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
 if(Compare-Object $before $after -Property Path,Hash){throw 'Isolated data changed'}
 "Staged upgrade, retry and rollback passed. $($before.Count) files unchanged."
}finally{$env:SMILEY_HOME=$prev}
