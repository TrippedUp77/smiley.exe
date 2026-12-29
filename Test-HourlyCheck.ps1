param([Parameter(Mandatory)][string]$Package)
$ErrorActionPreference='Stop'
$root=(New-Item -ItemType Directory -Path "$PSScriptRoot\lab\hourly-$([guid]::NewGuid())" -Force).FullName
$version=(Get-Item -LiteralPath (Join-Path $Package 'Smiley.exe')).VersionInfo.ProductVersion
if (!$version){throw 'Missing manager version'}
$folder=(New-Item -ItemType Directory -Path "$root\Programs\Smiley\$version" -Force).FullName
Copy-Item -LiteralPath (Join-Path $Package 'Smiley.exe') -Destination $folder
$oldLocal=$env:LOCALAPPDATA
$oldHome=$env:SMILEY_HOME
$env:LOCALAPPDATA=$root
$env:SMILEY_HOME=$null
$cache=Join-Path $root 'Smiley\update-check.json'
function Invoke-Silent {
 $p=Start-Process -FilePath "$folder\Smiley.exe" -ArgumentList '--silent-update-check' -WindowStyle Hidden -PassThru
 if(!$p.WaitForExit(30000)){throw "Silent helper did not exit (PID $($p.Id))"}
 if($p.ExitCode -ne 0){throw "Silent helper failed ($($p.ExitCode))"}
 if($p.MainWindowHandle -ne 0){throw 'Silent helper created a visible window'}
}
try{
 Invoke-Silent
 if(!(Test-Path -LiteralPath $cache)){throw 'First silent check did not write isolated cache'}
 $state=Get-Content -LiteralPath $cache -Raw|ConvertFrom-Json
 if($state.installed -ne $version -or $state.attempted -le 0){throw 'Bad initial check timestamp'}
 $hash=(Get-FileHash $cache).Hash
 $time=(Get-Item $cache).LastWriteTimeUtc
 Invoke-Silent
 if((Get-FileHash $cache).Hash -ne $hash -or (Get-Item $cache).LastWriteTimeUtc -ne $time){throw 'Repeated call bypassed the hourly throttle'}
 $state.attempted=[DateTimeOffset]::UtcNow.ToUnixTimeSeconds()-3610
 $state | ConvertTo-Json -Depth 4 -Compress | Set-Content -LiteralPath $cache -Encoding utf8
 Invoke-Silent
 $after=Get-Content -LiteralPath $cache -Raw|ConvertFrom-Json
 if($after.attempted -le $state.attempted -or $after.installed -ne $version){throw 'Expired hourly cache was not refreshed'}
 if((Get-ChildItem $root -Recurse -Filter 'SmileySetup.exe').Count -ne 0){throw 'Automatic check downloaded an installer'}
 'PASS: isolated no-window helper checked GitHub, exited, reused the cache within one hour, rechecked an expired cache and downloaded no installer.'
}finally{
 $env:LOCALAPPDATA=$oldLocal
 $env:SMILEY_HOME=$oldHome
}
