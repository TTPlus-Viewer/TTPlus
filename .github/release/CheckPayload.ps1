param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference='Stop'
$root=(Get-Item -LiteralPath $Folder).FullName
$files=@(Get-ChildItem $root -File -Recurse -Force)
if ($files.Count -gt 256) {throw 'Payload file count'}
foreach ($file in $files) {
 $path=$file.FullName.Substring($root.Length+1).Replace('\','/')
 if ($file.Length -eq 0 -or $path -cnotmatch '\A(TT\+\.exe|TTPlusActivation\.exe|LICENSE|NOTICE\.md|THIRD-PARTY-LICENSES\.md|TRADEMARKS\.md|README\.md|assets/(dictionaries|fonts|emoji)/[A-Za-z0-9_-]+\.(txt|md))\z') {throw "Unexpected payload entry: $path"}
}
foreach ($name in 'TT+.exe','TTPlusActivation.exe','LICENSE','NOTICE.md','THIRD-PARTY-LICENSES.md','TRADEMARKS.md','README.md') {
 if (!(Test-Path -LiteralPath "$root/$name" -PathType Leaf)) {throw "Missing $name"}
}