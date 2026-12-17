# Runs inside Windows Sandbox at logon (see phitpup-preview.wsb). Sets up a
# clean stage: Thai Kedmanee next to US English, Edge without first-run pages,
# Notepad in a large Thai font, a plain desktop, PhitPup's tray icon on the
# taskbar. Then it waits for takes: the host drops a .job file in C:\raw\jobs
# (one line: "<scene> --lang th|en") only after the owner said yes to it.
$ErrorActionPreference = 'Continue'
$log = 'C:\raw\jobs\stage.log'
function Note($s) { "$(Get-Date -Format s) $s" | Out-File -Append -Encoding utf8 $log }
Note 'setup starts'

$list = New-WinUserLanguageList en-US
$list.Add('th-TH')
$list[1].InputMethodTips.Clear()
$list[1].InputMethodTips.Add('041E:0000041E')   # Thai Kedmanee
Set-WinUserLanguageList $list -Force

$edge = 'HKLM:\SOFTWARE\Policies\Microsoft\Edge'
New-Item $edge -Force | Out-Null
@{ HideFirstRunExperience = 1; NewTabPageContentEnabled = 0; NewTabPageQuickLinksEnabled = 0
   NewTabPageHideDefaultTopSites = 1; ShowRecommendationsEnabled = 0; PersonalizationReportingEnabled = 0
   BrowserSignin = 0; HubsSidebarEnabled = 0; EdgeCollectionsEnabled = 0; AutofillAddressEnabled = 0
   SearchSuggestEnabled = 0; ShowMicrosoftRewards = 0; DefaultBrowserSettingEnabled = 0 }.GetEnumerator() |
    ForEach-Object { Set-ItemProperty $edge $_.Key $_.Value -Type DWord }

$np = 'HKCU:\Software\Microsoft\Notepad'
New-Item $np -Force | Out-Null
Set-ItemProperty $np iPointSize 260 -Type DWord        # 26 pt
Set-ItemProperty $np lfFaceName 'Leelawadee UI'
Set-ItemProperty $np StatusBar 0 -Type DWord

Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' HideIcons 1 -Type DWord
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' TaskbarDa 0 -Type DWord
Set-ItemProperty 'HKCU:\Control Panel\Desktop' Wallpaper ''
Set-ItemProperty 'HKCU:\Control Panel\Colors' Background '238 232 222'
$push = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\PushNotifications'
New-Item $push -Force | Out-Null
Set-ItemProperty $push ToastEnabled 0 -Type DWord
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' ShowTaskViewButton 0 -Type DWord
$search = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Search'
New-Item $search -Force | Out-Null
Set-ItemProperty $search SearchboxTaskbarMode 0 -Type DWord
# The registry alone leaves the Sandbox's photo wallpaper: set a plain colour now.
Add-Type @"
using System.Runtime.InteropServices;
public static class Desk {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfo(int a, int b, string c, int d);
    [DllImport("user32.dll")] public static extern bool SetSysColors(int n, int[] e, int[] c);
}
"@
[Desk]::SetSysColors(1, @(1), @(0x00DEE8EE)) | Out-Null           # COLOR_DESKTOP, BGR of 238 232 222
[Desk]::SystemParametersInfo(20, 0, '', 3) | Out-Null              # SPI_SETDESKWALLPAPER: none, save + tell
Stop-Process -Name explorer -Force                     # picks the settings up; Windows starts it again
Start-Sleep 4

# Start PhitPup once so Windows knows its tray icon, then keep it on the taskbar.
$warm = 'C:\raw\jobs\warm-home'
New-Item -ItemType Directory -Force $warm | Out-Null
$env:PHITPUP_HOME = $warm
$p = Start-Process C:\stage\bin\phitpup.exe -PassThru
Start-Sleep 6
Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' -ErrorAction SilentlyContinue | ForEach-Object {
    if ((Get-ItemProperty $_.PSPath).ExecutablePath -like '*phitpup.exe') {
        Set-ItemProperty $_.PSPath IsPromoted 1 -Type DWord
        Note "tray icon promoted: $($_.PSChildName)"
    }
}
Stop-Process -Id $p.Id -Force
Remove-Item Env:PHITPUP_HOME
Note 'stage ready'
'ready' | Set-Content C:\raw\jobs\stage-ready.txt

while ($true) {
    foreach ($job in Get-ChildItem C:\raw\jobs\*.job) {
        $line = (Get-Content $job.FullName -Raw).Trim()
        Remove-Item $job.FullName
        Note "take: $line"
        $args = "demo take $line --exe C:\stage\bin\phitpup.exe --out C:\raw --ffmpeg C:\stage\bin\ffmpeg.exe --pages C:\pages --grab gdigrab"
        # No -Wait: it waits for every child too, and a window left open would hang the loop.
        $r = Start-Process C:\stage\bin\xtask.exe -ArgumentList $args -WindowStyle Hidden -PassThru `
            -RedirectStandardOutput "C:\raw\jobs\$($job.BaseName).out" -RedirectStandardError "C:\raw\jobs\$($job.BaseName).err"
        $null = $r.Handle   # keeps ExitCode readable after the process ends
        $r.WaitForExit()
        Note "take done: $line exit $($r.ExitCode)"
        "exit $($r.ExitCode)" | Set-Content "C:\raw\jobs\$($job.BaseName).done"
    }
    Start-Sleep 1
}
