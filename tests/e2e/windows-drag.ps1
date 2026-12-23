# "İndirme tamamlandı" penceresinden Gezgin'e sürükleyerek taşıma testi (Windows, gerçek fare olayları).
# Kullanım: tests/e2e/windows-drag.ps1 -App target\debug\internet-download-center.exe -Work C:\idc-test
param([string]$App, [string]$Work = "$env:TEMP\idc-drag")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int hh, bool r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@
[void][W]::SetProcessDPIAware()
$A = [System.Windows.Automation.AutomationElement]
$T = [System.Windows.Automation.TreeScope]
function Cond($p, $v) { New-Object System.Windows.Automation.PropertyCondition($p, $v) }
function Shot($n) {
  $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  [System.Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $i.Save("$Work\$n.png")
}
function Wait-For($what, [scriptblock]$f, $sec = 60) {
  $end = (Get-Date).AddSeconds($sec)
  while ((Get-Date) -lt $end) { $r = & $f; if ($r) { return $r }; Start-Sleep -Milliseconds 400 }
  Shot 'hata'; throw "$what bulunamadı"
}
function Window($name) { $A::RootElement.FindFirst($T::Children, (Cond $A::NameProperty $name)) }
function Inside($w, $name) { $w.FindFirst($T::Descendants, (Cond $A::NameProperty $name)) }
function Center($e) { $r = $e.Current.BoundingRectangle; @([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)) }
function Down { [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero) }
function Up { [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }
# mouse_event ile göreli titreşim: yalnız SetCursorPos sürüklemeyi her zaman tetiklemez.
function MoveTo($x, $y) { [void][W]::SetCursorPos($x, $y); [W]::mouse_event(1, 1, 0, 0, [UIntPtr]::Zero); [W]::mouse_event(1, -1, 0, 0, [UIntPtr]::Zero) }
function Drag($a, $b) {
  MoveTo $a[0] $a[1]; Start-Sleep -Milliseconds 400; Down; Start-Sleep -Milliseconds 250
  1..40 | ForEach-Object { MoveTo ([int]($a[0] + ($b[0] - $a[0]) * $_ / 40)) ([int]($a[1] + ($b[1] - $a[1]) * $_ / 40)); Start-Sleep -Milliseconds 40 }
  Start-Sleep -Milliseconds 700; Shot '2-surukleme'; Up
}

$name = 'Türkçe dosya ğüş.zip'
$dl = "$Work\indirilen"; $to = "$Work\hedef"; $data = "$Work\veri"; $srv = "$Work\srv"
$dl, $to, $data, $srv | ForEach-Object { New-Item -ItemType Directory -Force $_ | Out-Null }
$bytes = New-Object byte[] 300000; (New-Object Random 7).NextBytes($bytes); [IO.File]::WriteAllBytes("$srv\$name", $bytes)
$json = @{ firstRunDone = $true; language = 'tr'; defaultSaveDir = $dl; general = @{ checkUpdates = $false }; media = @{ autoUpdateTools = $false }; downloads = @{ progressDialog = 'none'; showCompleteDialog = $true } } | ConvertTo-Json -Depth 5
[IO.File]::WriteAllText("$data\settings.json", $json)
$env:IDC_DATA_DIR = $data
$http = Start-Process python -ArgumentList '-m', 'http.server', '8799', '--bind', '127.0.0.1', '-d', $srv -PassThru -WindowStyle Hidden
Start-Process explorer.exe $to
$p = Start-Process $App -ArgumentList 'http://127.0.0.1:8799/T%C3%BCrk%C3%A7e%20dosya%20%C4%9F%C3%BC%C5%9F.zip' -PassThru -RedirectStandardError "$Work\app.log"
try {
  $info = Wait-For 'Dosya bilgisi penceresi' { Window 'İndirme Dosya Bilgisi' }
  $btn = Wait-For 'Başlat düğmesi' { Inside $info 'İndirmeye başla' }
  Start-Sleep 1; $c = Center $btn; MoveTo $c[0] $c[1]; Down; Start-Sleep -Milliseconds 80; Up
  $done = Wait-For 'İndirme tamamlandı penceresi' { Window 'İndirme tamamlandı' }
  $folder = Wait-For 'Gezgin penceresi' { $A::RootElement.FindAll($T::Children, (Cond $A::ClassNameProperty 'CabinetWClass')) | Select-Object -First 1 }
  [void][W]::MoveWindow([IntPtr]$folder.Current.NativeWindowHandle, 520, 60, 480, 560, $true)
  [void][W]::SetForegroundWindow([IntPtr]$folder.Current.NativeWindowHandle)
  [void][W]::MoveWindow([IntPtr]$done.Current.NativeWindowHandle, 10, 40, 496, 300, $true)
  $h = Wait-For 'Sürükleme simgesi' { $done.FindAll($T::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -like 'Dosyayı taşımak için*' } | Select-Object -First 1 }
  Start-Sleep 1; Shot '1-once'
  $r = $folder.Current.BoundingRectangle
  Drag (Center $h) @([int]($r.X + $r.Width * 0.7), [int]($r.Y + $r.Height * 0.7))
  [void](Wait-For 'Taşınan dosya' { Test-Path "$to\$name" } 15)
  Start-Sleep 2; Shot '3-sonra'
  if (Test-Path "$dl\*\$name") { throw 'dosya eski yerinde de duruyor (taşınmadı, kopyalandı)' }
  if (Test-Path "$dl\$name") { throw 'dosya eski yerinde de duruyor (taşınmadı, kopyalandı)' }
  if ((Get-FileHash "$to\$name").Hash -ne (Get-FileHash "$srv\$name").Hash) { throw 'içerik bozuk' }
  [void](Wait-For '"Dosya taşındı" yazısı' { Inside $done 'Dosya taşındı' } 10)
  $rec = Get-Content "$data\downloads.json" -Raw -Encoding UTF8 | ConvertFrom-Json
  "kayıttaki yer: $($rec[0].saveDir)"
  if ((Get-Item $rec[0].saveDir).FullName -ne (Get-Item $to).FullName) { throw 'kayıt yeni yeri göstermiyor' }
  'GEÇTİ: dosya Gezgin''e sürüklenerek taşındı'
} finally {
  Get-Content "$Work\app.log" -ErrorAction SilentlyContinue | Select-Object -Last 20
  Stop-Process -Id $p.Id, $http.Id -Force -ErrorAction SilentlyContinue
}
