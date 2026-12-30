param([string]$Bin="$PSScriptRoot\target\release")
$ErrorActionPreference='Stop'
$env:SMILEY_HOME="$PSScriptRoot\lab\grid-baseline"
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
try{
 # Keep the preexisting fixed-size fixture unchanged. Test-Raptors covers first launch.
 Set-Content "$env:SMILEY_HOME\raptors-inputfix-v1.done" 1
 $id=(Get-Item "$env:SMILEY_HOME\library\0486fa39*").Name
 $amber=(Get-Item "$env:SMILEY_HOME\library\03e82140*").Name
 $red=(Get-Item "$env:SMILEY_HOME\library\6e5436c1*").Name
 if((Get-FileHash "$env:SMILEY_HOME\library\$amber\files\DinoEye.exe").Hash -ne 'EC5A63DBE51A96C489BDF0813AF38011E37D228F6F72AC65B3E6E32523B0109B'){throw 'Unexpected Amber'}
 $metadata="$env:SMILEY_HOME\tag-$id.json"
 $manifest="$env:SMILEY_HOME\library\$id\files\LivelyInfo.json"
 $settings="$env:SMILEY_HOME\settings.json"
 $before=(Get-FileHash $manifest).Hash
 & $ctl select $red --always
 Start-Sleep -Seconds 3
 $original=Read-Playing RedRaptor
 $conf=(Get-FileHash $settings).Hash
 Open-Grid
 "DPI $([LibraryTest]::GetDpiForWindow($w))"
 Save-Preview 'grid'
 Invoke-Control 62
 [void][LibraryTest]::MoveWindow($w,10,10,3500,2200,$true)
 Start-Sleep -Milliseconds 250
 Test-Count 51
 Hit-Key 36
 if((Read-Selection) -ne 0){throw 'Home failed'}
 Hit-Key 39
 if((Read-Selection) -ne 1){throw 'Right failed'}
 Hit-Key 40
 $cols=(Read-Selection)-1
 "Columns $cols"
 Invoke-Control 62
 [void][LibraryTest]::MoveWindow($w,40,50,2670,2140,$true)
 Start-Sleep -Milliseconds 320
 Hit-Key 36
 Hit-Key 40
 "Narrow columns $(Read-Selection)"
 if((Read-Selection) -ge $cols){throw 'Resize did not reflow'}
 Save-Preview 'narrow-grid'
 Hit-Key 35
 if((Read-Selection) -ne 50){throw 'End failed'}
 Hit-Key 36
 $mem=@()
 foreach ($cycle in 1..4){
  foreach($sign in -1,1){
   foreach ($j in 1..35){
    [void][LibraryTest]::PostMessageW($list,522,($sign*120*65536),0)
    Start-Sleep -Milliseconds 15
    if($cycle -eq 1 -and $j -eq 12 -and $sign -eq -1){Save-Preview 'scrolled'}
   }
   Start-Sleep -Milliseconds 120
  }
  # Sample idle memory after the temporary scroll bitmap has been released.
  Start-Sleep -Milliseconds 350
  $p.Refresh()
  $mem += [math]::Round($p.PrivateMemorySize64/1MB,2)
 }
 "Private MiB after scroll cycles $mem"
 [void][LibraryTest]::MoveWindow($w,100,50,3420,2232,$true)
 Invoke-Control 27
 Save-Preview 'stop'
 Invoke-Control 40
 Type-Value 33 'fLuIds'
 Save-Preview 'query'
 Test-Count 1
 Invoke-Control 38
 Save-Preview 'rename'
 $new="Delta Aurora $([guid]::NewGuid().ToString().Substring(0,6))"
 Type-Value 39 $new
 Invoke-Control 46
 Test-Count 0
 Save-Preview 'emptyquery'
 Invoke-Control 34
 Type-Value 33 $new.ToUpperInvariant()
 Test-Count 1
 $tag=Get-Content $metadata -Raw|ConvertFrom-Json
 if ($tag.name -ne $new){throw 'Rename failed'}
 if(!$tag.favorite){
  $rect=[int[]]::new(4)
  [void][LibraryTest]::GetWindowRect($list,$rect)
  $span=$rect[2]-$rect[0]+30
  $columns=[math]::Floor($span/(248*3))
  $center=[int][math]::Floor($span/$columns)-30-60
  [void][LibraryTest]::PostMessageW($list,513,1,(54*65536+$center))
  Start-Sleep -Milliseconds 300
 }
 if(!(Get-Content $metadata -Raw|ConvertFrom-Json).favorite){throw 'Tile star did not toggle'}
 Invoke-Control 36
 Test-Count 1
 Type-Value 33 "missing wall"
 Test-Count 0
 Invoke-Control 34
 Test-Count 1
 Save-Preview 'favorite'
 if((Get-FileHash $settings).Hash -ne $conf -or (Get-FileHash $manifest).Hash -ne $before){throw 'State changed'}
 Close-Grid
 if ((Read-Playing RedRaptor) -ne $original){throw 'Closing library stopped renderer'}
 Open-Grid
 Invoke-Control 36
 Type-Value 33 $new.ToLowerInvariant()
 Test-Count 1
 Invoke-Control 38
 Invoke-Control 47
 Invoke-Control 34
 Test-Count 1
 Invoke-Control 37
 Test-Count 0
 Invoke-Control 35
 Test-Count 51
 "Rename/favorite persistence, combined search, original name and removal from favorites OK"
 Type-Value 33 'amber'
 Test-Count 1
 Invoke-Control 23
 $native=Read-Playing DinoEye
 Start-Sleep -Milliseconds 105
 Save-Preview 'xd'
 Start-Sleep -Milliseconds 700
 Save-Preview 'land'
 if((Get-Process -Id $original -ErrorAction Ignore)){throw 'Old renderer alive'}
 Type-Value 33 'red iris'
 Invoke-Control 23
 $last=Read-Playing RedRaptor
 Start-Sleep -Milliseconds 900
 if((Get-Process -Id $native -ErrorAction Ignore)){throw 'Amber still running'}
 Invoke-Control 27
 [void][LibraryTest]::PostMessageW([LibraryTest]::GetDlgItem($w,40),256,13,0)
 Start-Sleep -Milliseconds 250
 if((Read-Playing RedRaptor) -ne $last){throw 'Cancel stopped player'}
 Invoke-Control 27
 [void][LibraryTest]::PostMessageW([LibraryTest]::GetDlgItem($w,46),245,0,0)
 Start-Sleep -Milliseconds 72
 Save-Preview 'bye'
 if(!$p.WaitForExit(5000)){throw 'Shutdown timeout'}
 Start-Sleep -Seconds 2
 if ((& $ctl status) -notmatch '^host=0x0 ' -or (Get-Process -Id $last -ErrorAction Ignore)){throw 'Shutdown incomplete'}
 'Native switch, cancel, shutdown and process cleanup OK'
}finally{
 if($p -and !$p.HasExited){[void]$p.CloseMainWindow(); [void]$p.WaitForExit(3000)}
 if((& $ctl status) -notmatch '^host=0x0 '){& $ctl quit}
 [void][LibraryTest]::SetThreadDpiAwarenessContext($old)
}
