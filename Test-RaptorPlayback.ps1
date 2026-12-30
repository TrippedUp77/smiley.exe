param([string]$Bin="$PSScriptRoot\dist\0.4.4\Smiley")
$ErrorActionPreference="Stop"
$base=Join-Path $PSScriptRoot ('lab\run-'+(Get-Date -Format yyyyMMdd-HHmmss))
$env:SMILEY_HOME="$base\data"
$env:TEMP=$base
$env:TMP=$base
$ctl="$Bin\smileyctl.exe"
New-Item -ItemType Directory $base | Out-Null
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class ProbeMessage{
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,uint m,IntPtr a,IntPtr b);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
}
'@
function Copy-ProbePackage($dir,$exe,$sha){
 $path="$env:SMILEY_HOME\library\$dir\files"
 if ((Get-FileHash "$path\$exe").Hash -ne $sha) {throw 'Unexpected input build'}
 $dest=Join-Path $base $dir
 New-Item -ItemType Directory $dest | Out-Null
 Copy-Item -LiteralPath "$path\$exe" -Destination $dest
 if ((Get-FileHash "$dest\$exe").Hash -ne $sha) {throw 'Unexpected copy'}
 @{Title="Probe $exe";FileName=$exe;Type=0;Arguments='--probe'} | ConvertTo-Json | Set-Content "$dest\LivelyInfo.json" -Encoding utf8
 $result=& $ctl import $dest
 if ($result -notmatch '([0-9a-f]{64})'){throw "Failed to import $dir"}
 if($Matches[1] -eq $dir){throw 'Probe ID collision'}
 return $Matches[1]
}
if ((& $ctl status) -notmatch '^host=0x0 '){throw "Lab already running"}
$ui=Start-Process "$Bin\Smiley.exe" -WindowStyle Normal -PassThru
Start-Sleep -Seconds 2
if(!$ui.CloseMainWindow() -or !$ui.WaitForExit(5000)){throw 'Manager close failed'}
$one='bdaecf6a865e5984478694aa117e6486d805e93721d98a51dc5408e053377806'
$two='3b83084b6b0ceb52e18c8e6379683e993661a8830236b2dfa8874b5c5b6607c6'
if((& $ctl status) -notmatch '^host=0x0 ' -or (Test-Path "$env:SMILEY_HOME\settings.json")){throw 'Unexpected playback or configuration'}
$amber=Copy-ProbePackage $one DinoEye.exe EC5A63DBE51A96C489BDF0813AF38011E37D228F6F72AC65B3E6E32523B0109B
$red=Copy-ProbePackage $two RedRaptor.exe DD3205E11AFB1C24E8FDBE5654A520CDC999FCE1312E68D7744E05A64E4E2B38
function Test-ProbeWindow {
 # Native Rust stdout is UTF-8; explicitly decode it rather than the active OEM code page.
 $encoding=[Console]::OutputEncoding
 try { [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); $s=& $ctl status } finally { [Console]::OutputEncoding=$encoding }
 Write-Host $s
 if ($s -notmatch '^host=0x[0-9a-f]+ Playing \u2022 pid (\d+) \u2022 \d+ \u00d7 \d+ \u2022 HWND 0x([0-9a-f]+)(?: \u2022 \d+ ms to attach)?$'){throw 'No playback'}
 $child=[int]$Matches[1]
 $hwnd=[IntPtr]::new([Convert]::ToInt64($Matches[2],16))
 $owner=0u
 [void][ProbeMessage]::GetWindowThreadProcessId($hwnd,[ref]$owner)
 $proc=Get-Process -Id $child
 if ($owner -ne $child -or !$proc.Path.StartsWith($env:SMILEY_HOME)){throw 'Not our test process'}
 [void][ProbeMessage]::PostMessageW($hwnd,512,0,(1200*65536+400))
 Start-Sleep -Milliseconds 410
 $pos=1200*65536+3300
 foreach($msg in 512,513,514){[void][ProbeMessage]::PostMessageW($hwnd,$msg,[int]($msg -eq 513),$pos)}
 if(!($proc.Modules|Where-Object ModuleName -eq "d3d12.dll")){throw "Missing DX12"}; $proc.Modules | Where-Object ModuleName -match 'd3d12|webview|chrome' | Select-Object ModuleName
}
Write-Host $base
if ((& $ctl status) -notmatch '^host=0x0 '){throw "Lab already running"}
$oldDpi=[ProbeMessage]::SetThreadDpiAwarenessContext(-4)
try{
 foreach($id in $one,$two){
   & $ctl select $id --trust-this-digest --always
   if($LASTEXITCODE){throw 'Explicit selection failed'}
   Start-Sleep -Seconds 4
   Test-ProbeWindow
   if(!(Get-Process DinoEye,RedRaptor -ErrorAction Ignore|Where-Object Path -like "$env:SMILEY_HOME\library\$id\*")){throw 'Unexpected renderer'}
   "PASS original $id"
 }
 & $ctl select $amber --trust-this-digest --always
 Start-Sleep -Seconds 3
 Test-ProbeWindow
 & $ctl desktop | Select-Object -Last 6
 Start-Sleep -Milliseconds 1200
 & $ctl pause
 Start-Sleep -Seconds 2
 & $ctl status
 Start-Sleep -Milliseconds 1200
 & $ctl resume
 Start-Sleep -Seconds 3
 Test-ProbeWindow
 & $ctl select $red --trust-this-digest --always
 Start-Sleep -Seconds 4
 Test-ProbeWindow
 & $ctl desktop | Select-Object -Last 6
 Start-Sleep -Seconds 6
}finally{[void][ProbeMessage]::SetThreadDpiAwarenessContext($oldDpi);& $ctl quit;Start-Sleep -Seconds 2;& $ctl status;if(!$ui.HasExited){[void]$ui.CloseMainWindow()}}
if(@(Get-ChildItem $base -Filter "*frames.csv").Count -ne 2){throw "Missing probe results"}
foreach($csv in Get-ChildItem $base -Filter '*frames.csv'){
 $data=Import-Csv $csv -Header dt,w,h,t,x,y,open,radius,wave | Where-Object {$_.w -eq '3840' -and $_.h -eq '2400' -and $_.wave}
 if (!$data -or ($data|Measure-Object wave -Maximum).Maximum -lt 0.8){throw "Resolution or input issue on $csv"}
 $x=$data|Measure-Object x -Minimum -Maximum
 $r=$data|Measure-Object radius -Minimum -Maximum
 Write-Host "$($csv.Name) verified full size and click response, eye X $($x.Minimum) to $($x.Maximum), pupil $($r.Maximum) to $($r.Minimum)"
 if($x.Minimum -gt -6 -or $x.Maximum -lt 18 -or $r.Minimum -ge 0.8*$r.Maximum){throw "No directional tracking or pupil contraction in $csv"}
}
