param([string]$Bin="$PSScriptRoot\target\release")
$ErrorActionPreference="Stop"
$root=New-Item -ItemType Directory "$PSScriptRoot\lab\upgrade-$([guid]::NewGuid())"
$env:SMILEY_HOME="$root\Smiley"
$cli="$Bin\smileyctl.exe"
$src="$HOME\AppData\Local\Stillwater"
New-Item -Type Directory "$root\Stillwater" |Out-Null
Copy-Item "$src\library" -Destination "$root\Stillwater" -Recurse
Copy-Item "$src\settings.json" -Destination "$root\Stillwater"
$result=& $cli migrate
if($LASTEXITCODE){throw 'Migration failed'}
Write-Host $result
$old=Get-Content "$root\Stillwater\settings.json" -Raw|ConvertFrom-Json
$new=Get-Content "$root\Smiley\settings.json" -Raw|ConvertFrom-Json
foreach($k in 'selected','trusted','screen','always','stop'){
 if(($old.$k -join ',') -ne ($new.$k -join ',')){throw "Mismatch $k"}
}
$before=(Get-FileHash "$root\Smiley\settings.json").Hash
$newcount=(& $cli list).Count
if($newcount -ne (Get-ChildItem "$src\library" -Directory).Count){throw 'Missing packages'}
'keep'|Set-Content "$root\Smiley\sentinel.txt"
'{}'|Set-Content "$root\Stillwater\settings.json"
& $cli migrate
if ((Get-FileHash "$root\Smiley\settings.json").Hash -ne $before -or (Get-Content "$root\Smiley\sentinel.txt") -ne 'keep'){throw 'Existing data changed'}
Write-Host "Selection, trust and all $newcount packages preserved"
$fields=0
$schemas=0
foreach($f in Get-ChildItem "$root\Smiley\library\*\files\LivelyProperties.json"){
 $props=& $cli props $f.Directory.Parent.Name |ConvertFrom-Json
 if($LASTEXITCODE){throw "Schema failure $($f.Directory.Parent.Name)"}
 $schemas++
 foreach($v in (Get-Content $f.FullName -Raw|ConvertFrom-Json).PSObject.Properties){
  if ($v.Value.type -in 'label','button'){continue}
  if ($null -eq $props.($v.Name)){throw "Missing setting $($v.Name)"}
  $fields++
 }
}
Write-Host "$schemas schemas, $fields typed values loaded"
$a=(Get-Item "$root\Smiley\library\0486fa39*").Name
$b=(Get-Item "$root\Smiley\library\cc606912*").Name
if ((& $cli status) -notmatch '^host=0x0 '){throw 'Lab in use'}
& $cli set $a vorticity 37 |Out-Null
& $cli set $b variety 1 |Out-Null
if ((& $cli props $a|ConvertFrom-Json).vorticity -ne 37 -or (& $cli props $b|ConvertFrom-Json).variety -ne 1){throw 'Independent write failed'}
& $cli reset $a |Out-Null
if ((& $cli props $a|ConvertFrom-Json).vorticity -ne 20 -or (& $cli props $b|ConvertFrom-Json).variety -ne 1){throw 'Reset crossed packages'}
Write-Host 'Independent settings and reset verified on the staged library'

