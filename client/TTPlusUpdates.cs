using System;
using System.IO;
using System.IO.Compression;
using System.Diagnostics;
using System.Net;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;

using System.Web.Script.Serialization;
using System.Collections.Generic;

static class TTPlusUpdates {
    const string Site="https://api.ttplus.download/updates/";
    const string Installed="TTPlusInstalled.json";
    static readonly string Root=AppDomain.CurrentDomain.BaseDirectory;
    static readonly JavaScriptSerializer Json=new JavaScriptSerializer {MaxJsonLength=32768};
    static readonly UTF8Encoding Utf=new UTF8Encoding(false,true);
    public class Envelope { public string body {get;set;} public string signature {get;set;} }
    public class Release { public string channel {get;set;} public string version {get;set;} public string notes {get;set;} public string package {get;set;} public string source {get;set;} public int sequence {get;set;} public long expires {get;set;} public bool required {get;set;} }
    static void Check(bool ok){if(!ok)throw new InvalidDataException();}
    static string Digest(Stream input){
        using(var sha=SHA256.Create())return BitConverter.ToString(sha.ComputeHash(input)).Replace("-","").ToLowerInvariant();
    }
    static byte[] Public(string dir){
        var pub=File.ReadAllBytes(Path.Combine(dir,"TTPlusRelease.pub"));
        Check(pub.Length==65 && pub[0]==4);
        byte[] blob=new byte[72]; Buffer.BlockCopy(new byte[]{69,67,83,49,32,0,0,0},0,blob,0,8);
        Buffer.BlockCopy(pub,1,blob,8,64); return blob;
    }
    static Release Verify(string dir,string data,bool fresh){
        var e=Json.Deserialize<Envelope>(data);
        Check(Regex.IsMatch(e.signature,@"\A[0-9a-f]{128}\z"));
        var sig=new byte[64];for(int i=0;i<64;i++)sig[i]=Convert.ToByte(e.signature.Substring(i*2,2),16);
        using(var key=CngKey.Import(Public(dir),CngKeyBlobFormat.EccPublicBlob))
        using(var verifier=new ECDsaCng(key)){
            verifier.HashAlgorithm=CngAlgorithm.Sha256;
            Check(verifier.VerifyData(Utf.GetBytes(e.body),sig));
        }
        var x=Json.Deserialize<Release>(e.body);
        Check(Regex.IsMatch(x.channel,@"\A(ea|dev|stable)\z")&&x.sequence>1);
        Check(Regex.IsMatch(x.version,@"\A[0-9A-Za-z.+-]{1,32}\z")&&x.notes.Length<=2000);
        foreach(var hash in new[]{x.source,x.package})Check(Regex.IsMatch(hash,@"\A[0-9a-f]{64}\z"));
        if(fresh)Check(x.expires>DateTimeOffset.UtcNow.ToUnixTimeSeconds());
        return x;
    }
    // Only the installed, signature-verified launch build can graduate from EA.
    // Incoming manifests must still match the selected feed and advance its sequence.
    internal static string FeedFor(Release installed){
        return installed.channel=="ea" && installed.sequence==10 && installed.version=="1.0.0"
            ? "stable" : installed.channel;
    }
    static Release Current(string dir){
        string path=Path.Combine(dir,Installed);
        if(File.Exists(path)){
            var installed=Verify(dir,File.ReadAllText(path,Utf),false);
            installed.channel=FeedFor(installed);
            return installed;
        }
        path=Path.Combine(dir,"TTPlusChannel.txt");
        string ch=File.Exists(path)?File.ReadAllText(path).Trim():"stable";
        Check(ch=="ea"||ch=="dev"||ch=="stable");
        return new Release{channel=ch,sequence=1,version="0.9.15"};
    }
    public static string Build(){
        try{var x=Current(Root);return x.channel+"/"+x.sequence+"/"+x.version;}catch{return "stable/1/0.9.15";}
    }
    static void Download(string part,Stream dest,long max,bool progress=false){
        var req=(HttpWebRequest)WebRequest.Create(Site+part);
        req.AllowAutoRedirect=false;req.Timeout=15000;req.ReadWriteTimeout=30000;
        using(var response=(HttpWebResponse)req.GetResponse())
        using(var input=response.GetResponseStream()){
            Check(response.StatusCode==HttpStatusCode.OK && response.ContentLength<=max);
            var buffer=new byte[65536];int n,last=-1;long total=response.ContentLength;
            if(progress)Check(total>0&&total<=max);
            while((n=input.Read(buffer,0,buffer.Length))>0){max-=n;Check(max>=0);dest.Write(buffer,0,n);
                if(progress && dest.Position*100/total!=last){
                    last=(int)(dest.Position*100/total);
                    Console.WriteLine(Json.Serialize(new {status="progress",bytes=dest.Position,total=total}));
                }
            }
        }
    }
    static Release Next(string dir,string data){
        var x=Verify(dir,data,true);var current=Current(dir);
        Check(x.channel==current.channel && x.sequence>current.sequence);
        return x;
    }
    static void Apply(string stage,string dir){
        string data=File.ReadAllText(Path.Combine(stage,Installed),Utf);
        var x=Next(dir,data);
        var files=new List<string>();
        using(var input=File.OpenRead(Path.Combine(stage,"payload.zip"))){
            Check(Digest(input)==x.package);input.Position=0;
            using(var zip=new ZipArchive(input,ZipArchiveMode.Read)){
                long left=1500000000;
                foreach(var e in zip.Entries){
                    string name=e.FullName;
                    Check(Regex.IsMatch(name,@"\A(TT\+\.exe|TTPlusActivation\.exe|LICENSE|NOTICE\.md|THIRD-PARTY-LICENSES\.md|TRADEMARKS\.md|README\.md|assets/(dictionaries|fonts|emoji)/[A-Za-z0-9_-]+\.(txt|md))\z"));
                    Check((left-=e.Length)>=0 && e.Length>0 && files.Count<256);
                    string target=Path.Combine(dir,name),temp=Path.Combine(stage,name);
                    Check(File.Exists(target) && (File.GetAttributes(target)&FileAttributes.ReparsePoint)==0);
                    Directory.CreateDirectory(Path.GetDirectoryName(temp));
                    using(var from=e.Open())using(var to=File.Open(temp,FileMode.CreateNew,FileAccess.Write))from.CopyTo(to);
                    files.Add(name);
                }
            }
        }
        foreach(string name in new[]{"TT+.exe","TTPlusActivation.exe","LICENSE","NOTICE.md","THIRD-PARTY-LICENSES.md","TRADEMARKS.md","README.md"})Check(files.Contains(name));
        files.Add(Installed);
        var done=new Stack<string>();
        try{
            foreach(var name in files){
                string dest=Path.Combine(dir,name),tmp=Path.Combine(stage,name);
                if(name==Installed&&!File.Exists(dest))File.Move(tmp,dest);
                else File.Replace(tmp,dest,tmp+".previous");
                done.Push(name);
            }
        }catch{
            while(done.Count>0){
                string name=done.Pop(),prev=Path.Combine(stage,name+".previous");
                if(File.Exists(prev))File.Replace(prev,Path.Combine(dir,name),null);
            }
            throw;
        }
    }
    public static int Run(string[] args){
        string failure=null;
        try{
            if(args[0]=="--install"){
                var dir=Directory.GetParent(Root.TrimEnd('\\')).FullName;
                Check(Path.GetFileName(Root.TrimEnd('\\')).StartsWith(".tt-update-"));
                failure=Path.Combine(dir,".tt-install-error");
                try{using(var owner=Process.GetProcessById(int.Parse(args[1])))owner.WaitForExit();}
                catch(ArgumentException){}
                foreach(var peer in Process.GetProcessesByName("TT+"))using(peer){
                    try{if(String.Equals(peer.MainModule.FileName,Path.Combine(dir,"TT+.exe"),StringComparison.OrdinalIgnoreCase))peer.WaitForExit();}
                    catch(InvalidOperationException){}
                }
                using(var guard=File.Open(Path.Combine(dir,".tt-install.lock"),FileMode.OpenOrCreate,FileAccess.Write,FileShare.None))
                    Apply(Root,dir);
                return 0;
            }
            Console.OutputEncoding=Utf;
            if(args[0]=="--news" && args.Length==1){
                var channel=Current(Root).channel;
                using(var stream=new MemoryStream()){
                    Download("news/"+channel,stream,1500000);
                    Console.Write(Utf.GetString(stream.ToArray()));
                }
                return 0;
            }
            bool fetch=args[0]=="--fetch";
            Check(fetch?args.Length==3:args.Length==1);
            var current=Current(Root);
            Console.WriteLine(Json.Serialize(new {status="installed",release=current}));
            string marker=Path.Combine(Root,".tt-install-error");
            if(File.Exists(marker)){File.Delete(marker);Console.WriteLine("{\"status\":\"failed\"}");return 1;}
            if(!File.Exists(Path.Combine(Root,"TTPlusRelease.pub"))){
                Console.WriteLine("{\"status\":\"unconfigured\"}");return 0;
            }
            using(var ticket=File.Open(Path.Combine(Root,".tt-check.lock"),FileMode.OpenOrCreate,FileAccess.Write,FileShare.None)){
                string data;
                using(var s=new MemoryStream()){
                    try{Download(current.channel+".json",s,32768);}
                    catch(WebException ex){
                        using(var response=ex.Response as HttpWebResponse){
                            if(fetch||response==null||response.StatusCode!=HttpStatusCode.NotFound)throw;
                            Console.WriteLine("{\"status\":\"empty\"}");return 0;
                        }
                    }
                    data=Utf.GetString(s.ToArray());
                }
                var x=Verify(Root,data,false);
                Check(x.channel==current.channel && x.sequence>=current.sequence);
                if(!fetch && x.sequence==current.sequence){
                    Console.WriteLine("{\"status\":\"current\"}");return 0;
                }
                x=Next(Root,data);
                string id=Json.Deserialize<Envelope>(data).signature;
                if(!fetch){
                    Console.WriteLine(Json.Serialize(new {status="available",release=x,id=id}));return 0;
                }
                Check(id==args[2]);
                var stage=Directory.CreateDirectory(Path.Combine(Root,".tt-update-"+Guid.NewGuid().ToString("N"))).FullName;
                string file=Path.Combine(stage,"payload.zip");
                using(var stream=File.Open(file,FileMode.CreateNew,FileAccess.ReadWrite)){
                    Download(x.package+".zip",stream,750000000,true);
                    stream.Position=0;Check(Digest(stream)==x.package);
                }
                File.WriteAllText(Path.Combine(stage,Installed),data,Utf);
                string worker=Path.Combine(stage,"worker.exe");
                File.Copy(Path.Combine(Root,"TTPlusActivation.exe"),worker);
                using(var child=Process.Start(new ProcessStartInfo(worker,"--install "+int.Parse(args[1])){WorkingDirectory=stage,UseShellExecute=false,CreateNoWindow=true})){
                    Check(child!=null);
                }
                Console.WriteLine("{\"status\":\"ready\"}");
            }
            return 0;
        }catch{
            if(failure!=null){try{File.WriteAllText(failure,"1");}catch(IOException){}}
            return 1;
        }
    }
}
