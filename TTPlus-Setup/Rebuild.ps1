param([switch]$Preview)
$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
Add-Type -AssemblyName System.IO.Compression.FileSystem
$base=$env:TEMP
$tmp=(New-Item -ItemType Directory "$base/setup-$([guid]::NewGuid())").FullName
$stage=(New-Item -ItemType Directory "$tmp\app").FullName
$rel="$PSScriptRoot/release"
if($Preview){
 $portable=Join-Path $PSScriptRoot 'portable'
 foreach($name in 'TT+.exe','TTPlusActivation.exe','LICENSE','NOTICE.md','THIRD-PARTY-LICENSES.md','TRADEMARKS.md','README.md'){
  Copy-Item -LiteralPath (Join-Path $portable $name) -Destination $stage
 }
 foreach($folder in 'emoji','fonts','dictionaries'){
  $target=New-Item -ItemType Directory -Path "$stage/assets/$folder" -Force
  foreach($file in Get-ChildItem "$portable/assets/$folder" -File){
   if($file.Name -match '^(LICENSE[-A-Za-z0-9_]*\.txt|[a-z_]+-LICENSE\.txt|README\.md)$'){Copy-Item -LiteralPath $file.FullName -Destination $target.FullName}
  }
 }
 if(@([IO.Directory]::GetFiles($stage,'*','AllDirectories')).Count -ne 24){throw 'Unexpected portable inventory'}
}else{
 $meta=(Get-Content "$rel/manifest.json" -Raw|ConvertFrom-Json).body|ConvertFrom-Json
 if($meta.channel -ne 'ea' -or $meta.sequence -ne 9 -or $meta.version -cne '0.9.15-ea.9' -or $meta.package -ne (Get-FileHash "$rel/payload.zip").Hash -or $meta.source -ne (Get-FileHash "$rel/source.zip").Hash){throw 'Mismatch'}
 [IO.Compression.ZipFile]::ExtractToDirectory("$rel/payload.zip",$stage)
 Copy-Item "$rel/release.pub" "$stage\TTPlusRelease.pub"
 Copy-Item "$rel/manifest.json" "$stage\TTPlusInstalled.json"
}
$crt='C:/Program Files (x86)/Microsoft Visual Studio/2022/BuildTools/VC/Redist/MSVC/14.44.35112/x64/Microsoft.VC143.CRT'
foreach($dll in 'vcruntime140','vcruntime140_1','msvcp140','msvcp140_1','msvcp140_2'){
 if((Get-AuthenticodeSignature "$crt/$dll.dll").Status -ne 'Valid'){throw $dll}
 Copy-Item "$crt/$dll.dll" $stage
}
$z="$tmp\bundle.zip"
[IO.Compression.ZipFile]::CreateFromDirectory($stage,$z,'Fastest',$false)
$zip=[IO.Compression.ZipFile]::OpenRead($z)
try{[IO.File]::WriteAllLines("$tmp\files.txt",[string[]]$zip.Entries.FullName)}finally{$zip.Dispose()}
[IO.File]::WriteAllText("$tmp\Build.cs",('static class Build{public const string Digest="'+(Get-FileHash $z).Hash+'";public const string Version="0.9.15 EA #9";public const int Sequence=9;public static readonly bool Preview='+$Preview.IsPresent.ToString().ToLowerInvariant()+';}'))
$net="$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319"
& "$net/csc.exe" /nologo /target:winexe /platform:x64 /optimize+ /codepage:65001 "/r:$net/WPF/PresentationCore.dll" "/r:$net/WPF/PresentationFramework.dll" "/r:$net/WPF/WindowsBase.dll" /r:System.Windows.Forms.dll /r:System.Xaml.dll /r:System.IO.Compression.dll /r:System.Web.Extensions.dll /r:Microsoft.CSharp.dll "/win32icon:ttplus.ico" "/resource:hero.png,hero" "/resource:logo.png,logo" "/resource:languages.txt,languages" "/resource:$stage\LICENSE,license" "/resource:$z,bundle" "/resource:$tmp\files.txt,files" "/out:$tmp\setup.exe" Program.cs "$tmp\Build.cs"
if($LASTEXITCODE){throw 'Compiler'}

if(Test-Path "$tmp/setup.exe"){if($Preview){Copy-Item "$tmp/setup.exe" ./TTPlus-Setup-QA.exe}else{Copy-Item "$tmp/setup.exe" ./TTPlus-Setup.exe}}
