$ErrorActionPreference='Stop'
$ctl="$PSScriptRoot\target\release\smileyctl.exe"
$test="$PSScriptRoot\lab\media-$(Get-Date -Format yyyyMMdd-HHmmss)"
$env:SMILEY_HOME="$test\data"
$env:SMILEY_TEST_WEB=1
New-Item -ItemType Directory "$test\web" | Out-Null
'{"Title":"Smiley web test","Type":1,"FileName":"index.html"}' | Set-Content "$test\web\LivelyInfo.json"
'{"colour":{"type":"color","value":"#23e19d"}}' | Set-Content "$test\web\LivelyProperties.json"
'<body style="background:#16202e"><script>function livelyPropertyListener(key,value){document.body.style.background=value;document.title="Ready "+value} function livelyWallpaperPlaybackChanged(e){document.body.style.opacity=e.IsPaused?.5:1}</script>' | Set-Content "$test\web\index.html"
$video="$HOME\AppData\Local\Lively Wallpaper\Library\wallpapers\mruc03gi.bzy\kitten.mp4"
if ((& $ctl status) -notmatch '^host=0x0 '){throw 'Test host busy'}
try{
 foreach($source in @($video,"$test\web")){
 $info=& $ctl import $source
 if($info -notmatch '([a-f0-9]{64})'){throw 'Import failed'}
 Write-Host $info
 if ($source -eq $video){& $ctl select $Matches[1] --always}else{& $ctl select $Matches[1] --trust-this-digest --always}
 Start-Sleep -Seconds 5
 & $ctl status
 & $ctl desktop | Select-Object -Last 6
 $player=Get-Process smiley-web,smiley-video -ErrorAction SilentlyContinue
 $player | Select-Object Name,Id,WorkingSet64,CPU | Format-Table
 $player.Modules | Where-Object ModuleName -match 'mfplay|mfplat|webview2|d3d' | Select-Object -ExpandProperty ModuleName
 Get-CimInstance Win32_Process | Where-Object ParentProcessId -eq $player.Id | Select-Object Name,ProcessId | Format-Table
 & $ctl pause
 Start-Sleep -Seconds 1
 & $ctl status
 & $ctl resume
 Start-Sleep -Seconds 2
 & $ctl status
 Get-ChildItem "$test\data" -Filter '*error*' | Get-Content
 }
}finally{& $ctl quit;Start-Sleep -Seconds 2;& $ctl status}

