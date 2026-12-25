param([string]$Bin="$PSScriptRoot\target\release")
$ErrorActionPreference='Stop'
$env:SMILEY_HOME="$PSScriptRoot\lab\data"
$env:SMILEY_TEST_WEB='1'
$c="$Bin\smileyctl.exe"
if ((& $c status) -notmatch '^host=0x0 '){throw 'Test session busy'}
$fluid="0486fa399f97f78ec99b49792eb79756e8baac1d60623f4da6456b84b29a9348"
$glow="cc606912c39df88593438c38b198305e32c39c830cc83ccab720936b207dda73"
$trace="$env:SMILEY_HOME\web-test.txt"
function Read-Trace {
 Start-Sleep -Milliseconds 850
 Get-Content $trace -Raw | ConvertFrom-Json
}
function Set-Field($id,$key,$value){
 $json=ConvertTo-Json -Compress -InputObject $value
 & $c set $id $key $json | Out-Null
 if($LASTEXITCODE){throw "Set failed for $key"}
}
try{
 & $c select $fluid --trust-this-digest --always
 Start-Sleep -Seconds 4
 & $c status
 & $c reset $fluid | Out-Null
 $before=Read-Trace
 $before|ConvertTo-Json -Compress
 Set-Field $fluid vorticity 37
 Set-Field $fluid bgColor '#cc3399'
 Set-Field $fluid randomSplats $true
 Set-Field $fluid bloomEnable $false
 Set-Field $fluid imgSelect 'black.png'
 Set-Field $fluid quality 2
 $after=Read-Trace
 $after|ConvertTo-Json -Compress
 if ($after.fluids[0] -ne 37 -or $after.fluids[1] -ne 256 -or $after.fluids[2] -or $after.fluids[3].r -ne 204 -or !$after.fluids[4] -or $after.background -notmatch 'wallpapers/black.png' -or $after.fluids[8] -or $after.errors.Count){throw 'Fluids did not apply changes'}
 & $c pause;Start-Sleep -Seconds 1;& $c status
 & $c resume;Start-Sleep -Seconds 1;& $c status
 & $c quit;Start-Sleep -Seconds 2
 & $c reload;Start-Sleep -Seconds 4
 $restart=Read-Trace
 $restart|ConvertTo-Json -Compress
 if ($restart.fluids[0] -ne 37 -or $restart.fluids[1] -ne 256){throw 'Restart did not restore'}
 & $c reset $fluid | Out-Null
 $reset=Read-Trace
 if ($reset.fluids[0] -ne 20 -or $reset.fluids[1] -ne 1024 -or !$reset.fluids[2]){throw 'Reset failed'}
 'Fluids reset and restart OK'
 & $c select $glow --trust-this-digest --always
 Start-Sleep -Seconds 5
 Set-Field $glow diagnostics $true
 Set-Field $glow variety 1
 & $c press $glow feed | Out-Null
 $glowTrace=Read-Trace
 $glowTrace|ConvertTo-Json -Compress
 if ('feed' -notin $glowTrace.calls -or $glowTrace.errors.Count){throw 'Button delivery failed'}
 if(!$glowTrace.observed.habitatFeed -or $glowTrace.observed.habitatVariety -ne "ember"){throw "Glowwood callbacks missing"}
 & $c reset $glow|Out-Null
 $shark='4b299cd09081b8608916708c06675c688f34b052421919a16cb8965d941c8e5a'
 & $c select $shark --trust-this-digest --always
 Start-Sleep -Seconds 4
 Set-Field $shark rampa 6
 Set-Field $shark rampaCustom '☀+-'
 Start-Sleep -Milliseconds 500
 Set-Field $shark cella 14
 $glyph=Read-Trace
 $glyph|ConvertTo-Json -Compress
 if (!$glyph.observed.sunGlyph){throw 'Stock custom glyph was not drawn'}
 & $c reset $shark|Out-Null
 $clip=(Get-ChildItem "$env:SMILEY_HOME\library\*\files\*\kitten.mp4","$env:SMILEY_HOME\library\*\files\kitten.mp4" -ErrorAction Ignore|Select-Object -First 1).FullName
 if (!$clip){$clip="$HOME\AppData\Local\Lively Wallpaper\Library\wallpapers\mruc03gi.bzy\kitten.mp4"}
 $out=& $c import $clip
 if ($out -notmatch '([a-f0-9]{64})'){throw 'No MP4'}
 $video=$Matches[1]
 & $c select $video --always;Start-Sleep -Seconds 4
 & $c status
 $caps=Get-Content "$env:SMILEY_HOME\media-$video.json" -Raw|ConvertFrom-Json
 $caps|ConvertTo-Json -Compress
 Set-Field $video scaling 1
 Set-Field $video loop $false
 if ($caps.high -ge 1.25){Set-Field $video speed 1.25}
 Start-Sleep -Seconds 1
 Set-Field $video loop $true
 Start-Sleep -Seconds 1
 $mp=Get-Content "$env:SMILEY_HOME\video-test.txt" -Raw | ConvertFrom-Json
 $mp | ConvertTo-Json -Compress
 if ($mp.aspect -ne 0 -or $mp.crop[1] -le 0 -or ($caps.high -ge 1.25 -and $mp.rate -ne 1.25) -or $null -ne $mp.values.volume){throw 'Incorrect MP4 scaling, rate or audio capability'}
 & $c reset $video|Out-Null
 & $c pause;Start-Sleep -Milliseconds 500;& $c status
 & $c resume;Start-Sleep -Milliseconds 500;& $c status
 Get-Content "$env:SMILEY_HOME\media-events.txt"
 $webm=(Get-Item "$env:SMILEY_HOME\library\80c5*\files\textures\no_signal.webm").FullName
 $out=& $c import $webm
 if ($out -notmatch '([a-f0-9]{64})'){throw 'No WebM'}
 $webid=$Matches[1]
 & $c select $webid --always
 Start-Sleep -Seconds 3
 Set-Field $webid speed 1.5
 Set-Field $webid scaling 2
 Set-Field $webid loop $false
 Start-Sleep -Seconds 5
 Get-Content "$env:SMILEY_HOME\video-test.txt","$env:SMILEY_HOME\media-events.txt"
 $video=Get-Content "$env:SMILEY_HOME\video-test.txt" -Raw | ConvertFrom-Json
 if ($video.rate -ne 1.5 -or $video.aspect -ne 0 -or $video.crop[1] -ne 0 -or $null -ne $video.values.volume){throw 'Incorrect WebM rate, stretch or audio capability'}
 $stopped=(Get-Content "$env:SMILEY_HOME\media-events.txt" -Raw).Trim()
 if (!$stopped.EndsWith(':end')){throw 'WebM did not stop at the end'}
 Set-Field $webid loop $true
 Start-Sleep -Seconds 3
 $again=(Get-Content "$env:SMILEY_HOME\media-events.txt" -Raw).Trim()
 $again
 # Native Media Engine loops seek internally without firing Ended.
 $ends=[regex]::Matches($again.Substring($stopped.Length),'(\d+):seek')
 if ($ends.Count -lt 2){throw 'WebM did not restart'}
 for ($i=1; $i -lt $ends.Count; $i++){
  if (([int]$ends[$i].Groups[1].Value - [int]$ends[$i-1].Groups[1].Value) -lt 540){throw 'WebM loop is too short'}
 }
 'WebM replay OK'
 & $c reset $webid|Out-Null
}finally{& $c quit;Start-Sleep -Seconds 1;& $c status}

