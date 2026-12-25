$env:CARGO_HOME="$PSScriptRoot\.tools\cargo"
$env:RUSTUP_HOME="$PSScriptRoot\.tools\rustup"
$env:Path="$env:CARGO_HOME\bin;$env:Path"
$sysroot=rustc --print sysroot
$env:Path="$sysroot\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$env:Path"
$env:RUST_LOG="error"
$env:Path="$PSScriptRoot\.tools\bin;$env:Path"

