param([string]$Bin="$PSScriptRoot\target\release",[switch]$Baseline)
$ErrorActionPreference='Stop'
$env:SMILEY_HOME="$PSScriptRoot\lab\grid-baseline"
if(!(Test-Path "$env:SMILEY_HOME\library") -or (& "$Bin\smileyctl.exe" status) -notmatch '^host=0x0 '){throw 'Missing or busy test library'}
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class ScrollCheck {
 [DllImport("user32.dll")] public static extern bool SystemParametersInfoW(uint action,uint param,out int value,uint flags);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h,int m,int a,int b);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,int m,int a,int b);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
 [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,[Out]int[] r);
 [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
 [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h,IntPtr d);
 [DllImport("user32.dll")] static extern bool RedrawWindow(IntPtr h,IntPtr r,IntPtr region,uint flags);
 [DllImport("gdi32.dll")] static extern int GetPixel(IntPtr d,int x,int y);
 public static int Thumb(IntPtr bar) {
    int[] r=new int[4]; GetClientRect(bar,r);
    IntPtr d=GetDC(bar);
    try {
     for(int y=0;y<r[3];y+=3) {
       int p=GetPixel(d,4,y);
       if(p!=0x100d09 && p!=-1)return y;
     }
     return -1;
    } finally {ReleaseDC(bar,d);}
 }
 static int[] Sample(IntPtr list) {
    int[] r=new int[4]; GetClientRect(list,r);
    IntPtr dc=GetDC(list);
    var pixels=new System.Collections.Generic.List<int>();
    try {
      for(int y=0;y<100;y+=9)for(int x=6;x<r[2];x+=61)foreach(int row in new int[]{y,r[3]-y-1})
        pixels.Add(GetPixel(dc,x,row));
      return pixels.ToArray();
    } finally {ReleaseDC(list,dc);}
 }
 public static int Edges(IntPtr list) {
    var before=Sample(list);
    if(!RedrawWindow(list,IntPtr.Zero,IntPtr.Zero,0x101))throw new Exception("RedrawWindow");
    Thread.Sleep(110);
    var after=Sample(list);
    int bad=0; for(int i=0;i<before.Length;i++)if(before[i]!=after[i])bad++;
    return bad;
 }
 public static int[] Motion(IntPtr list,IntPtr bar) {
    var positions=new System.Collections.Generic.List<int>();
    var watch=System.Diagnostics.Stopwatch.StartNew();
    PostMessageW(list,522,-120*65536,0);
    while(watch.ElapsedMilliseconds<260){int p=Thumb(bar);if(positions.Count==0||positions[positions.Count-1]!=p)positions.Add(p);Thread.Sleep(5);}
    return positions.ToArray();
 }
}
'@
$old=[ScrollCheck]::SetThreadDpiAwarenessContext(-4)
$p=Start-Process "$Bin\Smiley.exe" -WindowStyle Normal -PassThru
try {
 Start-Sleep -Seconds 2
 $p.Refresh()
 $w=$p.MainWindowHandle
 $list=[ScrollCheck]::GetDlgItem($w,10)
 $bar=[ScrollCheck]::GetDlgItem($w,45)
 if(!$list -or !$bar -or [int][ScrollCheck]::SendMessageW($list,395,0,0) -ne 51){throw 'Expected 51 tiles'}
 [void][ScrollCheck]::PostMessageW($list,256,36,0)
 Start-Sleep -Milliseconds 400
 $top=[ScrollCheck]::Thumb($bar)
 $motion=1
 [void][ScrollCheck]::SystemParametersInfoW(0x1042,0,[ref]$motion,0)
 $initial=[ScrollCheck]::Edges($list)
 "At Home thumb $top, edge mismatches $initial"
 $p.Refresh()
 $before=$p.PrivateMemorySize64
 $path=[ScrollCheck]::Motion($list,$bar)
 "One wheel notch, thumb positions $path"
 $total=0
 foreach($delta in -120,-30,30,120,-120,120){
  foreach($i in 1..9){[void][ScrollCheck]::PostMessageW($list,522,($delta*65536),0);Start-Sleep -Milliseconds 11}
  Start-Sleep -Milliseconds 280
  $n=[ScrollCheck]::Edges($list)
  $total+=$n
  "Delta $delta thumb $([ScrollCheck]::Thumb($bar)), edge mismatches $n"
 }
 $y=[ScrollCheck]::Thumb($bar)
 [void][ScrollCheck]::SendMessageW($bar,513,1,(($y+12)*65536))
 [void][ScrollCheck]::SendMessageW($bar,514,0,(($y+12)*65536))
 Start-Sleep -Milliseconds 200
 $jump=[Math]::Abs([ScrollCheck]::Thumb($bar)-$y)
 "Grab without moving displaced thumb by $jump pixels"
 # Drag across the viewport to its limits. Compare the buffered frame after
 # releasing the mouse with the independent full repaint once idle.
 [void][ScrollCheck]::SendMessageW($bar,513,1,(($y+12)*65536))
 foreach($at in 400,850,1400,3000){
  [void][ScrollCheck]::SendMessageW($bar,512,1,($at*65536))
  Start-Sleep -Milliseconds 65
 }
 [void][ScrollCheck]::SendMessageW($bar,514,0,(3000*65536))
 Start-Sleep -Milliseconds 350
 $bottom=[ScrollCheck]::Thumb($bar)
 $n=[ScrollCheck]::Edges($list)
 $total+=$n
 "Dragged to bottom $bottom, edge mismatches $n"
 [void][ScrollCheck]::PostMessageW($list,522,(-120*65536),0)
 Start-Sleep -Milliseconds 200
 if($bottom -le $y -or $bottom -ne [ScrollCheck]::Thumb($bar)){throw 'Bottom clamp failed'}
 [void][ScrollCheck]::PostMessageW($list,522,(120*65536),0)
 Start-Sleep -Milliseconds 280
 $n=[ScrollCheck]::Edges($list)
 $total+=$n
 "Reversed at bottom, edge mismatches $n"
 [void][ScrollCheck]::PostMessageW($list,522,(360*65536),0)
 Start-Sleep -Milliseconds 28
 [void][ScrollCheck]::PostMessageW($list,256,36,0)
 Start-Sleep -Milliseconds 300
 if([ScrollCheck]::Thumb($bar) -ne 0){throw 'Late motion after Home'}
 Start-Sleep -Milliseconds 300
 $p.Refresh()
 "Idle private MiB before $([math]::Round($before/1MB,2)) after $([math]::Round($p.PrivateMemorySize64/1MB,2))"
 if(!$Baseline -and ($top -ne 0 -or $initial -or $total -or $jump -gt 3 -or ($motion -and $path.Count -lt 3))){throw 'Scroll regression'}
}finally{
 if(!$p.HasExited){[void]$p.CloseMainWindow();[void]$p.WaitForExit(3000)}
 [void][ScrollCheck]::SetThreadDpiAwarenessContext($old)
}
