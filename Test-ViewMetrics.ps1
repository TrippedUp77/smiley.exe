param([Parameter(Mandatory)][string]$Stable,[Parameter(Mandatory)][string]$Candidate,[switch]$Stress)
$ErrorActionPreference="Stop"
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class SampleWindow {
 [DllImport("user32.dll")]public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr x);
 [DllImport("user32.dll")]public static extern bool MoveWindow(IntPtr w,int x,int y,int a,int b,bool draw);
 [DllImport("user32.dll")]public static extern IntPtr GetDlgItem(IntPtr w,int id);
 [DllImport("user32.dll")]public static extern IntPtr SendMessageW(IntPtr w,int m,IntPtr a,IntPtr b);
 [DllImport("user32.dll")]public static extern bool PostMessageW(IntPtr w,int m,IntPtr a,IntPtr b);
}
'@
$prev=[SampleWindow]::SetThreadDpiAwarenessContext(-4)
$results=[Collections.Generic.List[object]]::new()
function Measure-WindowPhase($phase,$procs,[int]$seconds=4){
 $times=@{}
 foreach($proc in $procs){$proc.Refresh();$times[$proc.Id]=$proc.TotalProcessorTime.TotalMilliseconds}
 $watch=[Diagnostics.Stopwatch]::StartNew()
 if($phase -eq 'scroll'){
 foreach($direction in -1,1){
  foreach($i in 1..25){
   [void][SampleWindow]::PostMessageW($list,522,($direction*120*65536),0)
   Start-Sleep -Milliseconds 40
  }
 }
 Start-Sleep -Milliseconds 450
 }else{Start-Sleep -Seconds $seconds}
 $watch.Stop()
 foreach($proc in $procs){
 $proc.Refresh()
 if($proc.HasExited){throw 'Unexpected exit'}
 $results.Add([pscustomobject]@{build=$version;cards=$count;mode=$mode;phase=$phase;process=$proc.ProcessName;elapsedMs=$watch.ElapsedMilliseconds;cpuMs=[math]::Round($proc.TotalProcessorTime.TotalMilliseconds-$times[$proc.Id],2);privateMiB=[math]::Round($proc.PrivateMemorySize64/1MB,2);workingMiB=[math]::Round($proc.WorkingSet64/1MB,2);handles=$proc.HandleCount;threads=$proc.Threads.Count})
 }
}
try{
$env:SMILEY_HOME="$PSScriptRoot\lab\grid-baseline"
$count=51
if($Stress){
 $env:SMILEY_HOME=(New-Item -ItemType Directory "$PSScriptRoot\lab\stress-$([guid]::NewGuid())").FullName
 $src=New-Item -ItemType Directory "$env:SMILEY_HOME\samples"
 $jpg=Get-ChildItem "$PSScriptRoot\lab\grid-baseline\library\*\files\*.jpg"|Sort-Object Length|Select-Object -First 1
 $count=512
 foreach($i in 1..$count){
 $folder=New-Item -ItemType Directory "$src\sample-$i"
 Copy-Item $jpg.FullName "$folder\tile.jpg"
 @{Title="Tile $([math]::Floor($i/2))";FileName='tile.jpg';Type=12;Thumbnail='tile.jpg';Desc="ID $i"}|ConvertTo-Json|Set-Content "$folder\LivelyInfo.json"
 }
 & "$Candidate\smileyctl.exe" import $src.FullName|Out-Null
 Set-Content "$env:SMILEY_HOME\raptors-inputfix-v1.done" 1
}
foreach($bin in $Stable,$Candidate){
 $version=(Get-Item "$bin\Smiley.exe").VersionInfo.ProductVersion
 $c="$bin\smileyctl.exe"
 if((& $c status) -notmatch '^host=0x0 '){throw 'Lab busy'}
 Set-Content "$env:SMILEY_HOME\release-notes-$version.seen" $version -NoNewline
 $modes=if($bin -eq $Stable -or $Stress){0}else{0,5}
 foreach($mode in $modes){
 @{background=$mode;sound=$false}|ConvertTo-Json|Set-Content "$env:SMILEY_HOME\library-ui.json"
 $p=Start-Process "$bin\Smiley.exe" -WindowStyle Normal -PassThru
 try{
 Start-Sleep -Seconds 3
 $p.Refresh();$w=$p.MainWindowHandle
 [void][SampleWindow]::MoveWindow($w,5,5,3420,2190,$true)
 $list=[SampleWindow]::GetDlgItem($w,10)
 if([SampleWindow]::SendMessageW($list,395,0,0).ToInt32() -ne $count){throw 'Incorrect count'}
 [void][SampleWindow]::PostMessageW($list,256,36,0)
 Start-Sleep -Seconds 1
 Measure-WindowPhase open @($p)
 Measure-WindowPhase scroll @($p)
 [void][SampleWindow]::PostMessageW($w,274,61472,0)
 Start-Sleep -Seconds 1
 Measure-WindowPhase minimized @($p) 3
 }finally{if(!$p.HasExited){[void]$p.CloseMainWindow();if(!$p.WaitForExit(4000)){throw 'Close failed'}}}
 }
}
}finally{
 [void][SampleWindow]::SetThreadDpiAwarenessContext($prev)
 $results|Export-Csv "$PSScriptRoot\lab\metrics-$count.csv" -NoTypeInformation
 $results|Format-Table
}
