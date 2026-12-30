param([string]$Bin="$PSScriptRoot\target\release")
$ErrorActionPreference='Stop'
$env:SMILEY_HOME="$PSScriptRoot\lab\grid-baseline"
$ctl="$Bin\smileyctl.exe"
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class LibraryTest {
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

function Hit-Key($key){
 [void][LibraryTest]::PostMessageW($list,256,$key,0)
 Start-Sleep -Milliseconds 130
}
function Read-Selection {[int][LibraryTest]::SendMessageW($list,392,0,0)}
function Read-Playing($name){
 for($k=0;$k -lt 150;$k++){
  $s=Get-Content "$env:SMILEY_HOME\status.txt" -Raw -ErrorAction Ignore
  if($s -match 'Playing .*pid (\d+)' -and (Get-Process -Id ([int]$Matches[1]) -ErrorAction Ignore).ProcessName -eq $name){
   return [int]$Matches[1]
  }
  Start-Sleep -Milliseconds 40
 }
 throw "No playback $name. $s"
}
function Save-Preview-First {
 $script:w=$p.MainWindowHandle
 $script:boot=$true
 if ($w -ne [IntPtr]::Zero){Start-Sleep -Milliseconds 70;Save-Preview 'boot';Start-Sleep -Milliseconds 150;Save-Preview 'boot2'}
}
function Close-Grid {
 if(!$p.CloseMainWindow() -or !$p.WaitForExit(4000)){throw 'Close failed'}
}
function Open-Grid {
 $script:p=Start-Process "$Bin\Smiley.exe" -WindowStyle Normal -PassThru
 for($i=0;$i -lt 80;$i++){
  $p.Refresh()
  if($p.MainWindowHandle -ne [IntPtr]::Zero){break}
  Start-Sleep -Milliseconds 30
 }
 if(!$script:boot){Save-Preview-First}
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
if ((& $ctl status) -notmatch '^host=0x0 '){throw 'Lab host busy'}


function Set-Backdrop($index){
 Invoke-Control 28
 Invoke-Control 44
 $bg=[LibraryTest]::GetDlgItem($w,200)
 if([LibraryTest]::SendMessageW($bg,326,0,0).ToInt32() -ne 6){throw 'Missing settings'}
 [void][LibraryTest]::SendMessageW($bg,334,$index,0)
 [void][LibraryTest]::PostMessageW($w,273,65736,$bg)
 Start-Sleep -Milliseconds 250
 if($index -eq 2){Save-Preview 'settings'}
 Invoke-Control 41
 if((Get-Content "$env:SMILEY_HOME\library-ui.json" -Raw|ConvertFrom-Json).background -ne $index){throw "Mode $index"}
}
function Set-Size($width,$height){
 [void][LibraryTest]::MoveWindow($w,10,10,($width*3),($height*3),$true)
 Start-Sleep -Milliseconds 400
}
try{
 $script:boot=$true
 $ver=(Get-Item "$Bin\Smiley.exe").VersionInfo.ProductVersion
 Set-Content "$env:SMILEY_HOME\release-notes-$ver.seen" $ver -NoNewline
 Set-Content "$env:SMILEY_HOME\raptors-inputfix-v1.done" 1
 Set-Content "$env:SMILEY_HOME\library-ui.json" '{"background":0,"sound":false}'
 Open-Grid
 Test-Count 51
 Set-Size 1440 900
 Select-Row 1
 Save-Preview 'full'
 Invoke-Control 57
 Save-Preview 'compact'
 Invoke-Control 56
 Invoke-Control 50
 Save-Preview 'collapsed'
 Invoke-Control 50
 Set-Size 881 708
 Save-Preview 'narrow'
 Set-Size 1440 900
 Invoke-Control 52
 Test-Count 2
 Save-Preview "eyes"
 Invoke-Control 36
 Save-Preview 'native'
 Invoke-Control 35
 Test-Count 51
 foreach($index in 1,2,3,4,5,0,5){
  Set-Backdrop $index
  Select-Row 1
  Save-Preview "mode-$index"
 }
 Close-Grid
 Open-Grid
 Set-Size 1440 900
 Save-Preview 'restart'
 Start-Sleep -Milliseconds 1000
 Save-Preview 'restart-later'
 if((Get-Content "$env:SMILEY_HOME\library-ui.json" -Raw|ConvertFrom-Json).background -ne 5){throw 'Restart lost mode'}
 Close-Grid
 'PASS UI checks'
}finally{
 if($p -and !$p.HasExited){[void]$p.CloseMainWindow()}
 [void][LibraryTest]::SetThreadDpiAwarenessContext($old)
}

