$ErrorActionPreference='Stop'
$root=Join-Path $env:RUNNER_TEMP ("tt-check-"+[guid]::NewGuid())
New-Item -ItemType Directory "$root/signed","$root/stage" | Out-Null
Set-Location $root
@"
using System.Reflection;
[assembly: AssemblyProduct("TT+")]
[assembly: AssemblyFileVersion("1.0.3.0")]
[assembly: AssemblyInformationalVersion("1.0.3")]
class Fixture { static void Main() {} }
"@ | Set-Content Fixture.cs -Encoding ASCII
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo '/out:signed\TT+.exe' Fixture.cs
if ($LASTEXITCODE) {throw 'fixture build'}
Copy-Item signed/TT+.exe signed/TTPlusActivation.exe
& "$PSScriptRoot/Verify.ps1" -Directory signed -Version 1.0.3 -Unsigned
function Assert-Rejection([scriptblock]$Operation,[string]$Expected) {
 try { & $Operation } catch {
  if ($_.Exception.Message -like "$Expected*") {Write-Host "Rejected: $Expected";return}
  throw
 }
 throw "Unexpected acceptance: $Expected"
}
Assert-Rejection { & "$PSScriptRoot/Package.ps1" -Version 1.0.3 -Publisher 'CN=Fixture' -Phase client } 'Missing or unexpected Windows signature'
if (Test-Path result) {throw 'Output created on failure'}
Assert-Rejection { & "$PSScriptRoot/Verify.ps1" -Directory signed -Version 1.0.4 -Unsigned } 'Product/version mismatch'
Copy-Item signed/TT+.exe signed/foreign.dll
Assert-Rejection { & "$PSScriptRoot/Verify.ps1" -Directory signed -Version 1.0.3 -Unsigned } 'Unexpected signing scope'
Assert-Rejection { & "$PSScriptRoot/CheckPayload.ps1" -Folder signed } 'Unexpected payload entry'
New-Item -ItemType Directory TTPlus-Setup/release | Out-Null
$bad=@{signature=('0'*128);body='{}'} | ConvertTo-Json -Compress
$env:MANIFEST=[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($bad))
Assert-Rejection { & "$PSScriptRoot/Assemble.ps1" -Version 1.0.3 -Publisher 'CN=Fixture' } 'Manifest signature failed'
if (Test-Path TTPlus-Setup/release/manifest.json) {throw 'Unverified manifest accepted'}