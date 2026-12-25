param([string]$Bin="$PSScriptRoot\target\release")
$ErrorActionPreference='Stop'
$env:SMILEY_HOME=(New-Item -ItemType Directory "$PSScriptRoot\lab\color-panel-$([guid]::NewGuid())").FullName
$env:SMILEY_TEST_WEB='1'
$c="$Bin\smileyctl.exe"
if((& $c status) -notmatch '^host=0x0 '){throw 'Busy lab'}
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class ColorPanel{
 [DllImport("user32.dll")]public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")]public static extern IntPtr SendMessageW(IntPtr h,int m,int a,int b);
 [DllImport("user32.dll")]public static extern bool PostMessageW(IntPtr h,int m,int a,IntPtr b);
 [DllImport("user32.dll")]public static extern bool IsWindowVisible(IntPtr h);
}
'@
function Use-Button($id){
 $btn=[ColorPanel]::GetDlgItem($w,$id)
 if(![ColorPanel]::IsWindowVisible($btn)){throw "Missing button $id"}
 [void][ColorPanel]::PostMessageW($btn,245,0,0)
 Start-Sleep -Milliseconds 330
}
function Set-Track($id,$value){
 $bar=[ColorPanel]::GetDlgItem($w,$id)
 if(![ColorPanel]::IsWindowVisible($bar)){throw "Missing slider $id"}
 [void][ColorPanel]::SendMessageW($bar,1029,1,$value)
 [void][ColorPanel]::PostMessageW($w,276,0,$bar)
 Start-Sleep -Milliseconds 350
}
function Check-Levels($b,$s){
 $values=(Get-Content "$env:SMILEY_HOME\video-test.txt" -Raw|ConvertFrom-Json).values
 if($values.brightness -ne $b -or $values.saturation -ne $s){throw "Unexpected live values $values"}
}
function Open-Panel {
 $script:gui=Start-Process "$Bin\Smiley.exe" -WindowStyle Normal -PassThru
 Start-Sleep -Seconds 2
 $gui.Refresh()
 $script:w=$gui.MainWindowHandle
 Use-Button 31
}
function Select-Video($id){
 & $c select $id --always
 Start-Sleep -Seconds 3
 if((& $c status) -notmatch 'Playing .*pid (\d+).*3840 . 2400'){throw 'Playback failed'}
 $script:player=Get-Process -Id ([int]$Matches[1])
}
function Close-Panel {
 if($gui -and !$gui.HasExited){[void]$gui.CloseMainWindow();[void]$gui.WaitForExit(3000)}
}
try{
 $ids=foreach($clip in 'middle.webm','middle.mp4'){
  $msg=& $c import "$PSScriptRoot\lab\loop-test\$clip"
  if($LASTEXITCODE -or $msg -notmatch '([a-f0-9]{64})'){throw 'Import failed'}
  $Matches[1]
 }
 Select-Video $ids[0]
 Open-Panel
 Check-Levels 100 100
 Set-Track 200 75
 Set-Track 201 130
 Check-Levels 75 130
 if($player.HasExited){throw 'Changed player'}
 Close-Panel
 Select-Video $ids[1]
 Check-Levels 100 100
 Open-Panel
 Set-Track 200 120
 Set-Track 201 40
 Check-Levels 120 40
 if($player.HasExited){throw 'Changed player'}
 Close-Panel
 & $c quit
 Start-Sleep -Seconds 2
 Select-Video $ids[0]
 Check-Levels 75 130
 Open-Panel
 Use-Button 42
 Check-Levels 100 100
 if((& $c props $ids[1]|ConvertFrom-Json).saturation -ne 40){throw 'Cross-package reset'}
 'Actual slider controls, live player, persistence, independent reset, switching verified'
}finally{
 Close-Panel
 if((& $c status) -notmatch '^host=0x0 '){& $c quit;Start-Sleep -Seconds 2}
}
