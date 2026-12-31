param([Parameter(Mandatory)][string]$Bin)
$ErrorActionPreference='Stop'
$exe=Join-Path (Resolve-Path -LiteralPath $Bin).Path 'Smiley.exe'
$version=(Get-Item -LiteralPath $exe).VersionInfo.ProductVersion
if (!$version){throw 'Manager version missing'}
$oldHome=$env:SMILEY_HOME
$root=(New-Item -ItemType Directory -Path "$PSScriptRoot\lab\notes-$([guid]::NewGuid())").FullName
$env:SMILEY_HOME=Join-Path $root 'data'
$marker=Join-Path $env:SMILEY_HOME "release-notes-$version.seen"
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class NotesQA {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls,string name);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint id);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h,uint m,UIntPtr w,StringBuilder l,uint flags,uint time,out UIntPtr result);
 public static string Text(IntPtr h){var b=new StringBuilder(8000); UIntPtr ignored; SendMessageTimeoutW(h,13,(UIntPtr)8000,b,2,1000,out ignored);return b.ToString();}
 public static bool Mine(IntPtr h,uint pid){uint got;GetWindowThreadProcessId(h,out got);return h!=IntPtr.Zero && got==pid;}
}
'@
function LabWindow { [NotesQA]::FindWindowW('Smiley.Library.1.Lab','smiley.exe  /  Wallpaper library') }
function Wait-For([scriptblock]$condition,[string]$message) {
 for($i=0;$i -lt 80;$i++){if(& $condition){return};Start-Sleep -Milliseconds 100}
 throw "$message (hwnd=$script:h parent visible=$([NotesQA]::IsWindowVisible($script:h)) report visible=$([NotesQA]::IsWindowVisible([NotesQA]::GetDlgItem($script:h,13))) button=$([NotesQA]::Text([NotesQA]::GetDlgItem($script:h,30))))"
}
function Open-Notes {
 if((LabWindow) -ne [IntPtr]::Zero){throw 'Another library lab is open'}
 $script:p=Start-Process -FilePath $exe -WindowStyle Normal -PassThru
 Wait-For { $script:h=LabWindow; [NotesQA]::Mine($script:h,$script:p.Id) } 'Lab library failed to open'
}
function Close-Notes {
 if($script:p -and !$script:p.HasExited){
  if([NotesQA]::Mine($script:h,$script:p.Id)){[void][NotesQA]::PostMessageW($script:h,16,0,0)}
  if(!$script:p.WaitForExit(3000)){
   if($script:p.Path -eq $exe){$script:p.Kill();$script:p.WaitForExit(2000)|Out-Null}
   else{throw 'Lab process identity changed'}
  }
 }
}
$p=$null;$h=[IntPtr]::Zero
New-Item -ItemType Directory -Path $env:SMILEY_HOME -Force|Out-Null
Set-Content -LiteralPath (Join-Path $env:SMILEY_HOME 'release-notes-0.4.1-rc.5.seen') -Value '0.4.1-rc.5' -NoNewline
try {
 Open-Notes
 Wait-For { [NotesQA]::IsWindowVisible([NotesQA]::GetDlgItem($h,13)) -and ([NotesQA]::Text([NotesQA]::GetDlgItem($h,30))) -eq 'Dismiss' } 'First launch does not show notes'
 $t=[NotesQA]::Text([NotesQA]::GetDlgItem($h,13))
 $required=if($version -ceq '0.4.7'){@('SHUTDOWN','15 seconds','refresh')}elseif($version -ceq '0.4.6'){@('thumbnail','24 and 64','repaint')}elseif($version -ceq '0.4.5'){@('Add Folder','resizing','redraw')}elseif($version -ceq '0.4.4'){@('aspect ratio','Selected Wallpaper','shorter window heights')}elseif($version -ceq '0.4.3'){@('Favorites','BlackHole Spectacle','individual completion receipts','third-party notices','Sound FX','Plain OLED','Compact')}elseif($version -ceq '0.4.3-rc.1'){@('Favorites','Sound FX','Plain OLED','Compact')}elseif($version -ceq '0.4.2'){
  @('Favorites','preferences','optional Web controls','Damaged imports','Interrupted removals','modal','readiness')
 }else{
  @('Amber Raptor','Red Iris Raptor','readiness','settings','stable')
 }
 if($t -notlike "*$version*" -or $t -like '*silently download eligible releases*' -or ($version -ceq '0.4.2' -and $t -like '*Amber Raptor (DinoEye Amber)*')){throw "Incorrect release notes version: $t"}
 foreach($term in $required){if($t -notlike "*$term*"){throw "Incomplete release notes ($term): $t"}}
 if(Test-Path -LiteralPath $marker){throw 'Notes were marked seen without dismissal'}
 Close-Notes
 if(Test-Path -LiteralPath $marker){throw 'Closing the window incorrectly dismissed the notes'}
 Open-Notes
 Wait-For { [NotesQA]::IsWindowVisible([NotesQA]::GetDlgItem($h,13)) -and ([NotesQA]::Text([NotesQA]::GetDlgItem($h,30))) -eq 'Dismiss' } 'Undismissed notes did not reopen'
 if(![NotesQA]::PostMessageW($h,273,30,[NotesQA]::GetDlgItem($h,30))){throw 'Could not activate Dismiss'}
 Wait-For { (Test-Path -LiteralPath $marker) -and ![NotesQA]::IsWindowVisible([NotesQA]::GetDlgItem($h,13)) -and ([NotesQA]::Text([NotesQA]::GetDlgItem($h,30))) -eq 'Back to library' } 'Dismiss did not return to library'
 if((Get-Content -LiteralPath $marker -Raw).Trim() -cne $version){throw 'Incorrect version marker'}
 $seen=(Get-FileHash -LiteralPath $marker).Hash
 Close-Notes
 Open-Notes
 Start-Sleep -Milliseconds 900
 if([NotesQA]::IsWindowVisible([NotesQA]::GetDlgItem($h,13))){throw 'Dismissed notes appeared again'}
 if((Get-FileHash -LiteralPath $marker).Hash -ne $seen){throw 'Dismissal marker unexpectedly changed'}
 'PASS: first launch displayed current notes; closing did not dismiss; Dismiss returned to library; reopening skipped the dismissed version.'
}finally{
 Close-Notes
 $env:SMILEY_HOME=$oldHome
}
