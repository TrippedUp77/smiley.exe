param([string]$Package="",[string]$Previous="$PSScriptRoot\dist\Smiley")
$ErrorActionPreference='Stop'
if (!$Package){$version=[regex]::Match((Get-Content "$PSScriptRoot\media\Cargo.toml" -Raw),'(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value;$Package="$PSScriptRoot\dist\$version"}
$version=(Get-Item -LiteralPath "$Package\SmileySetup.exe").VersionInfo.ProductVersion
if (!$version){throw 'Missing candidate version'}
$ws=New-Object -ComObject WScript.Shell
$start=Join-Path ([Environment]::GetFolderPath('Programs')) 'Smiley.lnk'
$before=if(Test-Path $start){(Get-FileHash $start).Hash}else{''}
foreach($mode in 'clean','upgrade'){
 $root=(New-Item -ItemType Directory "$PSScriptRoot\lab\$mode-$([guid]::NewGuid())").FullName
 $env:SMILEY_HOME="$root\Smiley"
 $link="$root\Install\Start Menu\Smiley.lnk"
 $startup="$root\Install\Startup\Smiley Host.lnk"
 $desktop="$root\Install\Desktop\Smiley.lnk"
 New-Item -ItemType Directory "$root\Install\Startup","$root\Install\Desktop"|Out-Null
 $dir="$root\Install\Programs\Smiley\$version"
 $stable="$root\Install\Programs\Smiley"
 $inputDir=New-Item -ItemType Directory "$root\Setup"
 $standalone="$inputDir\SmileySetup.exe"
 Copy-Item "$Package\SmileySetup.exe" $standalone
 if($mode -eq 'upgrade'){
  $old="$root\Install\Programs\Smiley\0.3.2"
  if((Get-Item "$Previous\Smiley.exe").VersionInfo.ProductVersion -notlike '0.3.2*'){throw 'Need 0.3.2 for upgrade'}
  New-Item -ItemType Directory "$root\Install\Start Menu",$old|Out-Null
  Copy-Item "$Previous\*" $old
  $sc=$ws.CreateShortcut($link);$sc.TargetPath="$old\Smiley.exe";$sc.Description="Because it makes you smile.";$sc.Save()
  $sc=$ws.CreateShortcut($startup);$sc.TargetPath="$old\smiley-host.exe";$sc.IconLocation="$old\smiley-host.exe,0";$sc.Save()
  $sc=$ws.CreateShortcut($desktop);$sc.TargetPath="$old\Smiley.exe";$sc.IconLocation="$old\Smiley.exe,0";$sc.Save()
  $result=& "$old\smileyctl.exe" import "$PSScriptRoot\lab\loop-test\middle.mp4"
  if($LASTEXITCODE -or $result -notmatch '([a-f0-9]{64})'){throw 'Old import failed'}
  $id=$Matches[1]
  & "$old\smileyctl.exe" set $id scaling 2|Out-Null
  @{selected=$id;trusted=@();always=$false}|ConvertTo-Json|Set-Content "$env:SMILEY_HOME\settings.json"
  @{favorite=$true;name='Keepsake'}|ConvertTo-Json|Set-Content "$env:SMILEY_HOME\tag-$id.json"
  $hashes=Get-ChildItem $old,$env:SMILEY_HOME -Recurse -File|Sort-Object FullName|Get-FileHash
 }
 foreach($i in 1..2){
  $p=Start-Process $standalone -WindowStyle Hidden -ArgumentList '--quiet' -Wait -PassThru
  if($p.ExitCode){throw "Setup failed $mode $($p.ExitCode)"}
  if($mode -eq 'upgrade'){
   foreach($path in $startup,$desktop){
    $exe=if($path -eq $startup){"$stable\smiley-host.exe"}else{"$stable\Smiley.exe"}
    $opt=$ws.CreateShortcut($path)
    if($opt.TargetPath -ne $exe -or $opt.IconLocation -notlike "$exe,*"){throw "Old shortcut retained $path"}
   }
  }else{
   if(Test-Path $startup){throw 'Unexpected login shortcut'}
   if($i -eq 1){
    if(Test-Path $desktop){throw 'Unexpected desktop shortcut'}
    $sc=$ws.CreateShortcut($desktop);$sc.TargetPath=$standalone;$sc.Save()
    $custom=(Get-FileHash $desktop).Hash
   }elseif((Get-FileHash $desktop).Hash -ne $custom){throw 'Changed unrelated link'}
  }
  $lnk=$ws.CreateShortcut($link)
  if($lnk.TargetPath -ne "$stable\Smiley.exe" -or $lnk.IconLocation -notlike "$stable\Smiley.exe,*" -or $lnk.Description -ne 'Because it makes you smile.'){throw 'Bad shortcut'}
  $files=Get-ChildItem "$dir\*.exe","$dir\*.dll"
  if($files.Count -ne 7){throw 'Missing files'}
  foreach($f in $files){if((Get-FileHash $f.FullName).Hash -ne (Get-FileHash "$Package\Smiley\$($f.Name)").Hash){throw 'Incorrect installed binary'}}
 }
 if($mode -eq 'upgrade'){
  $after=Get-ChildItem $old,$env:SMILEY_HOME -Recurse -File|Sort-Object FullName|Get-FileHash
  if(Compare-Object $hashes $after -Property Path,Hash){throw 'User data or old program changed'}
  $v=& "$dir\smileyctl.exe" props $id|ConvertFrom-Json
  if($v.scaling -ne 2 -or $v.brightness -ne 100 -or $v.saturation -ne 100){throw 'Missing inherited video settings'}
 }
 if((& "$dir\smileyctl.exe" status) -notmatch '^host=0x0 '){throw 'Lab host busy'}
 if($mode -eq 'upgrade'){
  $launcher=Start-Process ($ws.CreateShortcut($startup).TargetPath) -WindowStyle Hidden -PassThru
  if(!$launcher.WaitForExit(5000) -or $launcher.ExitCode){throw "Startup launcher failed"}
  Start-Sleep -Seconds 1
  $bg=Get-Process smiley-host -ErrorAction SilentlyContinue|Where-Object {$_.Path -eq "$dir\smiley-host.exe"}|Select-Object -First 1
  if(!$bg){throw "Startup launcher did not start the selected host"}
  try{
   Start-Sleep -Seconds 4
   $s=& "$dir\smileyctl.exe" status
   if($bg.HasExited -or $bg.Path -ne "$dir\smiley-host.exe" -or $s -notmatch 'Playing|Paused'){throw "Startup host failed $s"}
   "Login target $s"
  }finally{
   & "$dir\smileyctl.exe" quit
   if(!$bg.WaitForExit(5000)){throw 'Host remained open'}
  }
 }
 $launcher=Start-Process -FilePath $lnk.TargetPath -WindowStyle Normal -PassThru
 if(!$launcher.WaitForExit(5000) -or $launcher.ExitCode){throw "Manager launcher failed"}
 Start-Sleep -Seconds 1
 $p=Get-Process Smiley -ErrorAction SilentlyContinue|Where-Object {$_.Path -eq "$dir\Smiley.exe"}|Select-Object -First 1
 if(!$p){throw "Manager launcher did not start the selected version"}
 try{
  Start-Sleep -Seconds 2
  $p.Refresh()
  if($p.Path -ne "$dir\Smiley.exe" -or $p.MainWindowTitle -notlike 'smiley.exe*' -or !$p.Responding){throw 'Installed UI failed'}
  $second=Start-Process "$stable\Smiley.exe" -WindowStyle Normal -PassThru
  if(!$second.WaitForExit(3500) -or $p.HasExited){throw 'Duplicate launch'}
 }finally{if(!$p.HasExited){[void]$p.CloseMainWindow();[void]$p.WaitForExit(3000)}}
 "$mode repeated setup, link, binaries and single UI verified"
 if($mode -eq 'upgrade'){& "$PSScriptRoot\Test-Tray.ps1" -Bin $dir}
}
$after=if(Test-Path $start){(Get-FileHash $start).Hash}else{''}
if($before -ne $after){throw 'Real Start shortcut changed'}
'Owner shortcut unchanged'
