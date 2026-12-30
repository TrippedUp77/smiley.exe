param([Parameter(Mandatory)][string]$Bin)
$ErrorActionPreference='Stop'
$Bin=(Resolve-Path -LiteralPath $Bin).Path
$exe=Join-Path $Bin 'Smiley.exe'
$ctl=Join-Path $Bin 'smileyctl.exe'
$lab=Join-Path $PSScriptRoot ("lab\report-layout-"+[guid]::NewGuid().ToString('N'))
$oldHome=$env:SMILEY_HOME
$env:SMILEY_HOME=Join-Path $lab 'data'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class ReportLayoutQA {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls,string name);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,[Out]int[] r);
 [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h,int x,int y,int width,int height,bool redraw);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h,uint m,UIntPtr w,System.Text.StringBuilder l,uint flags,uint time,out UIntPtr result);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h,System.Text.StringBuilder b,int n);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h,System.Text.StringBuilder b,int n);
 delegate bool EnumProc(IntPtr h, IntPtr arg);
 [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc callback, IntPtr arg);
 public static string Text(IntPtr h) {var b=new System.Text.StringBuilder(6000); UIntPtr result; if(h!=IntPtr.Zero) SendMessageTimeoutW(h,13,(UIntPtr)6000,b,2,1000,out result); return b.ToString();}
 public static string Describe(uint pid) {var b=new System.Text.StringBuilder();EnumWindows((h,arg)=>{if(Mine(h,pid)){var cls=new System.Text.StringBuilder(256);var title=new System.Text.StringBuilder(256);GetClassNameW(h,cls,256);GetWindowTextW(h,title,256);b.AppendFormat("{0:X} [{1}] visible={2} title={3}; ",h.ToInt64(),cls,IsWindowVisible(h),title);}return true;},IntPtr.Zero);return b.ToString();}

 public static IntPtr FindLab(string cls) { return FindWindowW(cls,null); }
 public static bool Mine(IntPtr h,uint pid){uint found;return h!=IntPtr.Zero&&GetWindowThreadProcessId(h,out found)!=0&&found==pid;}
}
'@
$p=$null;$w=[IntPtr]::Zero
$prevDpi=[ReportLayoutQA]::SetThreadDpiAwarenessContext([IntPtr]::new(-4))
function Wait-For([scriptblock]$condition,[string]$message,[int]$timeoutMs=2000) {
 $deadline=[DateTime]::UtcNow.AddMilliseconds($timeoutMs)
 do {
  if(& $condition){return}
  Start-Sleep -Milliseconds 50
 } while([DateTime]::UtcNow -lt $deadline)
 throw $message
}
function Visible([int]$id) { [ReportLayoutQA]::IsWindowVisible([ReportLayoutQA]::GetDlgItem($w,$id)) }
function Invoke-Control([int]$id) {
 if(![ReportLayoutQA]::Mine($w,$p.Id)){throw 'Window identity changed'}
 $button=[ReportLayoutQA]::GetDlgItem($w,$id)
 if(!$button -or ![ReportLayoutQA]::IsWindowVisible($button)){throw "Control $id hidden or missing"}
 if(![ReportLayoutQA]::PostMessageW($button,245,[IntPtr]::Zero,[IntPtr]::Zero)){throw "Click $id failed"}
}
function Open-Grid {
 $script:p=Start-Process -FilePath $exe -WindowStyle Normal -PassThru
 try{
  Wait-For { $p.Refresh();if($p.HasExited){throw "Manager exited ($($p.ExitCode)) during startup"};$script:w=$p.MainWindowHandle;[ReportLayoutQA]::Mine($w,$p.Id) -and [ReportLayoutQA]::IsWindowVisible($w) -and ((Visible 26) -or (Visible 13)) } 'Manager did not open' 10000
 }catch{
  "Startup pid=$($p.Id) alive=$(!$p.HasExited) MainWindowHandle=$($p.MainWindowHandle) classHWND=$w"
  "Owned windows: $([ReportLayoutQA]::Describe([uint32]$p.Id))"
  if([ReportLayoutQA]::Mine($w,$p.Id)){"Diagnostics visible=$(Visible 26), report visible=$(Visible 13), report=$([ReportLayoutQA]::Text([ReportLayoutQA]::GetDlgItem($w,13)))"}
  throw
 }
 "Startup owner pid=$($p.Id), hwnd=$w, Diagnostics visible=$(Visible 26), report visible=$(Visible 13)"
 if(Visible 13){
  "Startup report: $([ReportLayoutQA]::Text([ReportLayoutQA]::GetDlgItem($w,13)))"
  throw 'Unexpected startup report in isolated fixture'
 }
 Wait-For {Visible 26} 'Diagnostics control not ready' 4000
}
function Set-Size([int]$direction=1) {
 if(![ReportLayoutQA]::Mine($w,$p.Id)){throw 'Window identity changed'}
 $r=[int[]]::new(4);$after=[int[]]::new(4)
 if(![ReportLayoutQA]::GetWindowRect($w,$r)){throw 'Missing window bounds'}
 $dpi=[ReportLayoutQA]::GetDpiForWindow($w)
 $width=$r[2]-$r[0];$height=$r[3]-$r[1]
 $deltaW=[int](36*$dpi/96)*$direction;$deltaH=[int](24*$dpi/96)*$direction
 if(![ReportLayoutQA]::MoveWindow($w,$r[0],$r[1],($width+$deltaW),($height+$deltaH),$true)){throw 'Resize failed'}
 Start-Sleep -Milliseconds 250
 if(![ReportLayoutQA]::GetWindowRect($w,$after)){throw 'Missing resized bounds'}
 if(($after[2]-$after[0]) -eq $width -and ($after[3]-$after[1]) -eq $height){throw 'Window did not resize'}
 "Resized ${width}x${height} -> $(($after[2]-$after[0]))x$(($after[3]-$after[1]))"
}
$inspector=@(11,12,23,24,25,31,37,38,32)
function Read-VisibleInspector { @($inspector|Where-Object {Visible $_}) }
function Assert-Hidden([string]$when) {
 $actual=@(Read-VisibleInspector)
 "Inspector visible $when = [$($actual -join ',')]"
 if($actual.Count){throw "Inspector leaked into modal/report mode $when"}
}
try {
 if([ReportLayoutQA]::FindLab('Smiley.Library.1.Lab') -ne [IntPtr]::Zero){throw 'Another isolated manager already owns the lab window'}
 if([ReportLayoutQA]::FindLab('Smiley.Host.1.Lab') -ne [IntPtr]::Zero){throw 'Another isolated host already owns the lab window'}
 New-Item -ItemType Directory -Path $env:SMILEY_HOME -Force|Out-Null
 $version=(Get-Item -LiteralPath $exe).VersionInfo.ProductVersion
 if(!$version){throw 'Missing executable version'}
 Set-Content -LiteralPath "$env:SMILEY_HOME\release-notes-$version.seen" -Value $version -NoNewline
 Set-Content -LiteralPath "$env:SMILEY_HOME\raptors-inputfix-v1.done" -Value '1' -NoNewline
 # This test isolates report visibility, not starter migration. RC2 no longer
 # regards the legacy aggregate flag as a valid completion gate.
 $receipts=@{
  'raptor-ec5a63dbe51a96c489bdf0813af38011e37d228f6f72ac65b3e6e32523b0109b.done'='bdaecf6a865e5984478694aa117e6486d805e93721d98a51dc5408e053377806'
  'raptor-dd3205e11afb1c24e8fdbe5654a520cdc999fce1312e68d7744e05a64e4e2b38.done'='3b83084b6b0ceb52e18c8e6379683e993661a8830236b2dfa8874b5c5b6607c6'
  'starter-4691a7445c9b5d7f8572b855ab8f2788fb076148d01d7cefa0177481650f8494.done'='bc06be80b08b1710498b7e3603bd323abb0165c1520a5b594e3fb04bc128eb02'
 }
 foreach($name in $receipts.Keys) {
  [IO.File]::WriteAllText((Join-Path $env:SMILEY_HOME $name),$receipts[$name],[Text.UTF8Encoding]::new($false))
 }
 Set-Content -LiteralPath "$env:SMILEY_HOME\library-ui.json" -Value '{"background":0,"sound":false}' -NoNewline
 $image=Join-Path $lab 'fixture.png'
 $bitmap=[Drawing.Bitmap]::new(64,48)
 try { $graphics=[Drawing.Graphics]::FromImage($bitmap);try{$graphics.Clear([Drawing.Color]::DarkSlateGray)}finally{$graphics.Dispose()};$bitmap.Save($image,[Drawing.Imaging.ImageFormat]::Png) }finally{$bitmap.Dispose()}
 $import=& $ctl import $image
 if($LASTEXITCODE -or $import -notmatch '[a-f0-9]{64}'){throw "Fixture import failed: $import"}
 if((& $ctl status) -notmatch '^host=0x0 '){throw 'Isolated host unexpectedly running'}
 Open-Grid
 Wait-For {Visible 23} 'Expected expanded inspector in library'
 "Inspector visible initially = [$((Read-VisibleInspector) -join ',')]"
 Invoke-Control 26
 Wait-For {(Visible 13) -and !(Visible 23)} 'Diagnostics report did not open'
 Assert-Hidden 'before diagnostics resize'
 Set-Size -1
 if(!(Visible 13)){throw 'Diagnostics report unexpectedly closed'}
 Assert-Hidden 'after diagnostics resize'
 Invoke-Control 30
 Wait-For {!(Visible 13) -and (Visible 23)} 'Returning to library did not restore inspector'
 Invoke-Control 38
 Wait-For {(Visible 39) -and !(Visible 23)} 'Rename overlay did not open'
 Assert-Hidden 'before rename resize'
 Set-Size
 if(!(Visible 39)){throw 'Rename overlay unexpectedly closed'}
 Assert-Hidden 'after rename resize'
 Invoke-Control 40
 Wait-For {!(Visible 39) -and (Visible 23)} 'Cancelling rename did not restore inspector'
 Invoke-Control 62
 Wait-For {!(Visible 23)} 'Inspector did not collapse'
 Invoke-Control 26
 Wait-For {Visible 13} 'Diagnostics did not open with collapsed inspector'
 Set-Size -1
 Assert-Hidden 'after collapsed inspector report resize'
 Invoke-Control 30
 Wait-For {!(Visible 13) -and !(Visible 23)} 'Returning from report changed collapsed inspector state'
 Invoke-Control 62
 Wait-For {Visible 23} 'Inspector did not re-expand'
 if((& $ctl status) -notmatch '^host=0x0 '){throw 'Isolated host unexpectedly running'}
 'PASS: Diagnostics and Rename keep the inspector hidden after resize, and restore it on return.'
} finally {
 if($p -and !$p.HasExited){
  if([ReportLayoutQA]::Mine($w,$p.Id)){[void][ReportLayoutQA]::PostMessageW($w,16,[IntPtr]::Zero,[IntPtr]::Zero)}
  if(!$p.WaitForExit(3500)){
   if($p.Path -cne $exe){throw 'Refusing to terminate a process not owned by this lab'}
   $p.Kill();[void]$p.WaitForExit(2000)
  }
 }
 [void][ReportLayoutQA]::SetThreadDpiAwarenessContext($prevDpi)
 $env:SMILEY_HOME=$oldHome
}
