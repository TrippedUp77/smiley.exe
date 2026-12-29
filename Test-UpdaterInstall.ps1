param(
 [Parameter(Mandatory)][string]$PreviousSetup,
 [Parameter(Mandatory)][string]$CandidateSetup,
 [Parameter(Mandatory)][string]$Fixture,
 [string]$PreviousVersion="0.4.0-rc.2",
 [string]$CandidateVersion=""
)
$ErrorActionPreference='Stop'
if (!$CandidateVersion){$CandidateVersion=(Get-Item -LiteralPath $CandidateSetup).VersionInfo.ProductVersion}
if (!$CandidateVersion){throw 'Candidate version metadata missing'}
$realShortcut=Join-Path ([Environment]::GetFolderPath('Programs')) 'Smiley.lnk'
$before=if(Test-Path $realShortcut){(Get-FileHash $realShortcut).Hash}else{''}
$root=(New-Item -ItemType Directory -Path "$PSScriptRoot\lab\updater-$([guid]::NewGuid())" -Force).FullName
$oldHome=$env:SMILEY_HOME
$env:SMILEY_HOME="$root\Smiley"
function Install-Isolated($path){
 $log=Join-Path $root ("setup-"+[guid]::NewGuid().ToString("N")+".txt"); $process=Start-Process -FilePath $path -WindowStyle Hidden -ArgumentList '--quiet' -RedirectStandardOutput $log -PassThru
 if(!$process.WaitForExit(60000)){throw "Setup timeout (PID $($process.Id))"}
 if($process.ExitCode){throw "Setup failed ($($process.ExitCode)): $(Get-Content $log -Raw)"}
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
 New-Item -ItemType Directory "$root\Install\Startup","$root\Install\Desktop","$root\Install\TaskBar" -Force|Out-Null
 $startup="$root\Install\Startup\Smiley Host.lnk";$desktop="$root\Install\Desktop\Smiley.lnk"
 foreach($pair in @(@($startup,'smiley-host.exe'),@($desktop,'Smiley.exe'))){
   $sc=$ws.CreateShortcut($pair[0]);$sc.TargetPath="$old\$($pair[1])";$sc.IconLocation="$old\$($pair[1]),0";$sc.Save()
 }
 $custom="$root\Install\Desktop\My custom Smiley launcher.lnk"
 $pin="$root\Install\TaskBar\Smiley pinned.lnk"
 $unrelated="$root\Install\Desktop\Unrelated shortcut.lnk"
 $c=$ws.CreateShortcut($custom);$c.TargetPath="$old\Smiley.exe";$c.Arguments='--confirm-exit';$c.Description='Custom user label';$c.IconLocation="$old\smiley-image.exe,0";$c.WorkingDirectory=$root;$c.Save()
 $c=$ws.CreateShortcut($pin);$c.TargetPath="$old\Smiley.exe";$c.Save()
 $c=$ws.CreateShortcut($unrelated);$c.TargetPath="$old\smiley-image.exe";$c.Save()
 $unrelatedHash=(Get-FileHash $unrelated).Hash
 $hashes=Get-ChildItem $old,$env:SMILEY_HOME -Recurse -File|Sort-Object FullName|Get-FileHash
 $launchRoot="$root\Install\Programs\Smiley"
 # RC3 and later already have permanent launchers; the upgrade must not rewrite them.
 $priorStable=@($shortcut,"$launchRoot\Smiley.exe","$launchRoot\smiley-host.exe","$launchRoot\launcher.sha256") | Where-Object {Test-Path -LiteralPath $_} | Get-FileHash
 if (!(Test-Path -LiteralPath "$launchRoot\launcher.sha256")){$priorStable=@()}
 Install-Isolated (Resolve-Path $CandidateSetup).Path
 $new="$root\Install\Programs\Smiley\$CandidateVersion"
 if($priorStable.Count){
   $priorAfter=$priorStable|ForEach-Object{Get-FileHash -LiteralPath $_.Path}
   if(Compare-Object $priorStable $priorAfter -Property Path,Hash){throw 'Upgrade rewrote existing permanent launcher or Start shortcut bytes'}
 }
 if(! (Test-Path "$new\Smiley.exe")){throw 'Candidate manager missing'}
 if(($ws.CreateShortcut($shortcut)).TargetPath -ne "$launchRoot\Smiley.exe"){throw 'Start link not updated'}
 if(($ws.CreateShortcut($startup)).TargetPath -ne "$launchRoot\smiley-host.exe"){throw 'Startup link not migrated'}
 if(($ws.CreateShortcut($desktop)).TargetPath -ne "$launchRoot\Smiley.exe"){throw 'Desktop link not migrated'}
 $after=Get-ChildItem $old,$env:SMILEY_HOME -Recurse -File|Sort-Object FullName|Get-FileHash
 if(Compare-Object $hashes $after -Property Path,Hash){throw 'Previous binaries or user data changed'}
 $props=& "$new\smileyctl.exe" props $id|ConvertFrom-Json
 if($LASTEXITCODE -or $props.scaling -ne 2){throw 'Wallpaper property not retained'}
 foreach($binary in Get-ChildItem "$new\*.exe","$new\*.dll"){
   $sum=(Get-FileHash $binary.FullName).Hash
   if("$sum  $($binary.Name)" -notin (Get-Content "$new\SHA256SUMS.txt")){throw "Installed hash mismatch $binary"}
 }
 $c=$ws.CreateShortcut($custom);if($c.TargetPath -ne "$launchRoot\Smiley.exe" -or $c.Arguments -ne '--confirm-exit' -or $c.Description -ne 'Custom user label' -or $c.IconLocation -notlike "$old\smiley-image.exe,*" -or $c.WorkingDirectory -ne $root){throw 'Custom shortcut properties changed'}
 if(($ws.CreateShortcut($pin)).TargetPath -ne "$launchRoot\Smiley.exe"){throw 'Recognizable taskbar pin target did not migrate'}
 $shell=New-Object -ComObject Shell.Application
 $identity=$shell.Namespace((Split-Path $pin)).ParseName((Split-Path $pin -Leaf)).ExtendedProperty("System.AppUserModel.ID")
 if($identity -ne "TrippedUp77.Smiley"){throw "Taskbar shortcut identity mismatch ($identity)"}
 if((Get-FileHash $unrelated).Hash -ne $unrelatedHash){throw 'Unrelated shortcut changed'}
 if((Get-Content "$launchRoot\current-version.txt" -Raw).Trim() -ne $CandidateVersion){throw 'Stable launcher current-version pointer incorrect'}
 $stable=@($shortcut,$startup,$desktop,$custom,$pin,"$launchRoot\Smiley.exe","$launchRoot\smiley-host.exe","$launchRoot\launcher.sha256")|Get-FileHash
 $output=Join-Path $root 'resolve.txt'
 $proc=Start-Process "$launchRoot\Smiley.exe" -ArgumentList '--resolve-target' -WindowStyle Hidden -RedirectStandardOutput $output -PassThru
 if(!$proc.WaitForExit(5000) -or $proc.ExitCode -ne 0 -or (Get-Content $output -Raw).Trim() -notlike "*\$CandidateVersion\Smiley.exe"){throw 'Stable launcher did not resolve current version'}
 Install-Isolated (Resolve-Path $CandidateSetup).Path
 $afterStable=@($shortcut,$startup,$desktop,$custom,$pin,"$launchRoot\Smiley.exe","$launchRoot\smiley-host.exe","$launchRoot\launcher.sha256")|Get-FileHash
 if(Compare-Object $stable $afterStable -Property Path,Hash){throw 'Repeated update rewrote stable shortcuts or launcher files'}
 'PASS: isolated upgrade preserved previous binaries and wallpaper data; Start, login, desktop, custom shortcut and recognized taskbar pin use permanent targets. Custom args, icon, working directory, description and unrelated shortcut preserved. Launcher target resolved and repeated installation left stable link bytes unchanged.'
}finally {
 $env:SMILEY_HOME=$oldHome
 $afterLink=if(Test-Path $realShortcut){(Get-FileHash $realShortcut).Hash}else{''}
 if($before -ne $afterLink){throw 'Real Start Menu shortcut changed'}
}
