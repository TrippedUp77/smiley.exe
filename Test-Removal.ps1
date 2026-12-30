param([string]$Bin="$PSScriptRoot\target\release")
$ErrorActionPreference='Stop'
$run=New-Item -ItemType Directory -Path "$PSScriptRoot\lab\removal-$([guid]::NewGuid())"
$root="$run\data"
$env:SMILEY_HOME=$root
$ctl="$Bin\smileyctl.exe"
$library="$PSScriptRoot\lab\grid-baseline\library"
if ((& $ctl status) -notmatch '^host=0x0 '){throw 'Lab host busy'}
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class LibraryTest {
 [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr w);
 [DllImport("user32.dll")] public static extern IntPtr GetLastActivePopup(IntPtr w);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w,out uint id);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetDlgItemTextW(IntPtr w,int id,System.Text.StringBuilder result,int length);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w,IntPtr dc,uint opts);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w,[Out] int[] r);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w,int id);
 [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr w,uint m,IntPtr a,IntPtr b);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr w,uint m,IntPtr a,IntPtr b);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
'@

 function Save-Preview($label){
 $r=[int[]]::new(4)
 [void][LibraryTest]::GetWindowRect($w,$r)
 $frame=[Drawing.Bitmap]::new(($r[2]-$r[0]),($r[3]-$r[1]))
 $g=[Drawing.Graphics]::FromImage($frame)
 $dc=$g.GetHdc()
 [void][LibraryTest]::PrintWindow($w,$dc,2)
 $g.ReleaseHdc($dc);$g.Dispose()
 $small=$frame.GetThumbnailImage(1010,780,$null,[intptr]::Zero)
 $small.Save("$PSScriptRoot\lab\$label.png",[Drawing.Imaging.ImageFormat]::Png)
 $small.Dispose();$frame.Dispose()
 }


function Add-Sample($part) {
 $folder=Get-Item "$library\$part*\files"
 $result=& $ctl import $folder.FullName
 if($LASTEXITCODE -or !$result -or $result -notmatch '([a-f0-9]{64})'){throw $result}
 return $Matches[1]
}
$red=Add-Sample '6e5436c1'
$amber=Add-Sample '03e82140'
$web=Add-Sample '0486fa39'
Set-Content "$root\raptors-inputfix-v1.done" 1
$ver=(Get-Item "$Bin\Smiley.exe").VersionInfo.ProductVersion
Set-Content "$root\release-notes-$ver.seen" $ver -NoNewline
if((Get-FileHash "$root\library\$amber\files\DinoEye.exe").Hash -ne 'EC5A63DBE51A96C489BDF0813AF38011E37D228F6F72AC65B3E6E32523B0109B' -or (Get-Content "$root\library\$amber\files\LivelyInfo.json" -Raw|ConvertFrom-Json).Arguments){throw 'Wrong input build'}
$paths=Get-Item "$library\6e5436c1*\files","$library\03e82140*\files","$library\0486fa39*\files" | Get-ChildItem -File -Recurse | Select-Object -ExpandProperty FullName
$original=Get-FileHash -LiteralPath $paths
@{selected=$amber;trusted=@($amber,$red,$web);always=$true;slow_input=$true}|ConvertTo-Json|Set-Content "$root\settings.json"
& $ctl set $web vorticity 37 |Out-Null
'{}' | Set-Content "$root\prefs-$red.json"
'{}' | Set-Content "$root\media-$red.json"
'{"name":"Red renamed","favorite":true}' | Set-Content "$root\tag-$red.json"
New-Item -ItemType Directory "$root\profiles\$red" -Force|Out-Null
'test'|Set-Content "$root\profiles\$red\sample"
function Get-State {Get-Content "$root\settings.json" -Raw|ConvertFrom-Json}
function Test-Until([scriptblock]$test,$failure){
 for ($n=0;$n -lt 100;$n++){
  if (& $test){return}
  Start-Sleep -Milliseconds 100
 }
 $dialog=[LibraryTest]::GetLastActivePopup($w)
 $reason=[Text.StringBuilder]::new(4096)
 if ($dialog -and $dialog -ne $w){[void][LibraryTest]::GetDlgItemTextW($dialog,65535,$reason,4096)}
 throw "$failure. $(& $ctl status) $reason"
}
function Get-Count {[int][LibraryTest]::SendMessageW($list,395,0,0)}
function Get-Selection {[int][LibraryTest]::SendMessageW($list,392,0,0)}
function Choose-Wallpaper($index){
 [void][LibraryTest]::SendMessageW($list,390,$index,0)
 [void][LibraryTest]::PostMessageW($w,273,65546,$list)
 Start-Sleep -Milliseconds 300
}
function Invoke-Remove($key,$answer){
 if(![LibraryTest]::IsWindowEnabled($remove)){throw 'Remove disabled'}
 [void][LibraryTest]::PostMessageW($remove,245,0,0)
 Test-Until {([LibraryTest]::GetLastActivePopup($w) -ne $w) -and ![LibraryTest]::IsWindowEnabled($w)} 'No confirmation'
 $dialog=[LibraryTest]::GetLastActivePopup($w)
 $owner=0u
 [void][LibraryTest]::GetWindowThreadProcessId($dialog,[ref]$owner)
 if ($owner -ne $p.Id){throw 'Not a lab dialog'}
 $text=[Text.StringBuilder]::new(2048)
 [void][LibraryTest]::GetDlgItemTextW($dialog,65535,$text,2048)
 if(!$text.ToString().Contains($key.Substring(0,12)) -or !$text.ToString().Contains('Remove')){throw "Unexpected confirmation $text"}
 $button=[LibraryTest]::GetDlgItem($dialog,$answer)
 if(!$button){throw 'No confirmation button'}
 [void][LibraryTest]::PostMessageW($button,245,0,0)
 Test-Until {[LibraryTest]::IsWindowEnabled($w)} 'Dialog did not close'
}
$old=[LibraryTest]::SetThreadDpiAwarenessContext(-4)
$p=$null
try {
 & $ctl reload
 Start-Sleep -Seconds 3
 $status=& $ctl status
 if ($status -notmatch 'Playing .*pid (\d+)'){throw $status}
 $active=Get-Process -Id ([int]$Matches[1])
 if ($active.Path -ne "$root\library\$amber\files\DinoEye.exe"){throw 'Not a test process'}
 $p=Start-Process "$Bin\Smiley.exe" -WindowStyle Normal -PassThru
 Start-Sleep -Seconds 2
 $p.Refresh()
 $w=$p.MainWindowHandle
 $list=[LibraryTest]::GetDlgItem($w,10)
 $remove=[LibraryTest]::GetDlgItem($w,32)
 if(!$w -or !$remove -or (Get-Count) -ne 3 -or (Get-Selection) -ne 1){throw 'Unexpected starting state'}
 Save-Preview 'remove'
 $hash=(Get-FileHash "$root\settings.json").Hash
 Invoke-Remove $amber 7
 if ((Get-Count) -ne 3 -or $active.HasExited -or (Get-FileHash "$root\settings.json").Hash -ne $hash){throw 'Cancel changed the library'}
 'Cancelled active removal without changes'
 Choose-Wallpaper 2
 Invoke-Remove $red 6
 Test-Until {(Get-Count) -eq 2} 'Inactive removal failed'
 $cfg=Get-State
 if ($active.HasExited -or $cfg.selected -ne $amber -or (Get-Selection) -ne 1 -or $red -in $cfg.trusted -or !$cfg.slow_input){throw 'Unrelated player, selection or preferences changed'}
 foreach($rel in "library\$red","prefs-$red.json","media-$red.json","tag-$red.json","profiles\$red"){
  if(Test-Path "$root\$rel"){throw "Remaining $rel"}
 }
 if ((& $ctl props $web|ConvertFrom-Json).vorticity -ne 37){throw 'Lost adjacent properties'}
 'Inactive removal kept same native PID and unrelated settings'
 & $ctl pause
 Start-Sleep -Milliseconds 650
 if((& $ctl status) -notmatch 'Paused'){throw 'Pause failed'}
 Invoke-Remove $amber 6
 Test-Until {(Get-Count) -eq 1} 'Paused native removal failed'
 if(!$active.HasExited -or (Get-State).selected -or (Get-Selection) -ne 0 -or (Test-Path "$root\library\$amber")){throw 'Native process or selection survived'}
 'Removed paused native player and selected remaining card without auto-play'
 [void][LibraryTest]::PostMessageW([LibraryTest]::GetDlgItem($w,23),245,0,0)
 Start-Sleep -Seconds 4
 $status=& $ctl status
 if($status -notmatch 'Playing .*pid (\d+)' -or !(Test-Path "$root\profiles\$web")){throw "Web player failed $status"}
 $browser=Get-Process -Id ([int]$Matches[1])
 Invoke-Remove $web 6
 Test-Until {(Get-Count) -eq 0} 'Active web removal failed'
 if(!$browser.HasExited -or (Get-State).selected -or (Get-State).trusted.Count -or [LibraryTest]::IsWindowEnabled($remove) -or (Get-Selection) -ne -1 -or (Test-Path "$root\profiles\$web") -or (Test-Path "$root\prefs-$web.json")){throw 'Empty state failed'}
 if(@(& $ctl list).Count -or (Get-ChildItem $root -Force -Filter '.removing-*')){throw 'Files remain'}
 if(Compare-Object $original (Get-FileHash -LiteralPath $paths) -Property Path,Hash){throw 'Source changed'}
 'Active WebGL player stopped, profile removed, empty library disabled removal, source hashes match'
 Save-Preview 'remove-empty'
 & $ctl quit
 Start-Sleep -Seconds 2
 & $ctl reload
 Start-Sleep -Seconds 1
 if((& $ctl status) -notmatch 'Idle' -or @(& $ctl list).Count){throw 'Restart failed'}
 'Empty state survived restart'
 $clip=(Get-Item "$PSScriptRoot\lab\loop-test\middle.mp4").FullName
 $baseHash=(Get-FileHash $clip).Hash
 $result=& $ctl import $clip
 if($LASTEXITCODE -or $result -notmatch '([a-f0-9]{64})'){throw 'Video import failed'}
 $video=$Matches[1]
 & $ctl select $video --always
 Start-Sleep -Seconds 3
 $status=& $ctl status
 if($status -notmatch 'Playing .*pid (\d+)' -or !(Test-Path "$root\media-$video.json")){throw "Video player failed $status"}
 $player=Get-Process -Id ([int]$Matches[1])
 & $ctl set $video scaling 2 | Out-Null
 $p=Start-Process "$Bin\Smiley.exe" -WindowStyle Normal -PassThru
 Start-Sleep -Seconds 2
 $p.Refresh()
 $w=$p.MainWindowHandle
 $list=[LibraryTest]::GetDlgItem($w,10)
 $remove=[LibraryTest]::GetDlgItem($w,32)
 if(!$w -or (Get-Count) -ne 1){throw 'Reloaded library missing video'}
 Invoke-Remove $video 6
 Test-Until {(Get-Count) -eq 0} 'Active video removal failed'
 if (!$player.HasExited -or (Test-Path "$root\media-$video.json") -or (Test-Path "$root\prefs-$video.json") -or (Get-FileHash $clip).Hash -ne $baseHash){throw 'Video cleanup failed'}
 'Playing MP4, saved scaling and detected capabilities removed. Original clip hash matches.'
 if((Add-Sample '0486fa39') -ne $web -or (& $ctl props $web|ConvertFrom-Json).vorticity -ne 20 -or $web -in (Get-State).trusted){throw 'Reimport retained settings or trust'}
 'Reimported Fluids with packaged defaults and no trust grant'
}finally{
 if($p -and !$p.HasExited){
  $dlg=[LibraryTest]::GetLastActivePopup($w)
  if($dlg -and $dlg -ne $w){[void][LibraryTest]::PostMessageW($dlg,16,0,0)}
  Start-Sleep -Milliseconds 300
  [void]$p.CloseMainWindow()
 }
 [void][LibraryTest]::SetThreadDpiAwarenessContext($old)
 if((& $ctl status) -notmatch '^host=0x0 '){& $ctl quit}
 Write-Host $run.FullName
}
