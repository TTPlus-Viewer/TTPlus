param([Parameter(Mandatory=$true)][string]$Destination)
$ErrorActionPreference='Stop'
if(Test-Path -LiteralPath $Destination){throw 'Use an empty new destination'}
$dir=(New-Item -ItemType Directory -Path $Destination).FullName
Set-Location $PSScriptRoot
foreach($name in 'aurora-viewer.exe','TTPlusActivation.exe'){
    Copy-Item -LiteralPath "target/debug/$name" -Destination (Join-Path $dir ($name.Replace('aurora-viewer.exe','TT+.exe')))
}
foreach($name in 'LICENSE','NOTICE.md','THIRD-PARTY-LICENSES.md','TRADEMARKS.md','README.md'){
    Copy-Item -LiteralPath $name -Destination $dir
}
foreach($path in 'emoji','fonts','dictionaries'){
    New-Item -ItemType Directory -Path "$dir/assets/$path" | Out-Null
}
Copy-Item assets/emoji/LICENSE-OFL.txt "$dir/assets/emoji"
Copy-Item crates/aurora-viewer/assets/fonts/LICENSE-*.txt "$dir/assets/fonts"
$dict='crates/aurora-viewer/assets/dictionaries'
Copy-Item "$dict/README.md" "$dir/assets/dictionaries"
foreach($lang in Get-ChildItem $dict -Directory){
    $notice=Join-Path $lang.FullName 'LICENSE.txt'
    if(Test-Path $notice){Copy-Item $notice "$dir/assets/dictionaries/$($lang.Name)-LICENSE.txt"}
}


# Native __FILE__ and Cargo manifest paths can survive Rust's path remapping.
# Only normalize build prefixes in read-only data, before signing, at fixed byte length.
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Text;
public static class TTBuildPaths {
    public static void Normalize(string file, string home, string root) {
        byte[] b = File.ReadAllBytes(file);
        int pe = BitConverter.ToInt32(b,60), opt = pe+24;
        if (BitConverter.ToInt32(b,pe)!=0x4550 || BitConverter.ToUInt16(b,opt)!=0x20b ||
            BitConverter.ToInt32(b,opt+144)!=0 || BitConverter.ToInt32(b,opt+64)!=0)
            throw new InvalidDataException("Expected an unsigned x64 build without checksum");
        int start = opt+BitConverter.ToUInt16(b,pe+20);
        for(int i=0;i<BitConverter.ToUInt16(b,pe+6);i++) {
            int sec=start+40*i;
            if(Encoding.ASCII.GetString(b,sec,8).TrimEnd('\0')!=".rdata") continue;
            if((BitConverter.ToUInt32(b,sec+36)&0xa0000000U)!=0) throw new InvalidDataException();
            int lo=BitConverter.ToInt32(b,sec+20), end=checked(lo+BitConverter.ToInt32(b,sec+16));
            foreach(string prefix in new[]{home,root}) {
                if(prefix.Length<8 || !Path.IsPathRooted(prefix)) throw new InvalidDataException();
                foreach(Encoding enc in new[]{Encoding.UTF8,Encoding.Unicode}) {
                    byte[] src=enc.GetBytes(prefix+@"\");
                    byte[] dst=enc.GetBytes(@"X:\build".PadRight(prefix.Length,'_')+@"\");
                    if(dst.Length!=src.Length) throw new InvalidDataException("Use an ASCII build path");
                    for(int j=lo;j<=end-src.Length;j++) {
                        if(b[j]!=src[0]) continue;
                        int k=1;
                        while(k<src.Length && b[j+k]==src[k]) k++;
                        if(k==src.Length) Buffer.BlockCopy(dst,0,b,j,k);
                    }
                }
            }
            File.WriteAllBytes(file,b);
            return;
        }
        throw new InvalidDataException("No read-only data section");
    }
}
'@
[TTBuildPaths]::Normalize("$dir\TT+.exe",$env:USERPROFILE,$PSScriptRoot)

