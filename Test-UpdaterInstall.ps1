param(
 [Parameter(Mandatory)][string]$PreviousSetup,
 [Parameter(Mandatory)][string]$CandidateSetup,
 [Parameter(Mandatory)][string]$Fixture,
 [string]$PreviousVersion="0.4.0-rc.2"
)
$ErrorActionPreference='Stop'
$realShortcut=Join-Path ([Environment]::GetFolderPath('Programs')) 'Smiley.lnk'
$before=if(Test-Path $realShortcut){(Get-FileHash $realShortcut).Hash}else{''}
$root=(New-Item -ItemType Directory -Path "$PSScriptRoot\lab\updater-$([guid]::NewGuid())" -Force).FullName
$oldHome=$env:SMILEY_HOME
$env:SMILEY_HOME="$root\Smiley"
function Install-Isolated($path){
 $process=Start-Process -FilePath $path -WindowStyle Hidden -ArgumentList '--quiet' -PassThru
 if(!$process.WaitForExit(60000)){throw "Setup timeout (PID $($process.Id))"}
 if($process.ExitCode){throw "Setup failed ($($process.ExitCode))"}
}
try {
 Install-Isolated (Resolve-Path $PreviousSetup).Path
 $old="$root\Install\Programs\Smiley\$PreviousVersion"
 $oldCtl="$old\smileyctl.exe"
 $result=& $oldCtl import (Resolve-Path $Fixture).Path
 if($LASTEXITCODE -or $result -notmatch '([a-f0-9]{64})'){throw 'Previous fixture import failed'}
 $id=$Matches[1]
 & $oldCtl set $id scaling 2|Out-Null
 if($LASTEXITCODE){throw 'Previous property setup failed'}
 @{selected=$id;trusted=@();always=$false}|ConvertTo-Json|Set-Content "$env:SMILEY_HOME\settings.json"
 @{favorite=$true;name='Updater keepsake'}|ConvertTo-Json|Set-Content "$env:SMILEY_HOME\tag-$id.json"
 $shortcut="$root\Install\Start Menu\Smiley.lnk"
 $ws=New-Object -ComObject WScript.Shell
 New-Item -ItemType Directory "$root\Install\Startup","$root\Install\Desktop" -Force|Out-Null
 $startup="$root\Install\Startup\Smiley Host.lnk";$desktop="$root\Install\Desktop\Smiley.lnk"
 foreach($pair in @(@($startup,'smiley-host.exe'),@($desktop,'Smiley.exe'))){
   $sc=$ws.CreateShortcut($pair[0]);$sc.TargetPath="$old\$($pair[1])";$sc.IconLocation="$old\$($pair[1]),0";$sc.Save()
 }
 $hashes=Get-ChildItem $old,$env:SMILEY_HOME -Recurse -File|Sort-Object FullName|Get-FileHash
 Install-Isolated (Resolve-Path $CandidateSetup).Path
 $new="$root\Install\Programs\Smiley\0.4.1-rc.2"
 if(! (Test-Path "$new\Smiley.exe")){throw 'Candidate manager missing'}
 if(($ws.CreateShortcut($shortcut)).TargetPath -ne "$new\Smiley.exe"){throw 'Start link not updated'}
 if(($ws.CreateShortcut($startup)).TargetPath -ne "$new\smiley-host.exe"){throw 'Startup link not migrated'}
 if(($ws.CreateShortcut($desktop)).TargetPath -ne "$new\Smiley.exe"){throw 'Desktop link not migrated'}
 $after=Get-ChildItem $old,$env:SMILEY_HOME -Recurse -File|Sort-Object FullName|Get-FileHash
 if(Compare-Object $hashes $after -Property Path,Hash){throw 'Previous binaries or user data changed'}
 $props=& "$new\smileyctl.exe" props $id|ConvertFrom-Json
 if($LASTEXITCODE -or $props.scaling -ne 2){throw 'Wallpaper property not retained'}
 foreach($binary in Get-ChildItem "$new\*.exe","$new\*.dll"){
   $sum=(Get-FileHash $binary.FullName).Hash
   if("$sum  $($binary.Name)" -notin (Get-Content "$new\SHA256SUMS.txt")){throw "Installed hash mismatch $binary"}
 }
 'PASS: installed previous release, imported and customised fixture, installed candidate, verified all previous binary/data hashes and new shortcut targets; no wallpaper host launched.'
}finally {
 $env:SMILEY_HOME=$oldHome
 $afterLink=if(Test-Path $realShortcut){(Get-FileHash $realShortcut).Hash}else{''}
 if($before -ne $afterLink){throw 'Real Start Menu shortcut changed'}
}
