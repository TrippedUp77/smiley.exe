param([Parameter(Mandatory)][string]$Bin,[switch]$Baseline)
$ErrorActionPreference='Stop'
$Bin=(Resolve-Path -LiteralPath $Bin).Path
$exe=Join-Path $Bin 'Smiley.exe'
$ctl=Join-Path $Bin 'smileyctl.exe'
$lab=Join-Path $PSScriptRoot ("lab\inspector-preview-"+[guid]::NewGuid().ToString('N'))
$oldHome=$env:SMILEY_HOME
$env:SMILEY_HOME=Join-Path $lab 'data'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class PreviewQA {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls,string name);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h,IntPtr dc,uint opts);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h,[Out]int[] r);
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
$prevDpi=[PreviewQA]::SetThreadDpiAwarenessContext([IntPtr]::new(-4))
function Wait-For([scriptblock]$condition,[string]$message,[int]$timeoutMs=2000) {
 $deadline=[DateTime]::UtcNow.AddMilliseconds($timeoutMs)
 do {
  if(& $condition){return}
  Start-Sleep -Milliseconds 50
 } while([DateTime]::UtcNow -lt $deadline)
 throw $message
}
function Visible([int]$id) { [PreviewQA]::IsWindowVisible([PreviewQA]::GetDlgItem($w,$id)) }
function Invoke-Control([int]$id) {
 if(![PreviewQA]::Mine($w,$p.Id)){throw 'Window identity changed'}
 $button=[PreviewQA]::GetDlgItem($w,$id)
 if(!$button -or ![PreviewQA]::IsWindowVisible($button)){throw "Control $id hidden or missing"}
 if(![PreviewQA]::PostMessageW($button,245,[IntPtr]::Zero,[IntPtr]::Zero)){throw "Click $id failed"}
}
function Open-Grid {
 $script:p=Start-Process -FilePath $exe -WindowStyle Normal -PassThru
 try{
  Wait-For { $p.Refresh();if($p.HasExited){throw "Manager exited ($($p.ExitCode)) during startup"};$script:w=$p.MainWindowHandle;[PreviewQA]::Mine($w,$p.Id) -and [PreviewQA]::IsWindowVisible($w) -and ((Visible 26) -or (Visible 13)) } 'Manager did not open' 10000
 }catch{
  "Startup pid=$($p.Id) alive=$(!$p.HasExited) MainWindowHandle=$($p.MainWindowHandle) classHWND=$w"
  "Owned windows: $([PreviewQA]::Describe([uint32]$p.Id))"
  if([PreviewQA]::Mine($w,$p.Id)){"Diagnostics visible=$(Visible 26), report visible=$(Visible 13), report=$([PreviewQA]::Text([PreviewQA]::GetDlgItem($w,13)))"}
  throw
 }
 "Startup owner pid=$($p.Id), hwnd=$w, Diagnostics visible=$(Visible 26), report visible=$(Visible 13)"
 if(Visible 13){
  "Startup report: $([PreviewQA]::Text([PreviewQA]::GetDlgItem($w,13)))"
  throw 'Unexpected startup report in isolated fixture'
 }
 Wait-For {Visible 26} 'Diagnostics control not ready' 4000
}
function Set-Size([int]$direction=1) {
 if(![PreviewQA]::Mine($w,$p.Id)){throw 'Window identity changed'}
 $r=[int[]]::new(4);$after=[int[]]::new(4)
 if(![PreviewQA]::GetWindowRect($w,$r)){throw 'Missing window bounds'}
 $dpi=[PreviewQA]::GetDpiForWindow($w)
 $width=$r[2]-$r[0];$height=$r[3]-$r[1]
 $deltaW=[int](36*$dpi/96)*$direction;$deltaH=[int](24*$dpi/96)*$direction
 if(![PreviewQA]::MoveWindow($w,$r[0],$r[1],($width+$deltaW),($height+$deltaH),$true)){throw 'Resize failed'}
 Start-Sleep -Milliseconds 250
 if(![PreviewQA]::GetWindowRect($w,$after)){throw 'Missing resized bounds'}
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
 if([PreviewQA]::FindLab('Smiley.Library.1.Lab') -ne [IntPtr]::Zero){throw 'Another isolated manager already owns the lab window'}
 if([PreviewQA]::FindLab('Smiley.Host.1.Lab') -ne [IntPtr]::Zero){throw 'Another isolated host already owns the lab window'}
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
 $bitmap=[Drawing.Bitmap]::new(320,200)
 try {
  $g=[Drawing.Graphics]::FromImage($bitmap)
  try{$g.Clear([Drawing.Color]::Lime);$g.FillRectangle([Drawing.Brushes]::Red,0,0,320,40);$g.FillRectangle([Drawing.Brushes]::Blue,0,160,320,40)}finally{$g.Dispose()}
  $bitmap.Save($image,[Drawing.Imaging.ImageFormat]::Png)
 }finally{$bitmap.Dispose()}
 $import=& $ctl import $image
 if($LASTEXITCODE -or $import -notmatch '[a-f0-9]{64}'){throw "Fixture import failed: $import"}
 if((& $ctl status) -notmatch '^host=0x0 '){throw 'Isolated host unexpectedly running'}
 Open-Grid
 Wait-For {Visible 23} 'Expected expanded inspector'
 $missing=0
 foreach($height in 660,700,770,900){
  $r=[int[]]::new(4);$c=[int[]]::new(4)
  if(![PreviewQA]::GetWindowRect($w,$r) -or ![PreviewQA]::GetClientRect($w,$c)){throw 'Missing bounds'}
  $dpi=[PreviewQA]::GetDpiForWindow($w);$scale=$dpi/96.0
  $outerWidth=[int](1100*$scale)+($r[2]-$r[0]-$c[2]);$outerHeight=[int]($height*$scale)+($r[3]-$r[1]-$c[3])
  if(![PreviewQA]::MoveWindow($w,$r[0],$r[1],$outerWidth,$outerHeight,$true)){throw 'Resize failed'}
  Start-Sleep -Milliseconds 450
  if(![PreviewQA]::GetClientRect($w,$c)){throw 'No client rectangle'}
  $logicalHeight=[int][Math]::Floor($c[3]/$scale);$logicalWidth=[int][Math]::Floor($c[2]/$scale)
  $base=if($Baseline -or $logicalHeight -ge 843){$logicalHeight-407}else{$logicalHeight-300}
  $ph=[Math]::Clamp($base-291,16,145);$threshold=if($Baseline){56}else{40}
  $frame=[Drawing.Bitmap]::new($c[2],$c[3]);$g=[Drawing.Graphics]::FromImage($frame);$dc=$g.GetHdc()
  try{if(![PreviewQA]::PrintWindow($w,$dc,3)){throw 'PrintWindow failed'}}finally{$g.ReleaseHdc($dc);$g.Dispose()}
  try {
   $frame.Save((Join-Path $lab "preview-$logicalHeight.png"),[Drawing.Imaging.ImageFormat]::Png)
   $x=[int](($logicalWidth-282+130)*$scale);$top=[int]((145+$ph*0.10)*$scale);$bottom=[int]((145+$ph*0.90)*$scale)
   $red=$frame.GetPixel($x,$top);$blue=$frame.GetPixel($x,$bottom)
   $complete=($ph -ge $threshold -and $red.R -gt 180 -and $red.G -lt 80 -and $blue.B -gt 180 -and $blue.R -lt 80)
   "Client ${logicalWidth}x${logicalHeight} DPI=$dpi height=$ph top=$red bottom=$blue complete=$complete"
   if(!$complete){$missing++}
  }finally{$frame.Dispose()}
  foreach($id in 11,12,23,24,25,31,37,38,32){if(!(Visible $id)){throw "Control $id disappeared at $logicalHeight"}}
 }
 if($Baseline){if($missing -lt 2){throw 'Baseline did not reproduce the expected crop/hidden preview'};"REPRODUCED: $missing sizes lost preview edges or entire preview"}elseif($missing){throw "Candidate lost preview edges at $missing sizes"}else{'PASS: all four resized inspector previews retain the full image and controls.'}
 if((& $ctl status) -notmatch '^host=0x0 '){throw 'Lab host unexpectedly running'}
} finally {
 if($p -and !$p.HasExited){
  if([PreviewQA]::Mine($w,$p.Id)){[void][PreviewQA]::PostMessageW($w,16,[IntPtr]::Zero,[IntPtr]::Zero)}
  if(!$p.WaitForExit(3500)){
   if($p.Path -cne $exe){throw 'Refusing to terminate a process not owned by this lab'}
   $p.Kill();[void]$p.WaitForExit(2000)
  }
 }
 [void][PreviewQA]::SetThreadDpiAwarenessContext($prevDpi)
 $env:SMILEY_HOME=$oldHome
}
