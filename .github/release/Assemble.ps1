param([Parameter(Mandatory)][string]$Version,[Parameter(Mandatory)][string]$Publisher)
$ErrorActionPreference='Stop'
$root=$PWD.Path
$rel="$root/TTPlus-Setup/release"
$utf=[Text.UTF8Encoding]::new($false,$true)
$pub=[Convert]::FromBase64String((Get-Content "$PSScriptRoot/update-pin.txt" -Raw))
[IO.File]::WriteAllBytes("$rel/release.pub",$pub)
if ((Get-FileHash "$rel/release.pub").Hash -ne '550CE598C9904B2A46120AECBA3C4784F1AA603B45BEF26837B88A76E01F8951') {throw 'Unexpected public key'}
$data=[Convert]::FromBase64String($env:MANIFEST)
$e=$utf.GetString($data) | ConvertFrom-Json
if ($e.signature -cnotmatch '\A[0-9a-f]{128}\z') {throw 'Invalid manifest signature format'}
$sig=[byte[]](0..63|ForEach-Object {[Convert]::ToByte($e.signature.Substring(2*$_,2),16)})
$key=[Security.Cryptography.CngKey]::Import([byte[]](@(69,67,83,49,32,0,0,0)+$pub[1..64]),[Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
$verifier=[Security.Cryptography.ECDsaCng]::new($key)
try {
 $verifier.HashAlgorithm=[Security.Cryptography.CngAlgorithm]::Sha256
 if (!$verifier.VerifyData($utf.GetBytes($e.body),$sig)) {throw 'Manifest signature failed'}
} finally {$verifier.Dispose();$key.Dispose()}
$m=$e.body|ConvertFrom-Json
if ($m.version -cne $Version -or $m.channel -cne 'stable' -or $m.sequence -le 12 -or $m.expires -le [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() -or $m.package -ne (Get-FileHash "$rel/payload.zip").Hash -or $m.source -ne (Get-FileHash "$rel/source.zip").Hash) {throw 'Manifest mismatch or expired'}
[IO.File]::WriteAllBytes("$rel/manifest.json",$data)
Add-Type -AssemblyName System.IO.Compression.FileSystem
[IO.Compression.ZipFile]::ExtractToDirectory("$rel/payload.zip","$root/portable/TTPlus")
& "$PSScriptRoot/CheckPayload.ps1" -Folder portable/TTPlus
New-Item -ItemType Directory check,stage,scope | Out-Null
Copy-Item portable/TTPlus/*.exe check/
& "$PSScriptRoot/Verify.ps1" -Directory check -Version $Version -Publisher $Publisher
Copy-Item "$rel/release.pub" portable/TTPlus/TTPlusRelease.pub
Copy-Item "$rel/manifest.json" portable/TTPlus/TTPlusInstalled.json
[IO.Compression.ZipFile]::CreateFromDirectory("$root/portable","$root/stage/TTPlus-$Version-Windows-x64.zip")
Copy-Item "$rel/source.zip" "stage/TTPlus-$Version-source.zip"
Copy-Item "$rel/manifest.json","$rel/payload.zip","$rel/source.zip","$rel/release.pub" stage/
try { & "$root/TTPlus-Setup/Rebuild.ps1" } finally {Set-Location $root}
Copy-Item TTPlus-Setup/TTPlus-Setup.exe "scope/TTPlus-Setup-$Version.exe"
& "$PSScriptRoot/Verify.ps1" -Directory scope -Version $Version -Unsigned -Setup
$proc=Start-Process -FilePath "$root/scope/TTPlus-Setup-$Version.exe" -ArgumentList '/test' -PassThru -Wait -WindowStyle Hidden
if ($proc.ExitCode -ne 0) {throw 'Installer self-test failed'}