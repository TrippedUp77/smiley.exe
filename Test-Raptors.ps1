param([string]$Release="$PSScriptRoot\dist\0.4.4",[Parameter(Mandatory)][string]$PreviousSetup,[string]$Fixture="$PSScriptRoot\lab\loop-test\middle.mp4")
 $ErrorActionPreference="Stop"
if((Get-FileHash $PreviousSetup).Hash -ne "9E34E8AAA0273925DB2D22A5E2A6EA1A747690FEA010E2F7CF06156E73152C6C"){throw "Expected RC7"}
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class LibraryTest {
 [DllImport("user32.dll")] public static extern IntPtr GetLastActivePopup(IntPtr w);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr TypeText(IntPtr w,uint m,IntPtr a,string s);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
 [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w,int x,int y,int width,int height,bool redraw);
 [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr w);
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr w);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w,int n);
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
 if(![LibraryTest]::GetWindowRect($w,$r)){throw "No window for $label $w"}
 $frame=[Drawing.Bitmap]::new(($r[2]-$r[0]),($r[3]-$r[1]))
 $g=[Drawing.Graphics]::FromImage($frame)
 $dc=$g.GetHdc()
 [void][LibraryTest]::PrintWindow($w,$dc,2)
 $g.ReleaseHdc($dc);$g.Dispose()
 $small=$frame.GetThumbnailImage([int]($frame.Width/3),[int]($frame.Height/3),$null,[intptr]::Zero)
 $small.Save("$PSScriptRoot\lab\$label.png",[Drawing.Imaging.ImageFormat]::Png)
 $small.Dispose();$frame.Dispose()
 }

 function Invoke-Control([int]$id){
 $button=[LibraryTest]::GetDlgItem($w,$id)
 if(!$button){throw "Missing control $id"}
 [void][LibraryTest]::PostMessageW($button,245,0,0)
 Start-Sleep -Milliseconds 230
 }
function Close-Grid {
 $p.Refresh()
 if(!$p.CloseMainWindow() -or !$p.WaitForExit(4000)){throw 'Close failed'}
}
function Open-Grid {
 $script:p=Start-Process "$Bin\Smiley.exe" -WindowStyle Normal -PassThru
 for($i=0;$i -lt 80;$i++){
  $p.Refresh()
  if($p.MainWindowHandle -ne [IntPtr]::Zero){break}
  Start-Sleep -Milliseconds 30
 }

 Start-Sleep -Milliseconds 750
 $p.Refresh()
 $script:w=$p.MainWindowHandle
 if($w -eq [IntPtr]::Zero){throw "No grid $($p.ExitCode)"}
 $script:list=[LibraryTest]::GetDlgItem($w,10)
}
function Read-Count {[int][LibraryTest]::SendMessageW($list,395,0,0)}
function Select-Row([int]$index){
 [void][LibraryTest]::SendMessageW($list,390,$index,0)
 [void][LibraryTest]::PostMessageW($w,273,65546,$list)
 Start-Sleep -Milliseconds 230
}
function Type-Value($field,$val){
 $ok=[LibraryTest]::TypeText([LibraryTest]::GetDlgItem($w,$field),12,0,$val); if(!$ok){throw "Set text failed $field"}
 Start-Sleep -Milliseconds 220
}
function Test-Count($n){if ((Read-Count) -ne $n){throw "Count $(Read-Count), expected $n"}}
$old=[LibraryTest]::SetThreadDpiAwarenessContext(-4)

function Install-Lab($file){
 $setup=Start-Process $file -ArgumentList '--quiet' -PassThru -Wait -WindowStyle Hidden
 if($setup.ExitCode){throw "Setup failed $file"}
}
function New-Lab {
 $script:root=(New-Item -ItemType Directory "$PSScriptRoot\lab\raptors-$([guid]::NewGuid())").FullName
 $env:SMILEY_HOME="$root\data"
 $script:program="$root\Install\Programs\Smiley"
 $script:Bin="$program\0.4.4"
 $script:ctl="$Bin\smileyctl.exe"
 $script:data=$env:SMILEY_HOME
 New-Item -ItemType Directory $data|Out-Null
 foreach($v in '0.4.1-rc.7','0.4.4'){Set-Content "$data\release-notes-$v.seen" $v -NoNewline}
 "Lab $root"
}
function Test-ImportWarning {
 $report=[LibraryTest]::GetDlgItem($w,13)
 if(!$report -or ![LibraryTest]::IsWindowVisible($report)){throw 'Missing nonmodal import report'}
}
function Test-ExitDuringImportWarning {
 # Exact tray fallback when the first launch has not finished. It must reach
 # this same manager and display the confirmation, never quit on its own.
 if($p.Path -ne "$Bin\Smiley.exe" -or !$Bin.StartsWith("$PSScriptRoot\lab\raptors-")){throw 'Not isolated'}
 $sender=Start-Process "$Bin\Smiley.exe" -ArgumentList '--confirm-exit' -WindowStyle Hidden -PassThru
 if(!$sender.WaitForExit(5000) -or $sender.ExitCode){throw 'Exit handoff did not complete'}
 $ok=[LibraryTest]::GetDlgItem($w,46)
 for($i=0;$i -lt 50 -and ![LibraryTest]::IsWindowVisible($ok);$i++){Start-Sleep -Milliseconds 50}
 if($p.HasExited -or ![LibraryTest]::IsWindowVisible($ok)){throw 'Tray Exit was lost'}
 Invoke-Control 40
 if($p.HasExited -or [LibraryTest]::IsWindowVisible($ok)){throw 'Exit cancellation failed'}
}
function Test-Idle {
 if((& $ctl status) -notmatch '^host=0x0 '){throw 'Unexpected active host'}
 if(Get-Process DinoEye,RedRaptor,EventHorizon -ErrorAction Ignore |Where-Object Path -like "$data\*"){throw 'Unexpected renderer'}
}
function Test-Favorites($count){
 Open-Grid
 Invoke-Control 36
 Test-Count $count
 Test-Idle
}
function Import-Fixture($src){
 $out=& "$program\0.4.1-rc.7\smileyctl.exe" import $src
 if($out -notmatch '([0-9a-f]{64})'){throw $out}
 $Matches[1]
}
$candidateSetup="$Release\SmileySetup.exe"
if((Get-Item -LiteralPath $candidateSetup).VersionInfo.ProductVersion -cne '0.4.4'){throw 'Expected stable 0.4.4 installer'}
$amber='bdaecf6a865e5984478694aa117e6486d805e93721d98a51dc5408e053377806'
$red='3b83084b6b0ceb52e18c8e6379683e993661a8830236b2dfa8874b5c5b6607c6'
$blackhole='bc06be80b08b1710498b7e3603bd323abb0165c1520a5b594e3fb04bc128eb02'
try{
 New-Lab
 Install-Lab $candidateSetup
 if(Test-Path "$data\library"){throw 'Import before launch'}
 Test-Favorites 3
 Save-Preview 'clean-favorites'
 if(Test-Path "$data\settings.json"){
  $cfg=Get-Content "$data\settings.json" -Raw|ConvertFrom-Json
  if($cfg.selected -or $cfg.trusted){throw 'Trust or selection changed'}
 }
 foreach($id in $amber,$red,$blackhole){
  if(!(Get-Content "$data\tag-$id.json" -Raw|ConvertFrom-Json).favorite){throw "Missing $id"}
 }
 Close-Grid
 Test-Favorites 3
 Select-Row 0
 Invoke-Control 37
 Test-Count 2
 Select-Row 0
 Invoke-Control 32
 $p.Refresh()
 $dialog=[LibraryTest]::GetLastActivePopup($w)
 if($dialog -eq $w -or ![LibraryTest]::GetDlgItem($dialog,6)){throw 'Missing delete confirmation'}
 [void][LibraryTest]::PostMessageW($dialog,273,6,0)
 Start-Sleep -Milliseconds 1000
 Close-Grid
 Test-Favorites 1
 if(@(Get-ChildItem "$data\library" -Directory).Count -ne 2){throw 'Deletion did not persist'}
 Close-Grid
 'PASS clean, repeated, unstar, confirmed deletion and reopen'
 New-Lab
 Install-Lab $PreviousSetup
 $id=Import-Fixture (Resolve-Path -LiteralPath $Fixture).Path
 $exact=Import-Fixture "$PSScriptRoot\assets\raptors\DinoEye-Amber-DX12-InputFix.zip"
 if($exact -ne $amber){throw 'Amber ID'}
 Expand-Archive "$PSScriptRoot\assets\raptors\Red-Iris-Raptor-DX12-InputFix.zip" "$root\alternate"
 $m="$root\alternate\LivelyInfo.json"
 (Get-Content $m -Raw).Replace('Red Iris Raptor','My red eye')|Set-Content $m
 $alias=Import-Fixture "$root\alternate"
 & "$program\0.4.1-rc.7\smileyctl.exe" set $id saturation 37
 @{selected=$id;trusted=@($alias);always=$true}|ConvertTo-Json|Set-Content "$data\settings.json"
 @{favorite=$true;name='Movie'}|ConvertTo-Json|Set-Content "$data\tag-$id.json"
 @{favorite=$false;name='Original';extra=82}|ConvertTo-Json|Set-Content "$data\tag-$amber.json"
 function Get-Preserved {
  Get-ChildItem "$data\library","$program\0.4.1-rc.7" -Recurse -File|Where-Object FullName -notlike "$data\library\$blackhole\*"|Get-FileHash
  Get-FileHash "$data\settings.json","$data\tag-$id.json","$data\prefs-$id.json","$program\Smiley.exe"
 }
 $before=Get-Preserved
 Install-Lab $candidateSetup
 Test-Favorites 4
 Save-Preview 'upgraded-favorites'
 Close-Grid
 $tag=Get-Content "$data\tag-$amber.json" -Raw|ConvertFrom-Json
 if(!$tag.favorite -or $tag.name -ne 'Original' -or $tag.extra -ne 82){throw 'Metadata changed'}
 if(Compare-Object $before (Get-Preserved) -Property Path,Hash){throw 'Upgrade changed data'}
 Set-Content "$program\current-version.txt" '0.4.1-rc.7' -NoNewline
  $Bin="$program\0.4.1-rc.7"
 Test-Favorites 4
 if($p.Path -notlike '*0.4.1-rc.7\Smiley.exe'){throw "Rollback $($p.Path)"}
 Close-Grid
 Set-Content "$program\current-version.txt" '0.4.4' -NoNewline
 $Bin="$program\0.4.4"
 Test-Favorites 4
 Close-Grid
 if(Compare-Object $before (Get-Preserved) -Property Path,Hash){throw 'Rollback changed data'}
 'PASS RC7 upgrade, matching ZIP and equivalent renamed import, preserved video prefs, trust, selection, favorite, rollback and return'
 New-Lab
 Install-Lab $candidateSetup
 $zip="$Bin\Red-Iris-Raptor-DX12-InputFix.zip"
 [IO.File]::AppendAllText($zip,'invalid')
 Open-Grid
 Test-ImportWarning
 Test-ExitDuringImportWarning
 if(!(Test-Path "$data\tag-$amber.json") -or !(Test-Path "$data\tag-$blackhole.json") -or (Test-Path "$data\library\$red")){throw 'Corrupted archive was not rejected'}
 if($p.Path -ne "$Bin\Smiley.exe" -or !$Bin.StartsWith("$PSScriptRoot\lab\raptors-")){throw 'Not isolated'}
 # Simulate a crash at this checkpoint, with no graceful cleanup.
 $p.Kill()
 if(!$p.WaitForExit(4000)){throw 'Lab interruption failed'}
 Copy-Item "$Release\Smiley\Red-Iris-Raptor-DX12-InputFix.zip" $zip -Force
 Set-Content "$data\tag-$amber.json" '{"favorite":false}'
 Set-Content "$data\tag-$red.json" 'damaged'
 Open-Grid
 Test-ImportWarning
 if(!(Test-Path "$data\library\$red") -or !(Get-ChildItem "$data\raptor-*.pending")){throw 'Pending import not retained'}
 if($p.Path -ne "$Bin\Smiley.exe" -or !$Bin.StartsWith("$PSScriptRoot\lab\raptors-")){throw 'Not isolated'}
 # Simulate a crash at this checkpoint, with no graceful cleanup.
 $p.Kill()
 if(!$p.WaitForExit(4000)){throw 'Lab interruption failed'}
 Set-Content "$data\tag-$red.json" '{"name":"Recovered"}'
 Test-Favorites 2
 Close-Grid
 if(@(Get-ChildItem "$data\library" -Directory).Count -ne 3 -or !(Get-Content "$data\tag-$red.json" -Raw|ConvertFrom-Json).favorite){throw 'Retry failed'}
 'PASS bad ZIP, interrupted second import, bad tag, retry, no duplicates, retained unstar'
}finally{
 if($p -and !$p.HasExited){[void]$p.CloseMainWindow();Start-Sleep -Milliseconds 500;$p.Refresh();if(!$p.HasExited){[void]$p.CloseMainWindow()}}
 [void][LibraryTest]::SetThreadDpiAwarenessContext($old)
}
