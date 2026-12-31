# Independent TT+ client build from the matching source archive, Windows x64.
$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$env:TTPLUS_SOURCE_ARCHIVE='1'
$env:AURORA_VERSION_TAG='v1.0.2'
if (Test-Path crates/aurora-translator) { throw 'Unexpected local provider' }
cargo build --locked -p aurora-viewer --features auroratt-activation
if ($LASTEXITCODE) {throw 'Viewer build failed'}
$csc=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
& $csc /nologo /target:exe /platform:x64 /optimize+ /r:System.Windows.Forms.dll /r:System.IO.Compression.dll /r:System.Management.dll /r:System.Web.Extensions.dll '/out:target\debug\TTPlusActivation.exe' '.\client\TTPlusActivation.cs' '.\client\TTPlusUpdates.cs' '.\client\ReleaseMetadata.cs'
if ($LASTEXITCODE) {throw 'Client build failed'}
Write-Output 'Built target\debug\aurora-viewer.exe and target\debug\TTPlusActivation.exe'
