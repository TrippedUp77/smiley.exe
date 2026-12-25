param([string]$Bin="$PSScriptRoot\target\release")
$ErrorActionPreference='Stop'
$env:SMILEY_HOME="$PSScriptRoot\lab\data"
$ctl="$Bin\smileyctl.exe"
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class LibraryTest {
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w,IntPtr dc,uint opts);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w,[Out] int[] r);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w,int id);
 [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr w,uint m,IntPtr a,IntPtr b);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr w,uint m,IntPtr a,IntPtr b);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
'@
$env:SMILEY_TEST_WEB=1
if ((& $ctl status) -notmatch '^host=0x0 '){throw "Lab already running"}
$fluid='0486fa399f97f78ec99b49792eb79756e8baac1d60623f4da6456b84b29a9348'
& $ctl select $fluid --trust-this-digest --always
$old=[LibraryTest]::SetThreadDpiAwarenessContext(-4)
$p=Start-Process "$Bin\Smiley.exe" -PassThru -WindowStyle Normal
try{
 Start-Sleep -Seconds 3
 $p.Refresh()
 $w=$p.MainWindowHandle
 if (!$w){throw 'No library window'}
 function Save-Preview($label){
 $r=[int[]]::new(4)
 [void][LibraryTest]::GetWindowRect($w,$r)
 $frame=[Drawing.Bitmap]::new(($r[2]-$r[0]),($r[3]-$r[1]))
 $g=[Drawing.Graphics]::FromImage($frame)
 $dc=$g.GetHdc()
 [void][LibraryTest]::PrintWindow($w,$dc,2)
 $g.ReleaseHdc($dc);$g.Dispose()
 $small=$frame.GetThumbnailImage(1010,780,$null,[intptr]::Zero)
 $small.Save("$PSScriptRoot\lab\$label.png",[Drawing.Imaging.ImageFormat]::Png)
 $small.Dispose();$frame.Dispose()
 }

 function Invoke-Control([int]$id){
 $button=[LibraryTest]::GetDlgItem($w,$id)
 if(!$button){throw "Missing control $id"}
 [void][LibraryTest]::PostMessageW($button,245,0,0)
 Start-Sleep -Milliseconds 420
 }
 function Set-Choice([int]$id,[int]$index){
 $combo=[LibraryTest]::GetDlgItem($w,$id)
 [void][LibraryTest]::SendMessageW($combo,334,$index,0)
 [void][LibraryTest]::PostMessageW($w,273,(65536+$id),$combo)
 Start-Sleep -Milliseconds 320
 }
 Save-Preview 'main'
 Invoke-Control 31
 Save-Preview 'custom'
 Invoke-Control 42
 Invoke-Control 201
 Set-Choice 202 2
 $slider=[LibraryTest]::GetDlgItem($w,206)
 [void][LibraryTest]::SendMessageW($slider,1029,1,73)
 [void][LibraryTest]::PostMessageW($w,276,0,$slider)
 Start-Sleep -Milliseconds 800
 $web=Get-Content "$env:SMILEY_HOME\web-test.txt" -Raw|ConvertFrom-Json
 $web | ConvertTo-Json -Compress
 if(!$web.fluids[4] -or $web.fluids[1] -ne 256 -or $web.fluids[5] -ne 0.73){throw 'UI changes did not reach Fluids'}
 Invoke-Control 44
 Invoke-Control 44
 Save-Preview 'color'
 Invoke-Control 42
 Invoke-Control 41
 Invoke-Control 28
 Save-Preview 'system'
 Set-Choice 202 1
 Set-Choice 203 2
 Invoke-Control 204
 Invoke-Control 41
 $config=Get-Content "$env:SMILEY_HOME\settings.json" -Raw | ConvertFrom-Json
 if ($config.pointer -ne 2 -or $config.fullscreen -ne 1){throw 'Settings did not persist'}
 Invoke-Control 28
 Set-Choice 202 0
 Set-Choice 203 0
 Invoke-Control 204
 Invoke-Control 41
}finally{
 if(!$p.HasExited){[void]$p.CloseMainWindow();[void]$p.WaitForExit(8000)}
 [void][LibraryTest]::SetThreadDpiAwarenessContext($old)
 Write-Host "Library exited $($p.HasExited)"
 & $ctl status
 & $ctl quit
 Start-Sleep -Seconds 1
 & $ctl status
}

