using System;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Collections.Generic;
using System.Reflection;
using System.Security.Cryptography;
using System.Globalization;
using System.Diagnostics;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Controls;
using System.Windows.Markup;
using Path=System.IO.Path;
using Microsoft.Win32;

[assembly: AssemblyTitle("TT+ Setup")]
[assembly: AssemblyProduct("TT+ Viewer")]
[assembly: AssemblyVersion("0.9.15.8")]
class Setup : Window {
 const string TitleText="TT+", Site="https://ttplus.download/", App="TTPlus.EA";
 const string Reg=@"Software\Microsoft\Windows\CurrentVersion\Uninstall\TTPlus.EA", Cap=@"Software\TTPlus.EA\Capabilities", Prog=@"Software\Classes\TTPlus.EA.URL", Apps=@"Software\RegisteredApplications", Run=@"Software\Microsoft\Windows\CurrentVersion\Run";
 static string Folder(Environment.SpecialFolder id){return Environment.GetFolderPath(id);}
 static readonly string DefaultRoot=Path.Combine(Folder(Environment.SpecialFolder.LocalApplicationData),"Programs","TTPlus");
 static string Root=DefaultRoot;
 static string Viewer {get{return Path.Combine(Root,"TT+.exe");}}
 static string Maintenance {get{return Path.Combine(Root,"TTPlusSetup.exe");}}
 static string Self=Assembly.GetExecutingAssembly().Location;
 static string Link(bool desktop){return Path.Combine(Folder(desktop?Environment.SpecialFolder.DesktopDirectory:Environment.SpecialFolder.Programs),TitleText+".lnk");}
 static Stream Resource(string name){return Assembly.GetExecutingAssembly().GetManifestResourceStream(name);}
 static string Read(string name){using(var r=new StreamReader(Resource(name)))return r.ReadToEnd();}
 static string Hash(Stream s){using(var h=SHA256.Create())return BitConverter.ToString(h.ComputeHash(s)).Replace("-","");}
 static string Hash(string p){using(var s=File.OpenRead(p))return Hash(s);}
 static string[] Names {get{return Read("files").Trim().Split('\n').Select(x=>x.Trim()).ToArray();}}
 static void Check(bool ok){if(!ok)throw new InvalidDataException();}
 static void Safe(string path){
  for(var d=new DirectoryInfo(path);d!=null;d=d.Parent)
   if(Directory.Exists(d.FullName)||File.Exists(d.FullName))Check((File.GetAttributes(d.FullName)&FileAttributes.ReparsePoint)==0);
 }
 static void Extract(string dest, Action<int> progress){
  using(var s=Resource("bundle")){
   Check(Hash(s)==Build.Digest);s.Position=0;
   using(var zip=new ZipArchive(s,ZipArchiveMode.Read)){
    var allowed=new HashSet<string>(Names,StringComparer.OrdinalIgnoreCase);
    foreach(var item in zip.Entries){
     Check(allowed.Remove(item.FullName));
     string path=Path.GetFullPath(Path.Combine(dest,item.FullName));
     Check(path.StartsWith(dest+@"\",StringComparison.OrdinalIgnoreCase));
     Directory.CreateDirectory(Path.GetDirectoryName(path));
     using(var from=item.Open())using(var to=File.Open(path,FileMode.CreateNew,FileAccess.Write))from.CopyTo(to);
     progress(10+75*(zip.Entries.Count-allowed.Count)/zip.Entries.Count);
    }
    Check(allowed.Count==0);
   }
  }
 }
 static bool testing;
 static bool Owned {get{if(testing)return File.Exists(Viewer);return String.Equals(Get(Reg,"InstallLocation"),Root,StringComparison.OrdinalIgnoreCase);}}
 static string Get(string path,string key){return Registry.GetValue(@"HKEY_CURRENT_USER\"+path,key,null) as string;}
 static void Set(string path,string key,string v){using(var k=Registry.CurrentUser.CreateSubKey(path))k.SetValue(key,v);}
 static void Clear(string path,string name,string expected){
  if(Get(path,name)==expected)using(var k=Registry.CurrentUser.OpenSubKey(path,true))k.DeleteValue(name,false);
 }
 static string Cmd {get{return "\""+Viewer+"\"";}}
 static void Shortcut(bool desktop,bool enable){
  string path=Link(desktop);
  if(!enable&&!File.Exists(path))return;
  dynamic shell=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
  dynamic link=shell.CreateShortcut(path);
  if(File.Exists(path)&&!String.Equals((string)link.TargetPath,Viewer,StringComparison.OrdinalIgnoreCase))return;
  if(enable){link.TargetPath=Viewer;link.WorkingDirectory=Root;link.IconLocation=Viewer+",0";link.Save();}
  else File.Delete(path);
 }
 static void Register(bool links,bool desktop,bool menu,bool startup){
  Set(Reg,"DisplayName",TitleText);Set(Reg,"DisplayVersion",Build.Version);Set(Reg,"Publisher","TT+ Viewer contributors");
  Set(Reg,"URLInfoAbout",Site);Set(Reg,"DisplayIcon",Viewer);Set(Reg,"InstallLocation",Root);
  Set(Reg,"UninstallString","\""+Maintenance+"\" /remove");Set(Reg,"ModifyPath","\""+Maintenance+"\"");
  if(startup)Set(Run,App,Cmd);else Clear(Run,App,Cmd);
  Shortcut(true,desktop);Shortcut(false,menu);
  if(links)RegisterLinks();
 }
 static void RegisterLinks(){
   Set(Prog,"","TT+ Viewer URL");Set(Prog,"URL Protocol","");Set(Prog+@"\DefaultIcon","",Viewer+",0");
   Set(Prog+@"\shell\open\command","",Cmd+" -url \"%1\"");
   Set(Cap,"ApplicationName",TitleText);Set(Cap,"ApplicationDescription","TT+ Viewer");
   foreach(var scheme in new[]{"secondlife","hop","x-grid-location-info"})Set(Cap+@"\URLAssociations",scheme,"TTPlus.EA.URL");
   Set(Apps,App,Cap);
 }
 static bool Same {get{return String.Equals(Self,Maintenance,StringComparison.OrdinalIgnoreCase);}}
 // TTPlusUpdates.Run leaves empty coordination files after the viewer exits.
 // Preserve them and require exclusive access before treating the folder as empty.
 static bool AvailableFolder(string folder){
  if(!Directory.Exists(folder))return true;
  foreach(var entry in Directory.EnumerateFileSystemEntries(folder)){
   var name=Path.GetFileName(entry);
   if(name!=".tt-check.lock"&&name!=".tt-install.lock")return false;
   if((File.GetAttributes(entry)&(FileAttributes.Directory|FileAttributes.ReparsePoint))!=0)return false;
   try{
    using(var file=File.Open(entry,FileMode.Open,FileAccess.Read,FileShare.None))
     if(file.Length!=0)return false;
   }catch(IOException){return false;}
  }
  return true;
 }
 static void Preflight(bool remove){
  Safe(Root);
  Check(Owned||AvailableFolder(Root));
  if(remove)Check(Owned);
  foreach(string f in Names.Concat(new[]{"TTPlusSetup.exe","TTPlusHistory.txt","TTPlusManualUpdates.txt"})){
   var path=Path.Combine(Root,f);Safe(path);
   if(File.Exists(path))using(File.Open(path,FileMode.Open,FileAccess.Read,FileShare.None)){}
  }
  if(!remove){
   var manifest=Path.Combine(Root,"TTPlusInstalled.json");
   if(File.Exists(manifest)){
    var json=new System.Web.Script.Serialization.JavaScriptSerializer();
    var body=json.Deserialize<Dictionary<string,object>>(File.ReadAllText(manifest))["body"].ToString();
    var info=json.Deserialize<Dictionary<string,object>>(body);
    Check(((string)info["channel"]=="stable" || (string)info["channel"]=="ea") && Convert.ToInt32(info["sequence"])<=Build.Sequence);
   }
   Check(new DriveInfo(Path.GetPathRoot(Root)).AvailableFreeSpace>=Required);
  }
 }
 static void Remove(){
  Preflight(true);
  if(!testing){Shortcut(true,false);Shortcut(false,false);Clear(Run,App,Cmd);
  Clear(Apps,App,Cap);
  if(Get(Prog+@"\shell\open\command","")==Cmd+" -url \"%1\""){
   Registry.CurrentUser.DeleteSubKeyTree(Prog,false);Registry.CurrentUser.DeleteSubKeyTree(Cap,false);
  }
  }
  foreach(var name in Names.Concat(new[]{"TTPlusSetup.exe","TTPlusHistory.txt","TTPlusManualUpdates.txt"}))File.Delete(Path.Combine(Root,name));
  foreach(var d in Names.Select(x=>Path.GetDirectoryName(Path.Combine(Root,x))).Distinct().OrderByDescending(x=>x.Length))
   for(var p=new DirectoryInfo(d);p!=null&&p.FullName.Length>=Root.Length;p=p.Parent){
    if(Directory.Exists(p.FullName)&&!Directory.EnumerateFileSystemEntries(p.FullName).Any())Directory.Delete(p.FullName);
   }
  if(!testing)Registry.CurrentUser.DeleteSubKeyTree(Reg,false);
 }
 static void Seed(string stage,bool import,bool automatic){
  File.WriteAllText(Path.Combine(stage,"TTPlusHistory.txt"),import?"1":"0");
  if(automatic)File.Delete(Path.Combine(stage,"TTPlusManualUpdates.txt"));else File.WriteAllText(Path.Combine(stage,"TTPlusManualUpdates.txt"),"manual");
 }
 static void Install(bool import,bool automatic,Action<int> progress){
  Preflight(false);
  string stage=Root+"-"+Guid.NewGuid().ToString("N"),backup=stage+".old";
  Directory.CreateDirectory(stage);
  var changes=new Stack<string>();
  try{
   Extract(stage,progress);Seed(stage,import,automatic);
   File.Copy(Self,Path.Combine(stage,"TTPlusSetup.exe"));
   Directory.CreateDirectory(Root);Directory.CreateDirectory(backup);
   foreach(string f in Names.Concat(new[]{"TTPlusSetup.exe","TTPlusHistory.txt","TTPlusManualUpdates.txt"})){
    string target=Path.Combine(Root,f),src=Path.Combine(stage,f),old=Path.Combine(backup,f);
    Safe(target);Directory.CreateDirectory(Path.GetDirectoryName(target));
    if(File.Exists(target)){Directory.CreateDirectory(Path.GetDirectoryName(old));File.Move(target,old);}
    changes.Push(f);
    if(File.Exists(src))File.Move(src,target);
   }
   progress(95);
  }catch{
   foreach(var f in changes){
    string target=Path.Combine(Root,f),old=Path.Combine(backup,f);
    File.Delete(target);if(File.Exists(old))File.Move(old,target);
   }
   throw;
  }finally{Directory.Delete(stage,true);}
  Directory.Delete(backup,true);
 }

 readonly StackPanel panel=new StackPanel();
 readonly string[][] dict=Read("languages").Trim().Split('\n').Select(l=>l.Trim().Split('|')).ToArray();
 string[] t;
 bool busy,remove;
 CheckBox history,auto,desktop,menu,startup;
 static Brush ColorOf(string c){return new SolidColorBrush((Color)ColorConverter.ConvertFromString(c));}
 TextBlock Text(string value,double size,string color="#F1FAFF"){
  var b=new TextBlock{Text=value,FontSize=size,Foreground=ColorOf(color),TextWrapping=TextWrapping.Wrap,Margin=new Thickness(0,5,0,6),FontWeight=size>21?FontWeights.SemiBold:FontWeights.Normal};
  panel.Children.Add(b);return b;
 }
 Button Btn(string label,Action click,bool primary=false,Panel parent=null){
  var b=new Button{Content=new TextBlock{Text=label,TextWrapping=TextWrapping.Wrap,TextAlignment=TextAlignment.Center},Foreground=Brushes.White,FontSize=15,FontWeight=FontWeights.SemiBold,Padding=new Thickness(14,9,14,9),MinHeight=41,Cursor=System.Windows.Input.Cursors.Hand,Margin=new Thickness(0,6,6,2),BorderBrush=ColorOf(primary?"#67DFFF":"#6683CDFF"),Background=new LinearGradientBrush(((SolidColorBrush)ColorOf(primary?"#079DE9":"#99305B78")).Color,((SolidColorBrush)ColorOf(primary?"#0056AA":"#81305671")).Color,90)};
  b.Template=(ControlTemplate)XamlReader.Parse("<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' TargetType='Button'><Border Name='edge' CornerRadius='22' BorderThickness='1' BorderBrush='{TemplateBinding BorderBrush}' Background='{TemplateBinding Background}' Padding='{TemplateBinding Padding}'><ContentPresenter HorizontalAlignment='Center' VerticalAlignment='Center'/></Border><ControlTemplate.Triggers><Trigger Property='IsMouseOver' Value='True'><Setter TargetName='edge' Property='BorderBrush' Value='Cyan'/></Trigger><Trigger Property='IsKeyboardFocused' Value='True'><Setter TargetName='edge' Property='BorderBrush' Value='White'/></Trigger><Trigger Property='IsPressed' Value='True'><Setter TargetName='edge' Property='Opacity' Value='.75'/></Trigger></ControlTemplate.Triggers></ControlTemplate>");
  b.Click+=(s,e)=>click();(parent??panel).Children.Add(b);return b;
 }
 CheckBox Option(string label,bool value){
  var c=new CheckBox{IsChecked=value,Foreground=Brushes.White,FontSize=15,Margin=new Thickness(0,6,0,6),Content=new TextBlock{Text=label,TextWrapping=TextWrapping.Wrap,MaxWidth=370}};
  panel.Children.Add(c);return c;
 }
 static ImageSource Img(string name){
  var b=new BitmapImage();b.BeginInit();b.CacheOption=BitmapCacheOption.OnLoad;b.StreamSource=Resource(name);b.EndInit();b.Freeze();return b;
 }
 static void Open(string uri){try{Process.Start(new ProcessStartInfo(uri){UseShellExecute=true});}catch{MessageBox.Show(uri);}}
 WrapPanel Row(){var r=new WrapPanel();panel.Children.Add(r);return r;}
 readonly ScrollViewer scroll=new ScrollViewer{VerticalScrollBarVisibility=ScrollBarVisibility.Auto,HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled};
 void Page(string title){panel.Children.Clear();scroll.ScrollToTop();Text(title,27);}
 Setup(bool uninstall){
  Title="TT+ Setup";Icon=Img("logo");FontFamily=new FontFamily("Segoe UI");WindowStartupLocation=WindowStartupLocation.CenterScreen;ResizeMode=ResizeMode.CanMinimize;
  Width=Math.Min(1060,SystemParameters.WorkArea.Width);Height=Math.Min(680,SystemParameters.WorkArea.Height);
  Background=ColorOf("#041427");
  var bg=new ImageBrush(Img("hero")){Stretch=Stretch.UniformToFill,AlignmentX=AlignmentX.Right};
  var grid=new Grid{Background=bg};Content=grid;
  var glass=new Border{BorderBrush=ColorOf("#8891D7FF"),BorderThickness=new Thickness(1),CornerRadius=new CornerRadius(27),Background=new LinearGradientBrush(Color.FromArgb(229,17,50,78),Color.FromArgb(231,3,18,37),65),Margin=new Thickness(28,28,28,58),Padding=new Thickness(30,18,22,18),Width=Math.Min(500,Width-80),HorizontalAlignment=HorizontalAlignment.Left};
  var blur=new System.Windows.Shapes.Rectangle{RadiusX=27,RadiusY=27,Fill=bg.Clone(),Effect=new System.Windows.Media.Effects.BlurEffect{Radius=30},Margin=glass.Margin,Width=glass.Width,HorizontalAlignment=HorizontalAlignment.Left,Opacity=.48};
  ((ImageBrush)blur.Fill).AlignmentX=AlignmentX.Left;
  grid.Children.Add(blur);grid.Children.Add(glass);glass.Child=scroll;scroll.Content=panel;panel.VerticalAlignment=VerticalAlignment.Center;
  var footer=new Grid{Height=48,Background=ColorOf("#DD051625"),VerticalAlignment=VerticalAlignment.Bottom};
  grid.Children.Add(footer);
  footer.Children.Add(new TextBlock{Text="TT+    ·    "+Build.Version,Foreground=Brushes.White,VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(32,0,0,0)});
  if(!uninstall){
   var links=new StackPanel{Orientation=Orientation.Horizontal,HorizontalAlignment=HorizontalAlignment.Right,VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(0,0,24,0)};
   footer.Children.Add(links);
   // Tabler Icons, MIT (see viewer NOTICE.md).
   IconLink(links,"ttplus.download",Site,"M21.165 16a10 10 0 0 1 -8.434 5.973a1 1 0 0 0 .617 -.444a18 18 0 0 0 2.28 -5.528z M8.372 16a18 18 0 0 0 2.28 5.53a1 1 0 0 0 .616 .443a10 10 0 0 1 -8.433 -5.973z M13.57 16a16 16 0 0 1 -1.57 3.884a16 16 0 0 1 -1.57 -3.884 M8.034 10a18 18 0 0 0 0 4h-5.832a10 10 0 0 1 -.002 -4z M13.952 10a16 16 0 0 1 0 4h-3.904a16 16 0 0 1 0 -4z M21.8 10a10.05 10.05 0 0 1 -.002 4h-5.832c.149 -1.329 .149 -2.67 0 -4z M11.267 2.027a1 1 0 0 0 -.615 .444a18 18 0 0 0 -2.28 5.529h-5.54a10.01 10.01 0 0 1 8.334 -5.967z M12 4.116a16 16 0 0 1 1.57 3.885h-3.14c.34 -1.317 .85 -2.6 1.53 -3.817z M12.733 2.026a10.01 10.01 0 0 1 8.435 5.974h-5.54a18 18 0 0 0 -2.28 -5.53a1 1 0 0 0 -.517 -.414z");
   IconLink(links,"Discord","https://discord.gg/7rYRssv2Xj","M14.983 3l.123 .006c2.014 .214 3.527 .672 4.966 1.673a1 1 0 0 1 .371 .488c1.876 5.315 2.373 9.987 1.451 12.28c-1.003 2.005 -2.606 3.553 -4.394 3.553c-.732 0 -1.693 -.968 -2.328 -2.045a21.512 21.512 0 0 0 2.103 -.493a1 1 0 1 0 -.55 -1.924c-3.32 .95 -6.13 .95 -9.45 0a1 1 0 0 0 -.55 1.924c.717 .204 1.416 .37 2.103 .494c-.635 1.075 -1.596 2.044 -2.328 2.044c-1.788 0 -3.391 -1.548 -4.428 -3.629c-.888 -2.217 -.39 -6.89 1.485 -12.204a1 1 0 0 1 .371 -.488c1.439 -1.001 2.952 -1.459 4.966 -1.673a1 1 0 0 1 .935 .435l.063 .107l.651 1.285l.137 -.016a12.97 12.97 0 0 1 2.643 0l.134 .016l.65 -1.284a1 1 0 0 1 .754 -.54l.122 -.009zm-5.983 7a2 2 0 0 0 -1.977 1.697l-.018 .154l-.005 .149l.005 .15a2 2 0 1 0 1.995 -2.15zm6 0a2 2 0 0 0 -1.977 1.697l-.018 .154l-.005 .149l.005 .15a2 2 0 1 0 1.995 -2.15z");
   IconLink(links,"GitHub","https://github.com/TTPlus-Viewer","M5.315 2.1c.791 -.113 1.9 .145 3.333 .966l.272 .161l.16 .1l.397 -.083a13.3 13.3 0 0 1 4.59 -.08l.456 .08l.396 .083l.161 -.1c1.385 -.84 2.487 -1.17 3.322 -1.148l.164 .008l.147 .017l.076 .014l.05 .011l.144 .047a1 1 0 0 1 .53 .514a5.2 5.2 0 0 1 .397 2.91l-.047 .267l-.046 .196l.123 .163c.574 .795 .93 1.728 1.03 2.707l.023 .295l.007 .272c0 3.855 -1.659 5.883 -4.644 6.68l-.245 .061l-.132 .029l.014 .161l.008 .157l.004 .365l-.002 .213l-.003 3.834a1 1 0 0 1 -.883 .993l-.117 .007h-6a1 1 0 0 1 -.993 -.883l-.007 -.117v-.734c-1.818 .26 -3.03 -.424 -4.11 -1.878l-.535 -.766c-.28 -.396 -.455 -.579 -.589 -.644l-.048 -.019a1 1 0 0 1 .564 -1.918c.642 .188 1.074 .568 1.57 1.239l.538 .769c.76 1.079 1.36 1.459 2.609 1.191l.001 -.678l-.018 -.168a5.03 5.03 0 0 1 -.021 -.824l.017 -.185l.019 -.12l-.108 -.024c-2.976 -.71 -4.703 -2.573 -4.875 -6.139l-.01 -.31l-.004 -.292a5.6 5.6 0 0 1 .908 -3.051l.152 -.222l.122 -.163l-.045 -.196a5.2 5.2 0 0 1 .145 -2.642l.1 -.282l.106 -.253a1 1 0 0 1 .529 -.514l.144 -.047l.154 -.03z");
  }
  Closing+=(s,e)=>e.Cancel=busy;
  string lang=CultureInfo.CurrentUICulture.Name;
  t=dict.FirstOrDefault(x=>x[0]==lang)??dict.FirstOrDefault(x=>x[0].Split('-')[0]==lang.Split('-')[0])??dict[0];
  if(lang=="zh-TW"||lang=="zh-HK")t=dict.First(x=>x[0]=="zh-Hant");
  if(uninstall)ConfirmRemove();else Welcome();
 }
 void IconLink(Panel parent,string label,string url,string data){
  var b=Btn(label,()=>Open(url),false,parent);
  b.MinHeight=0;b.Width=b.Height=34;b.Margin=new Thickness(8,0,0,0);b.Padding=new Thickness(0);
  b.ToolTip=label;
  System.Windows.Automation.AutomationProperties.SetName(b,label);
  b.Content=new System.Windows.Shapes.Path{Data=Geometry.Parse(data),Stretch=Stretch.Uniform,Fill=Brushes.White,Width=18,Height=18};

 }
 void Welcome(){
  Page("");panel.Children.Clear();
  panel.Children.Add(new Image{Source=Icon,Height=96,Margin=new Thickness(0,10,0,12)});
  Text(t[2],30).TextAlignment=TextAlignment.Center;Text("Different languages. Real connections.",18,"#50F0FF").TextAlignment=TextAlignment.Center;
  Text(t[3],15).Margin=new Thickness(0,22,0,6);
  var combo=new ComboBox{ItemsSource=dict.Select(x=>x[1]),SelectedItem=t[1],Padding=new Thickness(12,9,12,9),FontSize=16,Margin=new Thickness(0,0,6,12)};
  combo.SelectionChanged+=(s,e)=>{if(combo.SelectedIndex>=0){t=dict[combo.SelectedIndex];Welcome();}};panel.Children.Add(combo);
  Btn(Owned?t[15]:t[4]+"   →",Legal,true);
  if(Owned)Btn(t[16],ConfirmRemove);
  Btn(t[5],Close);
 }
 void Legal(){
  Page(t[6]);Text("TT+ Viewer   ·   GNU GPL v3\n"+t[23],16);Text(t[7],15,"#CBEBFF");
  var r=Row();Btn("GPLv3",()=>{Page("GPLv3");Btn("← "+t[9],Legal);Text(Read("license"),13);Btn("← "+t[9],Legal);},false,r);
  Btn(t[28],()=>Open(Site+(t[0]=="en"?"":t[0]+"/")+"privacy/"),false,r);
  var privacy=Option(t[26],false);var license=Option(t[27],false);
  var next=Btn(t[31]+"   →",LocationPage,true);
  next.IsEnabled=false;next.Opacity=.45;
  RoutedEventHandler sync=(o,e)=>{next.IsEnabled=privacy.IsChecked==true&&license.IsChecked==true;next.Opacity=next.IsEnabled?1:.45;};
  privacy.Click+=sync;license.Click+=sync;Btn("← "+t[9],Welcome);
 }
 const long Required=1100000000L;
 static string Destination(string path){
  path=path.Trim().Replace('/','\\').TrimEnd('\\');
  Check(path.Length>3&&path.Length<=180&&path[1]==':'&&path[2]=='\\'&&Char.IsLetter(path[0]));
  foreach(var part in path.Substring(3).Split('\\')){
   Check(part.Length>0&&part.Trim()==part&&!part.EndsWith(".")&&part.IndexOfAny(Path.GetInvalidFileNameChars())<0);
   Check(!System.Text.RegularExpressions.Regex.IsMatch(part,@"^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(\.|$)",System.Text.RegularExpressions.RegexOptions.IgnoreCase));
  }
  path=Path.GetFullPath(path);
  Safe(path);
  Check(!File.Exists(path));
  var drive=new DriveInfo(Path.GetPathRoot(path));
  Check(drive.IsReady&&(drive.DriveType==DriveType.Fixed||drive.DriveType==DriveType.Removable));
  return path;
 }
 static void RestoreFolder(string path){
  if(!String.IsNullOrEmpty(path))Root=Destination(path);
 }
 sealed class DialogOwner:System.Windows.Forms.IWin32Window{
  public IntPtr Handle{get;private set;}
  public DialogOwner(Window w){Handle=new System.Windows.Interop.WindowInteropHelper(w).Handle;}
 }
 void LocationPage(){
  Page(t[31]);
  bool locked=Owned;
  var box=new TextBox{Text=Root,IsReadOnly=locked,Background=ColorOf("#102F49"),Foreground=Brushes.White,CaretBrush=Brushes.White,BorderBrush=ColorOf("#6683CDFF"),FontSize=15,Padding=new Thickness(9),Margin=new Thickness(0,8,6,6),HorizontalScrollBarVisibility=ScrollBarVisibility.Auto};
  System.Windows.Automation.AutomationProperties.SetName(box,t[31]);
  panel.Children.Add(box);
  if(locked)Text(t[36],15);
  else{
   var actions=Row();
   Btn(t[32],()=>{
    using(var dialog=new System.Windows.Forms.FolderBrowserDialog{Description=t[31],ShowNewFolderButton=true}){
     if(Directory.Exists(box.Text))dialog.SelectedPath=box.Text;
     if(dialog.ShowDialog(new DialogOwner(this))==System.Windows.Forms.DialogResult.OK){
      string chosen=dialog.SelectedPath;
      box.Text=chosen.Length==3?Path.Combine(chosen,"TTPlus"):chosen;
     }
    }
   },false,actions);
   Btn(t[37],()=>box.Text=DefaultRoot,false,actions);
  }
  var space=Text("",15,"#CBEBFF");
  var note=Text("",14,"#BAE5FF");
  Button next=null;next=Btn(t[8]+"   →",()=>{try{
    var location=Destination(box.Text);
    if(!locked){
     Check(AvailableFolder(location));
     // Test the same parent used for the sibling staging directory.
     var parent=Directory.GetParent(location);
     while(!parent.Exists)parent=parent.Parent;
     using(new FileStream(Path.Combine(parent.FullName,"TTPlus-"+Guid.NewGuid().ToString("N")+".tmp"),FileMode.CreateNew,FileAccess.Write,FileShare.None,1,FileOptions.DeleteOnClose)){}
    }
    Root=location;
   }catch{note.Text=t[39];next.IsEnabled=false;return;}
   Options();},true);
  Btn("← "+t[9],Legal);
  Action refresh=()=>{
   next.IsEnabled=false;space.Text="";note.Foreground=ColorOf("#FFCB97");note.Text=t[40];box.ToolTip=box.Text;
   try{
    string path=Destination(box.Text);
    long free=new DriveInfo(Path.GetPathRoot(path)).AvailableFreeSpace;
    space.Text=t[33]+"  "+(Required/1e9).ToString("N2")+" GB    ·    "+t[34]+"  "+(free/1e9).ToString("N2")+" GB";
    if(!locked&&!AvailableFolder(path))return;
    note.Text=free<Required?t[38]:(locked?"":t[35]);
    next.IsEnabled=free>=Required;if(next.IsEnabled)note.Foreground=ColorOf("#BAE5FF");
   }catch(IOException){}catch(UnauthorizedAccessException){}catch(ArgumentException){}catch(NotSupportedException){}catch(InvalidDataException){}
  };
  next.IsEnabledChanged+=(s,e)=>next.Opacity=next.IsEnabled?1:.42;box.TextChanged+=(s,e)=>refresh();refresh();
 }

 void Options(){
  Page(t[8]);Text(Root,14,"#BAE5FF");desktop=Option(t[29],!Owned||File.Exists(Link(true)));menu=Option(t[30],!Owned||File.Exists(Link(false)));
  startup=Option(t[10],Get(Run,App)==Cmd);auto=Option(t[11],!File.Exists(Path.Combine(Root,"TTPlusManualUpdates.txt")));
  history=Option(t[12],Owned&&File.Exists(Path.Combine(Root,"TTPlusHistory.txt"))&&File.ReadAllText(Path.Combine(Root,"TTPlusHistory.txt")).Trim()=="1");
  Text(t[13],14,"#BAE5FF");
  Btn(Owned?t[15]:t[14],()=>RunSetup(false),true);Btn("← "+t[9],LocationPage);
 }
 void ConfirmRemove(){Page(t[16]);Text(Root,14,"#BAE5FF");Text(t[17],16);Btn(t[16],()=>RunSetup(true));Btn(t[5],Close,true);}
 async void RunSetup(bool uninstall){
  if(busy)return;busy=true;remove=uninstall;
  try{
   if(!remove){
    int os;
    if(!int.TryParse((string)Registry.GetValue(@"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion","CurrentBuildNumber","0"),out os)||os<10240)throw new NotSupportedException("Windows 10 / 11 x64");
    if(!File.Exists(Path.Combine(Environment.SystemDirectory,"vulkan-1.dll")))throw new NotSupportedException("Vulkan · vulkan-1.dll · GPU driver");
   }
   bool import=!remove&&history.IsChecked==true,automatic=!remove&&auto.IsChecked==true;
   Page(remove?t[16]:t[14]);
   var bar=new ProgressBar{Maximum=100,Height=9,Foreground=ColorOf("#47E5EF"),Background=ColorOf("#184262"),BorderThickness=new Thickness(0),Margin=new Thickness(0,20,0,18)};
   panel.Children.Add(bar);var detail=Text("0%",16);
   await Task.Run(()=>{if(remove)Remove();else Install(import,automatic,n=>Dispatcher.Invoke(()=>{bar.Value=n;detail.Text=n+"%   ·   "+"TT+ Viewer";}));});
   if(!remove)Register(false,desktop.IsChecked==true,menu.IsChecked==true,startup.IsChecked==true);
   Page("✓   "+t[18]);
   if(!remove){
    Text(t[19],16);
    Btn(t[20],()=>{try{RegisterLinks();Open("ms-settings:defaultapps");}catch(Exception e){MessageBox.Show(e.Message);}});
    Btn(t[21],()=>{Open(Viewer);Close();},true);

   }
   Btn(t[22],Close);
  }catch(Exception e){Page(t[24]);Text(t[25],15);Text(e.GetType().Name+" · "+e.Message,13);Btn(t[22],Close);}
  finally{busy=false;}
 }

 [STAThread] static int Main(string[] args){
  try{
   if(args.Length==1&&args[0]=="/test"){
    string tmp=Path.Combine(Path.GetTempPath(),Guid.NewGuid().ToString("N"));
    Directory.CreateDirectory(tmp);
    try{
     testing=true;RestoreFolder(Path.Combine(tmp,"TT Plus 日本語"));Check(Root.EndsWith("TT Plus 日本語"));
     Install(false,false,n=>{});Check(Owned);var installed=Root;Root=DefaultRoot;RestoreFolder(installed);Check(Owned);var repair=new Setup(false);repair.LocationPage();Check(repair.panel.Children.OfType<TextBox>().Single().IsReadOnly);repair.Close();
     string keep=Path.Combine(Root,"keep.txt");File.WriteAllText(keep,"keep");
     Install(true,true,n=>{});Check(File.ReadAllText(keep)=="keep");Remove();Check(!Owned&&File.Exists(keep));Root=Path.Combine(tmp,"empty");
     Directory.CreateDirectory(Root);
     var ticket=Path.Combine(Root,".tt-check.lock");
     File.WriteAllBytes(ticket,new byte[0]);Check(AvailableFolder(Root));
     using(File.Open(ticket,FileMode.Open,FileAccess.Write,FileShare.None))Check(!AvailableFolder(Root));
     Install(false,false,n=>{});Check(Owned);Remove();Check(File.Exists(ticket)&&AvailableFolder(Root));
     var second=Path.Combine(Root,".tt-install.lock");
     File.WriteAllText(second,"keep");Check(!AvailableFolder(Root));
     File.WriteAllBytes(second,new byte[0]);Check(AvailableFolder(Root));
     Seed(tmp,false,false);Check(File.ReadAllText(Path.Combine(tmp,"TTPlusHistory.txt"))=="0");
     Seed(tmp,true,true);Check(File.ReadAllText(Path.Combine(tmp,"TTPlusHistory.txt"))=="1"&&!File.Exists(Path.Combine(tmp,"TTPlusManualUpdates.txt")));
     var w=new Setup(false);Check(w.dict.Length==15);
     foreach(var row in w.dict){Check(row.Length==41&&row.All(v=>v.Length>0));w.t=row;w.Welcome();w.Legal();
      var boxes=w.panel.Children.OfType<CheckBox>().ToArray();var next=w.panel.Children.OfType<Button>().First();
      Check(boxes.Length==2&&!next.IsEnabled);
      foreach(var box in boxes){Check(box.IsChecked==false&&!next.IsEnabled);box.IsChecked=true;box.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));}
      Check(next.IsEnabled);w.LocationPage();var input=w.panel.Children.OfType<TextBox>().Single();
      var advance=w.panel.Children.OfType<Button>().First();
      Check(input.Text==Root&&!input.IsReadOnly&&advance.IsEnabled);
      input.Text=tmp;Check(!advance.IsEnabled);
      input.Text="relative";Check(!advance.IsEnabled);
      input.Text=Path.GetPathRoot(tmp);Check(!advance.IsEnabled);
      input.Text=Path.Combine(tmp,"TT Plus 日本語",new string('x',45));Check(advance.IsEnabled);
      input.Text=Root;advance.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));Check(w.panel.Children.OfType<CheckBox>().Count()==5);w.ConfirmRemove();}
     w.Close();
    }finally{Directory.Delete(tmp,true);}
    return 0;
   }
   if(Build.Preview)return 3;
   RestoreFolder(Get(Reg,"InstallLocation"));if(Same){
    string copy=Path.Combine(Path.GetTempPath(),"TTPlus-"+Guid.NewGuid().ToString("N")+".exe");
    File.Copy(Self,copy);Process.Start(copy,args.Contains("/remove")?"/remove":"");return 0;
   }
   using(var gate=new System.Threading.Mutex(false,@"Local\TTPlusSetupEA")){
    if(!gate.WaitOne(0))return 2;
    return new Application().Run(new Setup(args.Contains("/remove")));
   }
  }catch(Exception e){if(args.Contains("/test"))File.WriteAllText(Path.ChangeExtension(Self,"test-error"),e.ToString());else MessageBox.Show(e.Message,"TT+ Setup");return 1;}
 }
}
