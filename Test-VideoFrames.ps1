param([switch]$Full,[switch]$Color,[string]$Bin="$PSScriptRoot\target\release",[string]$Label="test",[double]$Rate=1,[int]$Millis=6250)
$ErrorActionPreference='Stop'
# Fixtures are isolated video-only imports. Use the stock 1 s noise WebM and
# a 1.5 s silent middle excerpt of the stock kitten MP4 (no black source frames).
$root="$PSScriptRoot\lab\loop-test"
$env:SMILEY_HOME=(New-Item -ItemType Directory "$root\$Label-$([guid]::NewGuid())").FullName
$env:SMILEY_TEST_WEB='1'
$ctl="$Bin\smileyctl.exe"
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Diagnostics;
using System.Collections.Generic;
public static class VideoFrames{
 [DllImport("user32.dll")] static extern IntPtr FindWindowExW(IntPtr parent,IntPtr after,[MarshalAs(UnmanagedType.LPWStr)]string cls,IntPtr name);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w,out int id);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr w,int m,int a,int b);
 public static IntPtr Window(int pid){IntPtr w=IntPtr.Zero;int id;while((w=FindWindowExW(IntPtr.Zero,w,"Smiley.Media",IntPtr.Zero))!=IntPtr.Zero){GetWindowThreadProcessId(w,out id);if(id==pid)return w;}return IntPtr.Zero;}
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w, IntPtr after,int x,int y,int width,int height,uint flags);
 [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr w);
 [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr w,IntPtr d);
 [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr d);
 [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr d,int[] bmi,uint usage,out IntPtr bits,IntPtr file,int offset);
 [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc,IntPtr o);
 [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
 [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);
 [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr d,int x,int y,int w,int h,IntPtr src,int sx,int sy,int op);
 [DllImport("gdi32.dll")] static extern bool GdiFlush();
 [DllImport("dwmapi.dll")] static extern int DwmFlush();
 public static bool Full;
 public static string[] Record(int ms){
  var list=new List<string>(); list.Add("ms,mean,peak,hash,chroma");
  var dc=GetDC(IntPtr.Zero);var dst=CreateCompatibleDC(dc); IntPtr ptr;
  var info=new int[11];info[0]=40;info[1]=320;info[2]=-160;info[3]=2097153;
  var bmp=CreateDIBSection(dc,info,0,out ptr,IntPtr.Zero,0); var old=SelectObject(dst,bmp);
  try{
   var watch=Stopwatch.StartNew();
   while(watch.ElapsedMilliseconds<ms){
    DwmFlush();
    if(!BitBlt(dst,0,0,320,160,dc,Full?1760:120,Full?1120:95,0xCC0020))throw new Exception("Capture failed");
    GdiFlush();
    int chroma=0,total=0,max=0,hash=0;
    for(int i=0;i<320*160;i+=16){
     int p=Marshal.ReadInt32(ptr,4*i)&0xffffff;
     chroma+=Math.Abs((p>>16)-(p&255))+Math.Abs(((p>>8)&255)-(p&255));
     int v=((p>>16)+((p>>8)&255)+(p&255))/3;
     total+=v; max=Math.Max(max,v);hash=unchecked(hash*31+p);
    }
    list.Add(watch.ElapsedMilliseconds+","+total/3200+","+max+","+hash+","+(chroma/3200));
   }
  }finally{SelectObject(dst,old);DeleteObject(bmp);DeleteDC(dst);ReleaseDC(IntPtr.Zero,dc);}
  return list.ToArray();
 }
}
'@
[VideoFrames]::Full=$Full.IsPresent
$x=40;$width=480;$height=270
if($Full){$x=0;$width=3840;$height=2400}
$old=[VideoFrames]::SetThreadDpiAwarenessContext(-4)
try{
$files=if($Color){'middle.webm','middle.mp4'}else{'no_signal.webm','middle.mp4'}
foreach($file in $files){
 $result=& $ctl import "$root\$file"
 if($LASTEXITCODE -or $result -notmatch '([a-f0-9]{64})'){throw $result}
 $id=$Matches[1]
 if($Rate -ne 1){
 @{speed=$Rate}|ConvertTo-Json|Set-Content "$env:SMILEY_HOME\prefs-$id.json"
 }
 $p=Start-Process "$Bin\smiley-video.exe" -ArgumentList $id -PassThru -WindowStyle Normal
 try{
  for($j=0;$j -lt 100;$j++){
   $p.Refresh();$w=[VideoFrames]::Window($p.Id)
   if($w -ne [IntPtr]::Zero){break}
   Start-Sleep -Milliseconds 20
  }
  if($w -eq [IntPtr]::Zero -or ![VideoFrames]::SetWindowPos($w,-1,$x,$x,$width,$height,80)){throw 'No player window'}
  if($Color){
   function Read-Color {
    Start-Sleep -Milliseconds 300
    $px=[VideoFrames]::Record(1750)|ConvertFrom-Csv
    $luma=[math]::Round(($px|Measure-Object mean -Average).Average,2)
    $chroma=[math]::Round(($px|Measure-Object chroma -Average).Average,2)
    Write-Host "$file PID $($p.Id) mean $luma chroma $chroma"
    return @($luma,$chroma)
   }
   function Set-Level($name,$value){
    if($name -eq 'reset'){& $ctl reset $id|Out-Null}else{& $ctl set $id $name $value|Out-Null}
    if($LASTEXITCODE -or ![VideoFrames]::PostMessageW($w,32834,0,0)){throw "Failed $name"}
   }
   Start-Sleep -Milliseconds 650
   $a=Read-Color
   Set-Level brightness 50
   $b=Read-Color
   Set-Level saturation 0
   $grey=Read-Color
   if($b[0] -gt $a[0]*0.65 -or $grey[1] -gt 1 -or $a[1] -lt 2 -or $grey[0] -lt 1){throw "Color adjustment failed"}
   Set-Level reset
   $again=Read-Color
   if($again[1] -lt $a[1]*0.75 -or $again[0] -lt $a[0]*0.75){throw "Reset failed"}
   Set-Level brightness 125
   Set-Level saturation 140
   if($Rate -ne 1){Set-Level speed $Rate}
  }
  $offset=if($Color){[int]((Get-Date)-$p.StartTime).TotalMilliseconds}else{0}
  $data=[VideoFrames]::Record($Millis)
  $data|Set-Content "$env:SMILEY_HOME\$file.csv"
  $frames=$data|ConvertFrom-Csv
  if($p.HasExited){Get-Content "$env:SMILEY_HOME\video-error.txt";throw "Player failed"}
  $ev=Get-Content "$env:SMILEY_HOME\media-events.txt" -Raw
  $ev|Set-Content "$env:SMILEY_HOME\$file.events"
  $black=@($frames|Where-Object {[int]$_.ms -gt 600 -and [int]$_.peak -lt 10})
  "$file samples $($frames.Count) distinct $(($frames.hash|Sort-Object -Unique).Count) black $($black.Count) at $($black.ms|Select-Object -First 15)"
  $ev
  if($Label -ne 'baseline'){
   $v=Get-Content "$env:SMILEY_HOME\video-test.txt" -Raw|ConvertFrom-Json
   $loops=[regex]::Matches($ev,'(\d+):seek')
   if($black.Count -or $loops.Count -lt 3 -or $v.rate -ne $Rate){throw 'Loop continuity or rate failed'}
   $checked=0
   foreach($loop in $loops){
    $t=[int]$loop.Groups[1].Value-$offset
    if($t -lt 300 -or $t -gt $Millis-550){continue}
    $checked++
    $window=@($frames|Where-Object {[int]$_.ms -ge $t-250 -and [int]$_.ms -lt $t+500})
    if(($window.hash|Sort-Object -Unique).Count -lt 5){throw "Frozen at $t"}
   }
   "Windows checked $checked"
   if($checked -lt 3){throw "Incomplete boundary coverage"}
  }
 }finally{if(!$p.HasExited){if($w -ne [IntPtr]::Zero){[void][VideoFrames]::PostMessageW($w,16,0,0)};if(!$p.WaitForExit(4000)){throw "Player did not exit"};Start-Sleep -Milliseconds 400}}
}
}finally{[void][VideoFrames]::SetThreadDpiAwarenessContext($old);$env:SMILEY_HOME}
