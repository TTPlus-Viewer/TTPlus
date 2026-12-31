param([Parameter(Mandatory)][string]$Version,[Parameter(Mandatory)][string]$Publisher,[Parameter(Mandatory)][ValidateSet('client','installer')][string]$Phase)
$ErrorActionPreference='Stop'
& "$PSScriptRoot/Verify.ps1" -Directory signed -Version $Version -Publisher $Publisher -Setup:($Phase -eq 'installer')
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root=$PWD.Path
New-Item -ItemType Directory result | Out-Null
if ($Phase -eq 'client') {
 Copy-Item signed/*.exe stage/ -Force
 & "$PSScriptRoot/CheckPayload.ps1" -Folder stage
 # PowerShell 5 ZIP paths must use slashes for the viewer updater.
 $zip=[IO.Compression.ZipFile]::Open("$root/result/payload.zip",'Create')
 try {
  foreach ($f in Get-ChildItem stage -Recurse -File -Force) {
   $entry=$f.FullName.Substring("$root\stage\".Length).Replace('\','/')
   [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$f.FullName,$entry) | Out-Null
  }
 } finally { $zip.Dispose() }
 git archive --format=zip --output=result/source.zip HEAD
 if ($LASTEXITCODE) {throw 'Cannot archive source'}
} else {
 Copy-Item signed/*.exe result/
 Copy-Item stage/* result/
}
$lines=Get-ChildItem result -File | Sort-Object Name | ForEach-Object { (Get-FileHash $_.FullName).Hash.ToLowerInvariant()+'  '+$_.Name }
$lines | Set-Content result/SHA256SUMS.txt -Encoding Ascii
if ($Phase -eq 'installer') {
 $zip="TTPlus-$Version-Windows-x64.zip"
 if (!(Test-Path "result/$zip")) {throw 'Missing portable package'}
 $lines | Where-Object { $_.EndsWith("  $zip") } | Set-Content "result/$zip.sha256" -Encoding Ascii
}
if ($env:GITHUB_STEP_SUMMARY) {
 '### SHA-256' >> $env:GITHUB_STEP_SUMMARY
 foreach ($line in $lines) { ('    '+$line) >> $env:GITHUB_STEP_SUMMARY }
}