// Production traffic uses HTTPS with platform trust. Only test fixtures use loopback.
using System;
using System.IO;
using System.Management;
using System.Net;
using System.Security.Cryptography;
using System.Text;
using System.Web.Script.Serialization;
using System.Collections.Generic;
using System.Threading;
using Microsoft.Win32;

static class TTPlusActivation {
    static readonly JavaScriptSerializer Json = new JavaScriptSerializer {MaxJsonLength=262144};
    static string Hex(byte[] data){return BitConverter.ToString(data).Replace("-","").ToLowerInvariant();}
    static string Hash(string s){using(var sha=SHA256.Create())return Hex(sha.ComputeHash(Encoding.UTF8.GetBytes(s)));}
    static string Post(string path,object body){
        var req=(HttpWebRequest)WebRequest.Create("https://api.ttplus.download/"+path);
        req.Method="POST"; req.Proxy=null; req.Timeout=path=="translate"?50000:6000; req.ReadWriteTimeout=req.Timeout;
        req.KeepAlive=false;
        req.Headers.Add("X-TTPlus-Build",TTPlusUpdates.Build());
        req.ServicePoint.Expect100Continue=false;
        req.AllowAutoRedirect=false; req.ContentType="application/json"; req.Headers.Add("X-Aurora-Pilot","1");
        byte[] bytes=Encoding.UTF8.GetBytes(Json.Serialize(body));req.ContentLength=bytes.Length;
        using(var stream=req.GetRequestStream())stream.Write(bytes,0,bytes.Length);
        using(var res=req.GetResponse())
        using(var reader=new StreamReader(res.GetResponseStream())){
            char[] chars=new char[65537];int n=reader.ReadBlock(chars,0,chars.Length);
            if(n>=chars.Length)throw new InvalidDataException();
            return new string(chars,0,n);
        }
    }
    static string Machine(){
        using(var query=new ManagementObjectSearcher("SELECT UUID FROM Win32_ComputerSystemProduct"))
        using(var rows=query.Get()){
            foreach(ManagementObject row in rows){
                Guid uuid;
                if(Guid.TryParse(Convert.ToString(row["UUID"]),out uuid)&&uuid!=Guid.Empty&&uuid.ToString("N")!=new string('f',32))
                    return Hash("auroratt-hwid-v1|"+uuid.ToString("N"));
            }
        }
        var id=Registry.GetValue(@"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Cryptography","MachineGuid",null) as string;
        if(String.IsNullOrEmpty(id))throw new InvalidDataException();
        return Hash("auroratt-install-v1|"+id);
    }
    static CngKey DeviceKey(bool create){
        const string name="AuroraTT.Pilot.Device.1";
        var platform=new CngProvider("Microsoft Platform Crypto Provider");
        foreach(var provider in new[]{platform,CngProvider.MicrosoftSoftwareKeyStorageProvider}){
            try{if(CngKey.Exists(name,provider))return CngKey.Open(name,provider);}catch(CryptographicException){}
        }
        if(!create)return null;
        foreach(var provider in new[]{platform,CngProvider.MicrosoftSoftwareKeyStorageProvider}){
            try{return CngKey.Create(CngAlgorithm.ECDsaP256,name,new CngKeyCreationParameters{Provider=provider,ExportPolicy=CngExportPolicies.None,KeyUsage=CngKeyUsages.Signing});}
            catch(CryptographicException){}
        }
        throw new CryptographicException();
    }
    // Only fixed stage names, transport status and exception types, never payloads.
    static void Failure(string stage,string reason){
        try{
            var folder=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Aurora","AuroraViewer","data","logs");
            Directory.CreateDirectory(folder);
            var file=Path.Combine(folder,"gateway-status.log");
            if(File.Exists(file)&&new FileInfo(file).Length>65536)File.WriteAllText(file,"");
            File.AppendAllText(file,DateTime.UtcNow.ToString("s")+"Z "+stage+" "+reason+Environment.NewLine);
        }catch(IOException){}catch(UnauthorizedAccessException){}
    }
    static string Challenge(){
        for(int attempt=0;;attempt++){
            try{return Json.Deserialize<Dictionary<string,string>>(Post("challenge",new {}))["nonce"];}
            catch(WebException e){
                if(attempt!=0||e.Response!=null)throw;
                Thread.Sleep(150);
            }
        }
    }
    static int Gateway(){
        Console.InputEncoding=new UTF8Encoding(false);
        Console.OutputEncoding=new UTF8Encoding(false);
        string line;
        while((line=Console.ReadLine())!=null){
            long id=0;
            string stage="decode";
            try{
                if(line.Length>131072)return 2;
                id=Convert.ToInt64(Json.Deserialize<Dictionary<string,object>>(line)["id"]);
                stage="device";
                using(var watchdog=new Timer(_=>Environment.Exit(2),null,65000,Timeout.Infinite)){
                using(var key=DeviceKey(id==0 && Convert.ToString(Json.Deserialize<Dictionary<string,object>>(line)["kind"])=="avatar_login")){
                    if(key==null)throw new InvalidDataException();
                    string machine=Machine();
                    stage="challenge";
                    string nonce=Challenge();
                    stage="sign";
                    if(nonce.Length!=64)throw new InvalidDataException();
                    string pub="04"+Hex(key.Export(CngKeyBlobFormat.EccPublicBlob)).Substring(16);
                    using(var signer=new ECDsaCng(key)){
                        signer.HashAlgorithm=CngAlgorithm.Sha256;
                        string msg="aurora-translate-v1|"+nonce+"|"+machine+"|"+pub+"|"+Hash(line);
                        string sig=Hex(signer.SignData(Encoding.ASCII.GetBytes(msg)));
                        stage="translate";
                        var reply=Post("translate",new {nonce=nonce,machine=machine,@public=pub,code=line,signature=sig});
                        stage="reply";
                        if(reply.Contains("\"error\""))Failure(stage,"provider_error");
                        Console.WriteLine(reply);
                    }
                }}
            }catch(WebException e){
                using(var response=e.Response as HttpWebResponse){
                    Failure(stage,e.Status.ToString()+" "+(response==null?0:(int)response.StatusCode));
                    Console.WriteLine(Json.Serialize(new {id=id,error=response!=null&&(int)response.StatusCode==423?"avatar_blocked":response!=null&&(int)response.StatusCode==428?"avatar_pending":response!=null&&response.StatusCode==HttpStatusCode.Conflict?"service_refused":"service_unavailable"}));
                }
            }catch(Exception e){Failure(stage,e.GetType().Name);Console.WriteLine(Json.Serialize(new {id=id,error="service_unavailable"}));}
        }
        return 0;
    }
    static int Main(string[] args){
        ServicePointManager.SecurityProtocol=SecurityProtocolType.Tls12;
        if(args.Length>0 && (args[0]=="--news" || args[0]=="--updates" || args[0]=="--fetch" || args[0]=="--install"))return TTPlusUpdates.Run(args);
        if(args.Length==1&&args[0]=="--probe"){
            try{return Challenge().Length==64?0:1;}catch(Exception){return 1;}
        }
        if(args.Length>0)return args.Length==1&&args[0]=="--gateway"?Gateway():2;
        using(var timeout=new Timer(_=>Environment.Exit(2),null,24000,Timeout.Infinite)){
        try{
            Console.OutputEncoding=new UTF8Encoding(false);
            string code=Console.ReadLine()??"";
            if(code.Length!=0&&code.Length!=48)return 2;
            using(var key=DeviceKey(code.Length>0)){
                if(key==null){Console.WriteLine("{\"state\":\"none\"}");return 0;}
                string machine=Machine();
                var challenge=Json.Deserialize<Dictionary<string,string>>(Post("challenge",new {}));
                string nonce=challenge["nonce"];
                if(nonce.Length!=64)return 2;
                byte[] blob=key.Export(CngKeyBlobFormat.EccPublicBlob);
                if(blob.Length!=72)return 2;
                string pub="04"+Hex(blob).Substring(16);
                using(var signer=new ECDsaCng(key)){
                    signer.HashAlgorithm=CngAlgorithm.Sha256;
                    string msg="aurora-pilot-v1|"+nonce+"|"+machine+"|"+pub+"|"+Hash(code);
                    string sig=Hex(signer.SignData(Encoding.ASCII.GetBytes(msg)));
                    Console.WriteLine(Post("verify",new {nonce=nonce,machine=machine,@public=pub,code=code,signature=sig}));
                }
            }
            return 0;
        }catch(WebException e){
            var response=e.Response as HttpWebResponse;
            if(response==null||response.StatusCode==HttpStatusCode.ServiceUnavailable)return 10;
            return response.StatusCode==HttpStatusCode.Forbidden?11:12;
        }catch(Exception){return 1;}
        }
    }
}
