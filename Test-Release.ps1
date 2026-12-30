param([string]$Bin="",[string]$Version="")
$ErrorActionPreference='Stop'
if (!$Version) { $Version = [regex]::Match((Get-Content "$PSScriptRoot\media\Cargo.toml" -Raw),'(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value }
if (!$Version) { throw 'Expected package version unavailable' }
if (!$Bin) { $Bin="$PSScriptRoot\dist\$Version\Smiley" }
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class SmileyResource {
 [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr LoadLibraryExW(string path, IntPtr file, uint flags);
 [DllImport("kernel32.dll")] public static extern IntPtr FindResourceW(IntPtr module, IntPtr name, IntPtr type);
 [DllImport("kernel32.dll")] public static extern IntPtr LoadResource(IntPtr module, IntPtr info);
 [DllImport("kernel32.dll")] public static extern IntPtr LockResource(IntPtr data);
 [DllImport("kernel32.dll")] public static extern bool FreeLibrary(IntPtr module);
}
'@
$sums=Get-Content "$Bin\SHA256SUMS.txt"
$starterHashes=@{
 'DinoEye-Amber-DX12-InputFix.zip'='CCB3DEAAE3B21110F2030B866646929CA148BD5448271CDF1AC8CFDBEA75A8F4'
 'Red-Iris-Raptor-DX12-InputFix.zip'='3B78651BF1DABE28555CB21DC2C63C6A47981FB2D73C51095A50B374C28FFEA0'
 'EventHorizon-Native-DX12-Lively.zip'='85C1C82ACCFCD6FDEFCF4D0E6C2E2100019D63E54B8DA1556BB5BF5736D65C8C'
 'EventHorizon-Third-Party-Notices.zip'='0944937DB9056AF4CC37E9D0834BF46416351478B4CA79B9580E9CF420C93415'
}
foreach($name in $starterHashes.Keys){
 $hash=(Get-FileHash -LiteralPath (Join-Path $Bin $name)).Hash
 if($hash -cne $starterHashes[$name] -or "$hash  $name" -notin $sums){throw "Bundled archive mismatch $name"}
}
foreach($file in Get-ChildItem "$Bin\*.exe","$Bin\*.dll"){
 $hash=(Get-FileHash -LiteralPath $file.FullName).Hash
 if ("$hash  $($file.Name)" -notin $sums){throw "Checksum mismatch $file"}
 if ($file.Extension -eq '.dll'){continue}
 if ($file.VersionInfo.ProductVersion -cne $Version -or $file.VersionInfo.FileVersion -cne $Version) { throw "Version metadata mismatch $file ($($file.VersionInfo.ProductVersion), expected $Version)" }
 if($file.VersionInfo.ProductName -cne 'smiley.exe' -or $file.VersionInfo.Comments -cne 'Because it makes you smile.'){throw "Metadata mismatch $file"}
 $m=[SmileyResource]::LoadLibraryExW($file.FullName,0,2)
 if (!$m){throw "No resources in $file"}
 try{
  $r=[SmileyResource]::FindResourceW($m,101,14)
  if(!$r){throw "Missing group icon in $file"}
  $p=[SmileyResource]::LockResource([SmileyResource]::LoadResource($m,$r))
  if(!$p -or [Runtime.InteropServices.Marshal]::ReadInt16($p,4) -ne 7){throw 'Incorrect group size'}
  $sizes=0..6|ForEach-Object {
   $offset=6+$_*14
   $w=[Runtime.InteropServices.Marshal]::ReadByte($p,$offset)
   $h=[Runtime.InteropServices.Marshal]::ReadByte($p,$offset+1)
   $id=[Runtime.InteropServices.Marshal]::ReadInt16($p,$offset+12)
   if ($w -ne $h -or ![SmileyResource]::FindResourceW($m,$id,3)){throw "Invalid icon $id"}
   if($w){$w}else{256}
  }
  if(($sizes -join ',') -ne '16,24,32,48,64,128,256'){throw "Incorrect icon sizes $sizes"}
  Write-Host "$($file.Name) verified metadata and embedded icons $sizes"
 }finally{[void][SmileyResource]::FreeLibrary($m)}
}
