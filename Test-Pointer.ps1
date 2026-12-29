param([Parameter(Mandatory)][string]$Bin,[switch]$Baseline)
$ErrorActionPreference='Stop'
$env:SMILEY_HOME=(New-Item -ItemType Directory "$PSScriptRoot\lab\pointer-$([guid]::NewGuid())").FullName
$env:SMILEY_TEST_WEB='1'
$c="$Bin\smileyctl.exe"
if((& $c status) -notmatch '^host=0x0 '){throw 'Busy lab'}
$v=(Get-Item "$Bin\Smiley.exe").VersionInfo.ProductVersion
Set-Content "$env:SMILEY_HOME\release-notes-$v.seen" $v -NoNewline
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class PointerTest{
 [DllImport("user32.dll")]public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")]public static extern IntPtr SendMessageW(IntPtr h,int m,int a,int b);
 [DllImport("user32.dll")]public static extern bool PostMessageW(IntPtr h,int m,int a,int b);
 [DllImport("user32.dll")]public static extern bool GetClientRect(IntPtr h,[Out]int[] r);
 [DllImport("user32.dll")]public static extern bool SetWindowPos(IntPtr h,IntPtr top,int x,int y,int w,int height,uint flags);
 [DllImport("user32.dll")]public static extern int GetDpiForWindow(IntPtr h);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls,IntPtr name);
 [DllImport("user32.dll")]public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
}
'@
function Send-Event($h,$m,$a,$b){if($h -eq [intptr]::Zero -or ![PointerTest]::PostMessageW($h,$m,$a,$b)){throw "Event $m failed"}}
function Read-Position { [PointerTest]::SendMessageW($bar,1024,0,0).ToInt32() }
function Send-Point($m,$fraction){
 $x=[int]($pad+($width-2*$pad)*$fraction)
 Send-Event $bar $m ([int]($m -ne 514)) ($x+65536*$y)
}
function Test-Position($label,$expect){
 Start-Sleep -Milliseconds 180
 $got=Read-Position
 "$key $label expected $expect got $got"
 if(!$Baseline -and [math]::Abs($got-$expect) -gt 1){throw 'Wrong slider value'}
}
$prior=[PointerTest]::SetThreadDpiAwarenessContext(-4)
try{
 $out=& $c import "$PSScriptRoot\lab\loop-test\middle.mp4"
 if($out -notmatch '([a-f0-9]{64})'){throw 'Import failed'}
 $id=$Matches[1]
 & $c select $id --always
 Start-Sleep -Seconds 3
 $hw=[PointerTest]::FindWindowW('Smiley.Host.1.Lab',0)
 [void][PointerTest]::SendMessageW($hw,32769,1,514)
 Start-Sleep -Milliseconds 1600
 $w=[PointerTest]::FindWindowW('Smiley.Library.1.Lab',0)
 "Single sent tray click opened manager = $($w -ne 0)"
 if($w -eq [intptr]::Zero -and !$Baseline){throw 'Single-click failed'}
 if($w -eq [intptr]::Zero){Send-Event $hw 32769 1 515;Start-Sleep -Seconds 2;$w=[PointerTest]::FindWindowW('Smiley.Library.1.Lab',0)}
 Send-Event ([PointerTest]::GetDlgItem($w,31)) 245 0 0
 Start-Sleep -Milliseconds 500
 foreach($index in 1,0){
 $key=@('brightness','saturation')[$index]
 $bar=[PointerTest]::GetDlgItem($w,(200+$index))
 $r=[int[]]::new(4)
 if(![PointerTest]::GetClientRect($bar,$r)){throw 'Missing trackbar'}
 $dpi=[PointerTest]::GetDpiForWindow($bar)
 $pad=[int](6*$dpi/96);$width=$r[2];$y=[int]($r[3]/2)
 "$key dpi=$dpi bounds=$width x $($r[3]) initial=$(Read-Position)"
 Send-Event $bar 256 39 0;Send-Event $bar 257 39 0
 Test-Position key 101
 Send-Point 513 .8;Send-Point 514 .8
 Test-Position click 160
 Send-Point 513 .8
 foreach($n in 79..20){Send-Point 512 ($n/100);Start-Sleep -Milliseconds 3}
 Send-Point 514 .2
 Test-Position drag 40
 Start-Sleep -Milliseconds 350
 $live=(Get-Content "$env:SMILEY_HOME\video-test.txt" -Raw|ConvertFrom-Json).values.$key
 $saved=(& $c props $id|ConvertFrom-Json).$key
 "Live $live saved $saved"
 if(!$Baseline -and ($live -ne 40 -or $saved -ne 40)){throw 'Persistence failed'}
 if(!$Baseline){
  foreach($testDpi in 96,144,288){
   $width=[int](394*$testDpi/96);$pad=[int](6*$testDpi/96);$y=[int](14*$testDpi/96)
   if(![PointerTest]::SetWindowPos($bar,0,0,0,$width,($y*2),22)){throw 'Resize failed'}
   Start-Sleep -Milliseconds 60
   Send-Point 513 .25;Send-Point 514 .25
   Test-Position "geometry $testDpi" 50
   Send-Point 513 .25; Send-Point 512 .75; Send-Point 514 .75
   Test-Position "drag $testDpi" 150
   Send-Event $bar 256 36 0;Send-Event $bar 257 36 0
   Test-Position Home 0
   Send-Event $bar 256 35 0;Send-Event $bar 257 35 0
   Test-Position End 200
  }
  $handle=[IO.File]::Open("$env:SMILEY_HOME\prefs-$id.json",'Open','Read','Read')
  try{Send-Point 513 .4;Send-Point 514 .4;Start-Sleep -Milliseconds 95}finally{$handle.Dispose()}
  Start-Sleep -Milliseconds 780
  if((& $c props $id|ConvertFrom-Json).$key -ne 80){throw "Preference retry failed $key"}
  "$key recovered after write lock"
 }
 }
}finally{
 if((& $c status) -notmatch '^host=0x0 '){& $c quit;Start-Sleep -Seconds 2}
 [void][PointerTest]::SetThreadDpiAwarenessContext($prior)
}
