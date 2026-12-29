param([string]$Bin="$PSScriptRoot\target\release")
$ErrorActionPreference='Stop'
$env:SMILEY_HOME=(New-Item -ItemType Directory "$PSScriptRoot\lab\tray-$([guid]::NewGuid())").FullName
$c="$Bin\smileyctl.exe"
if((& $c status) -notmatch '^host=0x0 '){throw 'Lab busy'}
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class TrayProbe {
[DllImport("user32.dll")]public static extern uint GetWindowThreadProcessId(IntPtr h,out uint id);
[DllImport("user32.dll")]public static extern IntPtr SendMessageW(IntPtr h,uint msg,int a,int b);
[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern int GetMenuString(IntPtr menu,uint index,System.Text.StringBuilder text,int size,uint flags);
public static IntPtr Popup(IntPtr host){
 var m=FindWindow("#32768",IntPtr.Zero);
 if(m==IntPtr.Zero||GetWindowThreadProcessId(m,out _)!=GetWindowThreadProcessId(host,out _))return IntPtr.Zero;
 var menu=SendMessageW(m,481,0,0);
 for(uint i=0;i<3;i++){var s=new System.Text.StringBuilder(99);GetMenuString(menu,i,s,99,1024);Console.WriteLine(s);}
 return m;
}
[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr FindWindow(string cls,IntPtr title);
[DllImport("user32.dll")]public static extern bool PostMessageW(IntPtr h,int m,int w,int l);
[DllImport("user32.dll")]public static extern IntPtr GetDlgItem(IntPtr h,int id);
[DllImport("user32.dll")]public static extern bool ShowWindow(IntPtr h,int mode);
[DllImport("user32.dll")]public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")]public static extern bool IsIconic(IntPtr h);
[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern uint RegisterWindowMessage(string text);
}
'@
function Get-LibraryWindow {[TrayProbe]::FindWindow('Smiley.Library.1.Lab',0)}
function Send-Probe($h,$m,$w,$l){
 if($h -eq [intptr]::Zero -or ![TrayProbe]::PostMessageW($h,$m,$w,$l)){throw "Message failed $m"}
}
function Invoke-TrayMenu($key){
 [void][TrayProbe]::SendMessageW($hw,32769,1,517)
 Start-Sleep -Milliseconds 320
 $popup=[TrayProbe]::Popup($hw)
 if($popup -eq [intptr]::Zero){throw 'No matching menu'}
 $letter=if($key -eq 36){111}elseif($key -eq 35){120}else{$key}
 Send-Probe $hw 258 $letter 0
 Start-Sleep -Milliseconds 2300
}
function Test-ExitPrompt {
 Invoke-TrayMenu 35
 if(![TrayProbe]::IsWindowVisible([TrayProbe]::GetDlgItem((Get-LibraryWindow),46))){throw "Exit did not prompt. $(& $c status)"}
}
$cfg="$env:SMILEY_HOME\settings.json"
$msg=& $c import "$PSScriptRoot\lab\loop-test\no_signal.webm"
if($msg -notmatch '([a-f0-9]{64})'){throw 'No fixture'}
$id=$Matches[1]
$v=(Get-Item "$Bin\Smiley.exe").VersionInfo.ProductVersion
Set-Content "$env:SMILEY_HOME\release-notes-$v.seen" $v -NoNewline
try{
 & $c select $id --always
 Start-Sleep -Seconds 3
 $hw=[TrayProbe]::FindWindow('Smiley.Host.1.Lab',0)
 if((& $c status) -notmatch 'Playing .*pid (\d+)'){throw 'No player'}
 $player=Get-Process -Id ([int]$Matches[1])
 [void][TrayProbe]::SendMessageW($hw,536,4,0)
 Start-Sleep -Milliseconds 560
 if((& $c status) -notmatch "Paused"){throw 'Simulated suspend failed'}
 [void][TrayProbe]::SendMessageW($hw,536,18,0)
 Start-Sleep -Milliseconds 560
 if((& $c status) -notmatch "Playing" -or $player.HasExited){throw 'Simulated resume failed'}
 Invoke-TrayMenu 112
 if((& $c status) -notmatch "Paused"){throw "Tray pause failed"}
 Invoke-TrayMenu 114
 if((& $c status) -notmatch "Playing" -or $player.HasExited){throw "Tray resume failed"}
 Invoke-TrayMenu 36
 $ui=Get-LibraryWindow
 if($ui -eq [intptr]::Zero){throw 'Open failed'}
 Test-ExitPrompt
 Send-Probe ([TrayProbe]::GetDlgItem($ui,40)) 245 0 0
 Start-Sleep -Milliseconds 500
 if($player.HasExited -or (Get-LibraryWindow) -ne $ui){throw 'Cancel failed'}
 [void][TrayProbe]::ShowWindow($ui,6)
 Invoke-TrayMenu 36
 if([TrayProbe]::IsIconic($ui) -or (Get-LibraryWindow) -ne $ui){throw 'Minimize restore failed'}
 Send-Probe $ui 16 0 0
 Start-Sleep -Milliseconds 500
 if((Get-LibraryWindow) -ne [IntPtr]::Zero -or $player.HasExited){throw 'Close failed'}
 Test-ExitPrompt
 $ui=Get-LibraryWindow
 Send-Probe ([TrayProbe]::GetDlgItem($ui,40)) 245 0 0
 Start-Sleep -Milliseconds 500
 Send-Probe $hw ([TrayProbe]::RegisterWindowMessage('TaskbarCreated')) 0 0
 Send-Probe $hw 32769 1 514
 Send-Probe $hw 32769 1 514
 Start-Sleep -Seconds 1
 if((Get-LibraryWindow) -ne $ui -or $player.HasExited){throw 'Duplicate or restarted'}
 Test-ExitPrompt
 Send-Probe ([TrayProbe]::GetDlgItem($ui,46)) 245 0 0
 Start-Sleep -Seconds 3
 if((Get-LibraryWindow) -ne [IntPtr]::Zero -or !$player.HasExited -or (& $c status) -notmatch 'Offline'){throw 'Exit failed'}
 'Open, Exit, Cancel, minimize, close, hidden Exit, reopen and cleanup passed'
}finally{
 if((& $c status) -notmatch '^host=0x0 '){[void][TrayProbe]::PostMessageW($hw,31,0,0); & $c quit; Start-Sleep -Seconds 1}
 if((Get-Content $cfg -Raw|ConvertFrom-Json).selected -ne $id){throw "Lost selection"}
}
