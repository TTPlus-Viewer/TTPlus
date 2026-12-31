param(
 [Parameter(Mandatory)][string]$Directory,
 [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
 [switch]$Unsigned,
 [switch]$Setup,
 [string]$Publisher
)
$ErrorActionPreference='Stop'
if (!$Unsigned -and [string]::IsNullOrWhiteSpace($Publisher)) { throw 'Missing approved certificate subject' }
$names=@('TT+.exe','TTPlusActivation.exe')
if ($Setup) { $names=@("TTPlus-Setup-$Version.exe") }
$files=@(Get-ChildItem -LiteralPath $Directory -Force)
if ($files.Count -ne $names.Count) { throw 'Unexpected signing scope' }
foreach ($f in $files) {
 if ($f.PSIsContainer -or ($f.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $f.Name -cnotin $names) { throw "Unexpected file: $f" }
 $m=$f.VersionInfo
 if ($m.ProductName -cne 'TT+' -or $m.ProductVersion -cne $Version -or $m.FileVersion -notin $Version,"$Version.0") { throw "Product/version mismatch: $f" }
 $s=Get-AuthenticodeSignature -LiteralPath $f.FullName
 if ($Unsigned) {
  if ($s.Status -ne 'NotSigned') { throw "Unexpected signature: $f" }
 } elseif ($s.Status -ne 'Valid' -or $s.SignatureType -ne 'Authenticode' -or $s.SignerCertificate.Subject -cne $Publisher -or !$s.TimeStamperCertificate) {
  throw "Missing or unexpected Windows signature or timestamp: $f"
 }
 Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256
}