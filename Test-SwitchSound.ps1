param([string]$Bin="$PSScriptRoot\target\release")
$ErrorActionPreference='Stop'
$env:SMILEY_HOME=(New-Item -ItemType Directory "$PSScriptRoot\lab\chime-$([guid]::NewGuid())").FullName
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




function Check-Chimes($n) {
 $lines=@(Get-Content "$env:SMILEY_HOME\chime.log" -ErrorAction Ignore|Where-Object {$_ -eq 'true 1'})
 if($lines.Count -ne $n){throw "Expected $n played sounds, found $($lines.Count)"}
}
function Wait-State($needle){
 for($j=0;$j -lt 80;$j++){
  $s=Get-Content "$env:SMILEY_HOME\status.txt" -Raw -ErrorAction Ignore
  if($s -match $needle){Start-Sleep -Milliseconds 500;return}
  Start-Sleep -Milliseconds 100
 }
 throw "Expected $needle got $s"
}
function Get-Recent {
 @(Get-Content "$env:SMILEY_HOME\recent.json" -Raw|ConvertFrom-Json)
}
try{
 $script:boot=$true
 $env:SMILEY_SOUND_TEST=1
 $v=(Get-Item "$Bin\Smiley.exe").VersionInfo.ProductVersion
 Set-Content "$env:SMILEY_HOME\release-notes-$v.seen" $v -NoNewline
 Set-Content "$env:SMILEY_HOME\raptors-inputfix-v1.done" 1
 Set-Content "$env:SMILEY_HOME\library-ui.json" '{"background":77,"sound":true,"extra":"preserve"}'
 foreach($name in 'middle.mp4','no_signal.webm'){
  $result=& $ctl import "$PSScriptRoot\lab\loop-test\$name"
  if($result -notmatch '([0-9a-f]{64})'){throw 'Missing fixture'}
  if($name -like '*.mp4'){$first=$Matches[1]}else{$second=$Matches[1]}
 }
 Set-Content "$env:SMILEY_HOME\settings.json" '{"always":true}'
 Open-Grid
 Test-Count 2
 Select-Row 0
 Check-Chimes 0
 Invoke-Control 23
 Wait-State '^Playing'
 Check-Chimes 1
 if(@(Get-Recent)[0] -ne $first){throw 'First ID'}
 Invoke-Control 23
 Start-Sleep -Milliseconds 900
 Check-Chimes 1
 & $ctl pause
 Wait-State '^Paused'
 Select-Row 1
 Invoke-Control 23
 Start-Sleep -Seconds 1
 Wait-State '^Paused'
 if(@(Get-Recent)[0] -ne $first){throw 'Deferred changed recency'}
 Check-Chimes 1
 & $ctl resume
 Wait-State '^Playing'
 Check-Chimes 2
 if(@(Get-Recent)[0] -ne $second){throw 'Second ID'}
 & $ctl pause
 Wait-State '^Paused'
 & $ctl resume
 Wait-State '^Playing'
 Check-Chimes 2
 Select-Row 0
 Save-Preview 'playing-selection'
 Invoke-Control 61
 Check-Chimes 2
 Invoke-Control 23
 Start-Sleep -Milliseconds 1600
 Wait-State '^Playing'
 Check-Chimes 2
 if(@(Get-Recent)[0] -ne $first){throw 'Muted recency'}
 Invoke-Control 28
 Invoke-Control 44
 Invoke-Control 201
 Invoke-Control 41
 $prefs=Get-Content "$env:SMILEY_HOME\library-ui.json" -Raw|ConvertFrom-Json
 if(!$prefs.sound -or $prefs.extra -ne 'preserve'){throw 'Sound/settings persistence'}
 Select-Row 1
 Invoke-Control 23
 Start-Sleep -Seconds 2
 Wait-State '^Playing'
 Check-Chimes 3
 Invoke-Control 59
 if((Read-Selection) -ne 0){throw 'Recency ordering'}
 Invoke-Control 37
 Invoke-Control 36
 Test-Count 1
 Invoke-Control 53
 Test-Count 1
 Invoke-Control 51
 Test-Count 1
 Type-Value 33 'no_signal'
 Test-Count 1
 Type-Value 33 'absent'
 Test-Count 0
 Invoke-Control 34
 Test-Count 1
 Close-Grid
 Open-Grid
 Check-Chimes 3
 Invoke-Control 51
 Test-Count 2
 Close-Grid
 "PASS successful/duplicate/deferred/muted/resumed/reopened, combined filters, ID sort and unknown preference preservation"
 Get-Content "$env:SMILEY_HOME\chime.log"
}finally{
 if($p -and !$p.HasExited){[void]$p.CloseMainWindow()}
 if((& $ctl status) -notmatch '^host=0x0 '){& $ctl quit;Start-Sleep -Seconds 2}
 [void][LibraryTest]::SetThreadDpiAwarenessContext($old)
}

