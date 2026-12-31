# Installs a program on a real Windows desktop the way a person would: over a loose copy that was already in use, into
# Program Files. Then updates it the way the hourly task does, from a server on this machine, installs over it, and
# removes it. Checks that settings stay, that one copy is left and not two, and above all that Windows' own taskbar
# is back after removal. Needs an administrator, as installing does.
# Pictures of the screen go into the log as text: SHOT <name> <base64 png>.
# The same script tries the installer of each of our programs:
#   setup.ps1 <Name-Setup.exe> <Name.exe> -Name Dockt -Class Dockt -Taskbar
# -Class is the window the running program has. -Taskbar adds what only a program that puts Windows' taskbar away needs.
# -OwnStart: the program decides itself what starts with Windows, the installer has no box for it.
# -With is what follows the program's name in the value that starts it with Windows, such as "hidden".
# -Gone lists places in the registry that removal must leave empty. -Settings is the folder of the settings.
param([string]$Setup, [string]$Loose, [string]$Name = "Dockt", [string]$Class = $Name, [switch]$Taskbar, [switch]$OwnStart, [string[]]$Gone = @(), [string]$Exe = "$Name.exe", [string]$Settings = "$env:LOCALAPPDATA\$Name", [string]$With = "")
$ErrorActionPreference = "Continue"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int l, t, r, b; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
}
"@
[W]::SetProcessDPIAware() | Out-Null
$fails = 0
function Check($ok, $what) { if ($ok) { "ok      $what" } else { "FAILED  $what"; $script:fails++ } }
function Shot($name) {
  $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $b = New-Object Drawing.Bitmap $s.Width, $s.Height
  $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size)
  $m = New-Object IO.MemoryStream; $b.Save($m, [Drawing.Imaging.ImageFormat]::Png)
  "SHOT $name " + [Convert]::ToBase64String($m.ToArray())
}
function Tray { [W]::FindWindowW("Shell_TrayWnd", [NullString]::Value) }
function TrayShows { [W]::IsWindowVisible((Tray)) }
# What is only true of a program that puts the taskbar away counts as passed for the others.
function Away { (-not $Taskbar) -or (-not (TrayShows)) }
function Back { (-not $Taskbar) -or (TrayShows) }
function Bar { [W]::FindWindowW($Class, [NullString]::Value) }
function Asking { [W]::FindWindowW("KitSetup", [NullString]::Value) }
function Wait($test, $seconds = 8) { foreach ($n in 1..($seconds * 4)) { if (& $test) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function Enter { [W]::PostMessageW((Asking), 0x100, 0x0D, 0) | Out-Null }
# Not "Start-Process -Wait": that also waits for the program the installer opens.
function Run($file, $with) { $p = Start-Process $file $with -PassThru; $p.Handle | Out-Null; if (-not $p.WaitForExit(60000)) { $p.Kill(); return -1 }; $p.ExitCode }
function Value($key, $name) { (Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\$key" -ErrorAction SilentlyContinue).$name }

$Setup = (Resolve-Path $Setup).Path; $Loose = (Resolve-Path $Loose).Path
$proc = $Exe -replace "\.exe$", ""; $lower = $Name.ToLower()
$home_ = "$env:ProgramFiles\$Name"
$own = $Settings
$link = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\$Name.lnk"
$remover = "$home_\Uninstall.exe"
$starts = "`"$home_\$Exe`"" + $(if ($With) { " $With" } else { "" })
$listed = "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$Name"
function Listed($name) { (Get-ItemProperty $listed -ErrorAction SilentlyContinue).$name }
function Started { (Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -ErrorAction SilentlyContinue).$Name }
function Task { schtasks /query /tn "$Name update" 2>$null | Out-Null; $LASTEXITCODE -eq 0 }
function Early { schtasks /query /tn "$Name start" 2>$null | Out-Null; $LASTEXITCODE -eq 0 }
function Running { @(Get-Process $proc -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq "$home_\$Exe" }).Count }
"Windows " + [Environment]::OSVersion.Version
Check (Back) "the taskbar of Windows shows to begin with"
Check (-not (Test-Path $home_)) "the program is not installed on this PC yet"

# ---- someone who has used the loose file until now, from their Downloads, starting with Windows
$old = "$env:USERPROFILE\Downloads"; New-Item -ItemType Directory -Force $old, $own | Out-Null
Copy-Item $Loose "$old\$Exe"; "x" | Set-Content "$old\$Exe.old123"; "keep" | Set-Content "$old\holiday.txt"
"marked" | Set-Content "$own\mine.txt"
Set-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" $Name "`"$old\$Exe`""
Start-Process "$old\$Exe"
Check (Wait { (Bar) -ne 0 } 15) "the loose copy runs"
Check (Wait { Away } 15) "and has put the taskbar of Windows away"

# ---- the window, as a person meets it
Start-Process $Setup
Check (Wait { (Asking) -ne 0 }) "the installer opens"
Start-Sleep 1; Shot "setup asks"
# The mouse on the button and off it again, with pictures on the way: the button must change little by little.
$at = New-Object W+RECT; [W]::GetWindowRect((Asking), [ref]$at) | Out-Null
[W]::SetCursorPos($at.r - 100, $at.b - 50) | Out-Null; Start-Sleep -Milliseconds 60; Shot "setup mouse arriving"; Start-Sleep -Milliseconds 600; Shot "setup mouse on the button"
[W]::SetCursorPos(5, 5) | Out-Null; Start-Sleep -Milliseconds 600
Enter
Check (Wait { (Test-Path "$home_\$Exe") -and (Test-Path $remover) -and (Task) } 30) "$Exe and Uninstall.exe are in Program Files"
Check (Wait { -not (Test-Path "$old\$Exe") } 15) "the loose copy is gone: one program on the PC, not two"
Check (-not (Test-Path "$old\$Exe.old123")) "and what its updates left beside it"
Check (Test-Path "$old\holiday.txt") "nothing else in that folder is touched"
Check (Test-Path "$own\mine.txt") "the settings are as they were"
Start-Sleep 2; Shot "setup done"
Check (Wait { (Running) -ge 1 } 15) "the program ran before, so it runs again without being asked, from Program Files"
Enter   # the button, which would open it otherwise
Check (Wait { (Asking) -eq 0 }) "and the installer closes"
Check (Wait { Away } 15) "the taskbar of Windows is put away"
Check ((Get-Item $remover).Length -lt 1MB) "the uninstaller is small: $((Get-Item $remover).Length) bytes"
Check ((Listed "DisplayName") -eq $Name) "Settings > Apps lists it"
Check ((Listed "DisplayVersion") -match "^\d+\.\d+\.\d+") "with its version: $(Listed 'DisplayVersion')"
Check ((Listed "UninstallString") -eq "`"$remover`"") "and with the way to remove it"
if (-not $OwnStart) { Check ((Started) -eq $starts) "it starts with Windows, from Program Files now" }
Check (Test-Path $link) "the Start menu has it"
Check ((New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath -eq "$home_\$Exe") "and that opens the installed program"
Check (Task) "a task of Windows keeps it up to date"
Check (Early) "another opens it at the sign-in, before Windows gets to it"
$acl = (Get-Acl $home_).Access | Where-Object { $_.IdentityReference -match "Users|Everyone|Authenticated" -and $_.FileSystemRights -match "Write|Modify|FullControl" }
Check ($null -eq $acl) "ordinary programs cannot change its folder"
$open = (Get-Acl "$env:ProgramData\$Name").Access | Where-Object { $_.IdentityReference -match "Users" -and $_.FileSystemRights -match "Modify|FullControl" }
Check ($null -ne $open) "but its shared folder takes a note from anyone, such as wanting test versions"
Start-Sleep 2; Shot "installed"

# ---- updates, the way the task does them, from a server on this machine
New-Item -ItemType Directory -Force served | Out-Null
Copy-Item $Setup "served\$Name-Setup.exe"
$hash = (Get-FileHash "served\$Name-Setup.exe" -Algorithm SHA256).Hash.ToLower()
$server = Start-Process python "-m http.server 8123 --bind 127.0.0.1 --directory served" -PassThru -WindowStyle Hidden
# A program that has only just started for the first time keeps the machine busy, so the server gets a minute.
function Answers { try { (Invoke-WebRequest "http://127.0.0.1:8123/$Name-Setup.exe" -UseBasicParsing -Method Head -TimeoutSec 3).StatusCode -eq 200 } catch { $false } }
Check (Wait { Answers } 60) "the server on this machine answers"
function Offer($version, $sha) { [IO.File]::WriteAllText("$PWD\served\$lower-setup.json", "{`"version`":`"$version`",`"sha256`":`"$sha`"}") }
$env:SETUP_RELEASES = "http://127.0.0.1:8123"
$bar = (Get-Process $proc | Where-Object { $_.Path -eq "$home_\$Exe" } | Sort-Object StartTime | Select-Object -First 1).Id
$was = (Get-Item "$home_\$Exe").LastWriteTimeUtc
Offer "0.0.1" $hash; $r = Run $remover "/update"; Check ($r -eq 0) "an older version on offer changes nothing ($r)"
Offer "99.0.0" ("0" * 64); $r = Run $remover "/update"; Check ($r -eq 3 -and (Get-Item "$home_\$Exe").LastWriteTimeUtc -eq $was) "a damaged or foreign file is refused ($r)"
Start-Sleep 2
Offer "99.0.0" $hash; $r = Run $remover "/update"; Check ($r -eq 10) "a newer version is installed without a question ($r)"
Check ((Get-Item "$home_\$Exe").LastWriteTimeUtc -gt $was) "the program file is the new one"
# The updater does not close the program. The program itself may start its new file when it sees the change, so
# what counts is that one is running shortly after: the same one, or its successor.
Check (Wait { $null -ne (Get-Process -Id $bar -ErrorAction SilentlyContinue) -or @(Get-Process $proc -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq "$home_\$Exe" }).Count -gt 0 } 20) "the program runs on through the update, itself or its new file"
Check (@(Get-ChildItem $home_ -Filter "$Exe.old*").Count -eq 1) "its file stepped aside: $((Get-ChildItem $home_).Name -join ', ')"
Check (Wait { Away } 20) "the taskbar of Windows is away after an update"
$server.Kill()
$r = Run $remover "/update"; Check ($r -eq 2) "no server, no harm ($r)"
$env:SETUP_RELEASES = $null
schtasks /run /tn "$Name update" | Out-Null
$ran = Wait { ((schtasks /query /tn "$Name update" /fo list /v) -join "`n") -match "Last Result:\s+(0|2|10)\s" } 60
Check $ran "the task itself runs, as Windows, and asks GitHub: $(((schtasks /query /tn "$Name update" /fo list /v) | Select-String 'Last Result|Run As User') -join ' / ')"

# ---- installed again over a running program, by hand
Remove-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" $Name
$again = Run $Setup "/quiet"
Check ($again -eq 0) "installing again over the running program works, without a window"
Check (Wait { (Running) -ge 1 } 15) "the program runs again afterwards"
Check (Wait { Away } 15) "with the taskbar of Windows away"
Check (Test-Path "$own\mine.txt") "the settings folder is as it was"
if (-not $OwnStart) { Check ($null -eq (Started)) "someone who turned off starting with Windows keeps it off" }
foreach ($k in 1..20) { if (@(Get-ChildItem $home_).Count -le 2) { break }; Start-Sleep -Milliseconds 250 } # the program that starts again clears them away
Check (@(Get-ChildItem $home_).Count -eq 2) "no old files are left lying: $((Get-ChildItem $home_).Name -join ', ')"

# ---- removing, with the program running
# shortcuts of the person's own that lead to the program go with it
$owns = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\$Name.lnk"; $desk = "$([Environment]::GetFolderPath('Desktop'))\$Name.lnk"
Check (-not (Test-Path $owns)) "the Start menu has the program once and not twice"
foreach ($l in $owns, $desk) { $made = (New-Object -ComObject WScript.Shell).CreateShortcut($l); $made.TargetPath = "$home_\$Exe"; $made.Save() }
Start-Process $remover
Check (Wait { (Asking) -ne 0 }) "the uninstaller opens"
Start-Sleep 1; Shot "remove asks"
Enter
Check (Wait { (Bar) -eq 0 } 15) "removing closes the program"
Check (Wait { Back } 15) "THE TASKBAR OF WINDOWS IS BACK"
if ($Taskbar) { Check (Wait { -not (Test-Path "$own\taskbar.txt") }) "and nothing is left to bring back" }
foreach ($key in $Gone) { Check (Wait { -not (Test-Path $key) }) "removal has taken back $key" }
Check (Wait { -not (Test-Path "$home_\$Exe") } 20) "the program is deleted"
Start-Sleep 1; Shot "removed"
Enter   # the Close button
Check (Wait { (Asking) -eq 0 }) "the uninstaller closes"
Check (Wait { -not (Test-Path $home_) } 20) "the folder of the program is gone"
Check ($null -eq (Listed "DisplayName")) "Settings > Apps no longer lists it"
Check (-not (Test-Path $link)) "the Start menu no longer has it"
Check (-not (Test-Path $owns) -and -not (Test-Path $desk)) "nor does a shortcut of the person's own lead nowhere"
Check (-not (Task) -and -not (Early)) "the tasks are gone"
Check (@(Get-Process $proc -ErrorAction SilentlyContinue).Count -eq 0) "nothing of it runs"
Check (Test-Path "$own\mine.txt") "the settings stay, because nobody asked to remove them"
Check (Back) "the taskbar still shows"

# ---- without a window from start to end, settings too
$quiet = Run $Setup "/quiet /nostart"
Check ($quiet -eq 0 -and (Test-Path "$home_\$Exe")) "installing without a window"
Check ((Bar) -eq 0) "/nostart leaves the program closed"
if (-not $OwnStart) { Check ((Started) -eq $starts) "a first install starts with Windows" }
Copy-Item $remover "$env:TEMP\Uninstall.exe"
$stray = Run "$env:TEMP\Uninstall.exe" "/quiet"
Check ($stray -ne 0 -and (Test-Path "$home_\$Exe")) "a stray copy of the uninstaller removes nothing"
Start-Process "$home_\$Exe"; Wait { (Bar) -ne 0 } 15 | Out-Null; Wait { Away } 15 | Out-Null
Get-Process $proc | Sort-Object StartTime | Select-Object -First 1 | Stop-Process -Force   # the program is killed
$gone = Run $remover "/quiet /all"
Check ($gone -eq 0) "removing without a window ($gone): $((Get-ChildItem $home_ -ErrorAction SilentlyContinue).Name -join ', ')"
Check (Wait { -not (Test-Path $home_) } 20) "the folder of the program is gone again"
Check (Wait { -not (Test-Path $own) } 15) "and with /all the settings too"
Check (Wait { Back } 15) "THE TASKBAR OF WINDOWS IS BACK after a killed bar and a removal"

# ---- the window in Arabic, only to look at
$env:SETUP_LANGUAGE = "ar"
Start-Process $Setup; Wait { (Asking) -ne 0 } | Out-Null; Start-Sleep 1; Shot "setup arabic"
[W]::PostMessageW((Asking), 0x10, 0, 0) | Out-Null
Check (Wait { (Asking) -eq 0 }) "the window closes when asked"
Check (-not (Test-Path $home_)) "and closing it installs nothing"

if ($fails) { "$fails FAILED"; exit 1 }
"all good"; exit 0
