# The guest desktop for the Store shots (T0184): run in the logged-on
# session (winvm launch). Screen 1920x1080, a wallpaper, light or dark
# Windows, and no desktop icons. Logs to C:\t\desk.log.
param([string]$Wallpaper = 'C:\Windows\Web\Wallpaper\Windows\img0.jpg',
      [int]$Dark = 0, [int]$W = 1920, [int]$H = 1080)
$ErrorActionPreference = 'Stop'
$log = @()
Add-Type @"
using System;
using System.Runtime.InteropServices;
[StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
public struct DEVMODE {
  [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
  public short dmSpecVersion; public short dmDriverVersion; public short dmSize; public short dmDriverExtra;
  public int dmFields; public int dmPositionX; public int dmPositionY; public int dmDisplayOrientation; public int dmDisplayFixedOutput;
  public short dmColor; public short dmDuplex; public short dmYResolution; public short dmTTOption; public short dmCollate;
  [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
  public short dmLogPixels; public int dmBitsPerPel; public int dmPelsWidth; public int dmPelsHeight;
  public int dmDisplayFlags; public int dmDisplayFrequency;
  public int dmICMMethod; public int dmICMIntent; public int dmMediaType; public int dmDitherType;
  public int dmReserved1; public int dmReserved2; public int dmPanningWidth; public int dmPanningHeight;
}
public static class Desk {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool EnumDisplaySettings(string dev, int mode, ref DEVMODE dm);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int ChangeDisplaySettings(ref DEVMODE dm, int flags);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfo(int action, int param, string vparam, int flags);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr h, int msg, IntPtr w, string l, int flags, int timeout, out IntPtr result);
}
"@
# The screen: the VGA boots at WINVM_SCREEN, but Windows keeps the base's
# 1280x800 desktop, scaled, until it is set here.
$dm = New-Object DEVMODE; $dm.dmSize = [Runtime.InteropServices.Marshal]::SizeOf($dm)
[void][Desk]::EnumDisplaySettings($null, -1, [ref]$dm)
$dm.dmPelsWidth = $W; $dm.dmPelsHeight = $H; $dm.dmFields = 0x80000 -bor 0x100000
$log += "screen ${W}x${H}: $([Desk]::ChangeDisplaySettings([ref]$dm, 1))"
# Light or dark Windows (taskbar, title bars).
$p = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
$light = [int](-not $Dark)
Set-ItemProperty $p AppsUseLightTheme $light -Type DWord
Set-ItemProperty $p SystemUsesLightTheme $light -Type DWord
# No Widgets button: without a network it shows a spinner. Windows may
# refuse the value (it is guarded on some builds): then the button stays.
try { Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' TaskbarDa 0 -Type DWord; $log += 'widgets off' }
catch { $log += "widgets: $($_.Exception.Message)" }
# No pointer in the shots: the screendump has Windows' software cursor
# in it. The arrow becomes a blank 32x32 cursor (every AND-mask bit set:
# transparent), written here, and SPI_SETCURSORS reloads the scheme.
$cur = [byte[]](0,0, 2,0, 1,0) +                                # ICONDIR: a cursor, 1 image
       [byte[]](32,32, 0,0, 0,0, 0,0) +                         # 32x32, hotspot (0,0)
       [BitConverter]::GetBytes([int]304) + [BitConverter]::GetBytes([int]22) +
       [BitConverter]::GetBytes([int]40) + [BitConverter]::GetBytes([int]32) +
       [BitConverter]::GetBytes([int]64) + [byte[]](1,0, 1,0) + (,[byte]0 * 24) +
       (,[byte]0 * 8) + (,[byte]0 * 128) + (,[byte]255 * 128)    # palette, XOR, AND
[IO.File]::WriteAllBytes('C:\t\blank.cur', [byte[]]$cur)
Set-ItemProperty 'HKCU:\Control Panel\Cursors' Arrow 'C:\t\blank.cur'
$log += "pointer hidden: $([Desk]::SystemParametersInfo(0x57, 0, [NullString]::Value, 3))"
# No desktop icons.
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' HideIcons 1 -Type DWord
# The wallpaper, filling the screen.
Set-ItemProperty 'HKCU:\Control Panel\Desktop' WallpaperStyle '10'
Set-ItemProperty 'HKCU:\Control Panel\Desktop' TileWallpaper '0'
$log += "wallpaper ${Wallpaper}: $([Desk]::SystemParametersInfo(0x14, 0, $Wallpaper, 3))"
# Tell the shell: the theme, then restart Explorer for the icons.
$r = [IntPtr]::Zero
[void][Desk]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [IntPtr]::Zero, 'ImmersiveColorSet', 2, 5000, [ref]$r)
Stop-Process -Name explorer -Force
Start-Sleep 4
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
$log += 'done'
$log | Set-Content -Path 'C:\t\desk.log'
