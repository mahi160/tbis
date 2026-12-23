# Ticket 20 verification only, for a disposable CI runner: it edits the hosts file and the
# root certificate store. Runs the packaged tbis.exe against local fixtures.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (-not $env:GITHUB_ACTIONS) { throw 'Only for a disposable GitHub runner' }

$repo = Split-Path $PSScriptRoot
$root = Join-Path $env:RUNNER_TEMP 'phase2'
$evidence = Join-Path $root 'evidence'
$app = Join-Path $root 'portable'
$data = Join-Path $env:APPDATA 'tbis'
Remove-Item -Recurse -Force $root, $data -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $evidence, $app, "$root/new" | Out-Null

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
}
'@

$results = [Collections.Generic.List[string]]::new()
$failed = 0
function Check([string]$name, [bool]$ok, [string]$detail = '') {
    $line = '{0}  {1}  {2}' -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $name, $detail
    $script:results.Add($line); Write-Host $line
    if (-not $ok) { $script:failed++ }
}
function Note([string]$text) { $script:results.Add("NOTE  $text"); Write-Host "NOTE  $text" }
function Shot([string]$name) {
    try {
        $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
        $bmp = [Drawing.Bitmap]::new($b.Width, $b.Height)
        $g = [Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
        $bmp.Save("$evidence/$name.png")
        $g.Dispose(); $bmp.Dispose()
    } catch { Note "screenshot $name failed: $_" }
}
function Launch([string]$name) {
    $p = Start-Process "$app/tbis.exe" -WorkingDirectory $app -PassThru
    $null = $p.Handle  # keeps ExitCode readable after exit
    foreach ($i in 1..60) {
        Start-Sleep -Milliseconds 500
        $p.Refresh()
        if ($p.HasExited -or $p.MainWindowHandle -ne 0) { break }
    }
    Start-Sleep 5
    $p.Refresh()
    $up = -not $p.HasExited -and $p.MainWindowHandle -ne 0
    Check "launch ($name) opens a window" $up $(if ($p.HasExited) { "exit $($p.ExitCode)" })
    $p
}
function Focus($p) {
    $p.Refresh()
    [Win]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
    Start-Sleep -Milliseconds 500
    if ([Win]::GetForegroundWindow() -ne $p.MainWindowHandle) { Note 'window is not foreground' }
}
function Keys($p, [string]$keys) {
    Focus $p
    [Windows.Forms.SendKeys]::SendWait($keys)
    Start-Sleep -Milliseconds 400
}
function Click($p, [double]$fx, [double]$fy) {
    Focus $p
    $r = [Win+RECT]::new()
    [Win]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
    [Win]::SetCursorPos($r.L + ($r.R - $r.L) * $fx, $r.T + ($r.B - $r.T) * $fy) | Out-Null
    Start-Sleep -Milliseconds 300
    [Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
    [Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
}
function Quit($p, [string]$name) {
    if ($p.HasExited) { Check "quit ($name)" $false 'already exited'; return }
    $p.Refresh()
    $p.CloseMainWindow() | Out-Null
    $ok = $p.WaitForExit(20000)
    Check "quit ($name) by closing the window" $ok
    if (-not $ok) { $p.Kill(); $p.WaitForExit(10000) | Out-Null }
}
function Requests { if (Test-Path "$evidence/requests.log") { @(Get-Content "$evidence/requests.log") } else { @() } }
function ConfigJson { Get-Content "$data/config.json" -Raw | ConvertFrom-Json }
function Hash($path) { if (Test-Path $path) { (Get-FileHash $path).Hash } else { 'missing' } }
function Snapshot([string[]]$paths) { $h = @{}; foreach ($x in $paths) { $h[$x] = Hash "$app/$x" }; $h }
function Intact([string]$name, $before) {
    $bad = @($before.Keys | Where-Object { (Hash "$app/$_") -ne $before[$_] })
    Check $name ($bad.Count -eq 0) $($bad -join ', ')
}

# ---- portable copy and the "new release" zip ----
$zip = @(Get-ChildItem "$repo/target/tbis-*-windows-x86_64.zip")[0].FullName
Expand-Archive $zip $app
Expand-Archive $zip "$root/new"
$marker = [Text.Encoding]::ASCII.GetBytes('TBIS-VERIFY-NEW')
$stream = [IO.File]::Open("$root/new/tbis.exe", 'Append'); $stream.Write($marker, 0, $marker.Length); $stream.Close()
$newHash = Hash "$root/new/tbis.exe"
Compress-Archive -Path "$root/new/*" -DestinationPath "$root/update.zip"

# ---- local TLS for api.github.com ----
$openssl = 'C:/Program Files/Git/usr/bin/openssl.exe'
if (-not (Test-Path $openssl)) { $openssl = 'openssl' }
Set-Content "$root/leaf.ext" "subjectAltName=DNS:api.github.com`nbasicConstraints=CA:FALSE`nextendedKeyUsage=serverAuth`nkeyUsage=digitalSignature,keyEncipherment"
& $openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj '/CN=tbis verify CA' -keyout "$root/ca.key" -out "$root/ca.crt" -addext 'basicConstraints=critical,CA:TRUE' -addext 'keyUsage=critical,keyCertSign,cRLSign' 2>$null
& $openssl req -newkey rsa:2048 -nodes -subj '/CN=api.github.com' -keyout "$root/leaf.key" -out "$root/leaf.csr" 2>$null
& $openssl x509 -req -in "$root/leaf.csr" -CA "$root/ca.crt" -CAkey "$root/ca.key" -CAcreateserial -days 2 -extfile "$root/leaf.ext" -out "$root/leaf.crt" 2>$null
$ca = Import-Certificate -FilePath "$root/ca.crt" -CertStoreLocation Cert:\LocalMachine\Root
$hosts = "$env:SystemRoot/System32/drivers/etc/hosts"
$hostsBefore = Get-Content $hosts -Raw
$server = $null

try {
    Add-Content $hosts "`r`n127.0.0.1 api.github.com"
    Clear-DnsClientCache
    $server = Start-Process python -ArgumentList "`"$PSScriptRoot/verify-phase2-fixture.py`" `"$evidence`" `"$root/update.zip`" `"$root/leaf.crt`" `"$root/leaf.key`"" -PassThru -RedirectStandardError "$evidence/fixture.err"
    Start-Sleep 3
    Check 'fixture server is running' (-not $server.HasExited)

    # ---- 08.2 and 08.4: unrelated and interrupted-update leftovers, on a first launch ----
    $interrupted = [guid]::NewGuid().ToString()
    $unmarked = [guid]::NewGuid().ToString()
    New-Item -ItemType Directory "$app/.tbis-update-mine", "$app/.tbis-update-$unmarked", "$app/.tbis-update-$interrupted" | Out-Null
    $kept = @(
        'other.dll.old', 'tbis.exe.old', 'libmpv-2.dll.old',
        '.tbis-update-mine/keep.txt', ".tbis-update-$unmarked/tbis.exe",
        ".tbis-update-$interrupted/vulkan-1.dll",
        "tbis.exe.tbis-update-$interrupted.old", "libmpv-2.dll.tbis-update-$interrupted.old")
    foreach ($x in $kept) { Set-Content "$app/$x" "planted $x" }
    $before = Snapshot $kept
    Check 'first launch has no data folder' (-not (Test-Path $data))

    $p = Launch 'first'
    Shot '01-first-launch'
    Intact '08.2/08.4 first launch keeps unrelated and interrupted-update files' $before

    # ---- 15: password sign-in and signed-in requests ----
    Keys $p '127.0.0.1:18096{TAB}alice{TAB}fake-password{ENTER}'
    Start-Sleep 6
    Shot '02-signed-in'
    $login = @(Requests | Where-Object { $_ -match 'POST /Users/AuthenticateByName 200' })
    Check '15 password sign-in reached the server' ($login.Count -ge 1)
    $config = ConfigJson
    $deviceId = $config.device_id
    Check '15 sign-in saved a session' ($null -ne $config.session -and $config.session.user_id -eq 'id-alice')
    $signedIn = @(Requests | Where-Object { $_ -match 'userId=id-alice' })
    Check '15 signed-in requests were sent' ($signedIn.Count -ge 1)

    # ---- 11: second launch, self-test, quit and reopen, kill ----
    $hashBefore = Hash "$data/config.json"
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $second = Start-Process "$app/tbis.exe" -WorkingDirectory $app -PassThru
    $null = $second.Handle
    $gone = $second.WaitForExit(30000)
    Check '11 second launch exits' $gone "after $([int]$clock.Elapsed.TotalSeconds)s, code $(if ($gone) { $second.ExitCode })"
    if (-not $gone) { $second.Kill() }
    $p.Refresh()
    Check '11 first instance keeps running' (-not $p.HasExited)
    Check '11 config unchanged by the refused launch' ((Hash "$data/config.json") -eq $hashBefore)

    $self = Start-Process "$app/tbis.exe" -ArgumentList '--self-test' -WorkingDirectory $app -PassThru
    $null = $self.Handle
    $done = $self.WaitForExit(60000)
    Check '11 packaged --self-test passes while the app is open' ($done -and $self.ExitCode -eq 0) "code $(if ($done) { $self.ExitCode })"
    if (-not $done) { $self.Kill() }

    Quit $p 'after second launch'
    $p = Launch 'immediately after quit'
    $p.Kill(); $p.WaitForExit(10000) | Out-Null
    $p = Launch 'after the instance was killed'

    # ---- 08.3, 11.4, 15.3: update through the app's own dialog ----
    Quit $p 'before update'
    Set-Content "$evidence/mode" 'update' -NoNewline
    $p = Launch 'with an update offered'
    Start-Sleep 5
    Shot '03-update-offer'
    $oldId = $p.Id
    $requestsBefore = @(Requests).Count
    $seen = [Collections.Generic.HashSet[string]]::new()
    Keys $p '{ENTER}'
    $clock.Restart()
    $new = $null
    while ($clock.Elapsed.TotalSeconds -lt 90) {
        foreach ($f in [IO.Directory]::GetFileSystemEntries($app)) { $null = $seen.Add([IO.Path]::GetFileName($f)) }
        $candidate = @(Get-Process tbis -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $oldId })
        if ($candidate.Count -and $p.HasExited) { $new = $candidate[0]; break }
        Start-Sleep -Milliseconds 20
    }
    Shot '04-after-update'
    Check '08.3/11.4 old process exits and a new one starts' ($null -ne $new)
    Check '08.3 install came from the fixture release' (@(Requests | Where-Object { $_ -match 'GET /update.zip 200' }).Count -eq 1)
    if ($new) {
        Start-Sleep 15
        $new.Refresh()
        Check '08.3/11.4 relaunched app stays up with a window' (-not $new.HasExited -and $new.MainWindowHandle -ne 0)
        Check '08.3 relaunched app is the new tbis.exe' ($new.Path -eq (Join-Path $app 'tbis.exe') -and (Hash "$app/tbis.exe") -eq $newHash) $new.Path
        $renamed = @($seen | Where-Object { $_ -match '\.tbis-update-[0-9a-f-]{36}\.old$' -and $_ -notmatch $interrupted })
        Note "renamed aside during the swap: $($renamed -join ', ')"
        Check '08.3 running exe and loaded DLL were renamed to the long names' (@($renamed | Where-Object { $_ -match '^tbis\.exe\.' }).Count -eq 1 -and @($renamed | Where-Object { $_ -match '^libmpv-2\.dll\.' }).Count -eq 1)
        $left = @(Get-ChildItem $app -Force | Where-Object { $_.Name -match '\.tbis-update-' -and $_.Name -notmatch "$interrupted|$unmarked|mine" })
        Check '08.3 this update''s backups and staging folder are removed' ($left.Count -eq 0) $(@($left | ForEach-Object Name) -join ', ')
        Intact '08.2/08.4 a successful update leaves unrelated and interrupted files' $before
        $after = @(Requests | Select-Object -Skip $requestsBefore | Where-Object { $_ -match 'userId=id-alice' })
        Check '11.4 relaunched app is still signed in' ($after.Count -ge 1)
        Check '15.3 device ID unchanged across the update' ((ConfigJson).device_id -eq $deviceId)
    } else {
        Get-Process tbis -ErrorAction SilentlyContinue | Stop-Process -Force
    }
    Get-Process tbis -ErrorAction SilentlyContinue | ForEach-Object { $_.CloseMainWindow() | Out-Null; if (-not $_.WaitForExit(20000)) { $_.Kill() } }
    Start-Sleep 2

    # ---- 08.5: a locked backup keeps the marked folder; a later launch finishes ----
    $done08 = [guid]::NewGuid().ToString()
    $stage = "$app/.tbis-update-$done08"
    New-Item -ItemType Directory $stage | Out-Null
    Set-Content "$stage/swap-complete" ''
    $locked = "$app/vulkan-1.dll.tbis-update-$done08.old"
    $free = "$app/tbis.exe.tbis-update-$done08.old"
    Set-Content $locked 'locked'; Set-Content $free 'free'
    $lock = [IO.File]::Open($locked, 'Open', 'Read', 'None')
    $p = Launch 'with a locked backup'
    Start-Sleep 8
    Check '08.5 locked backup keeps the marked folder' ((Test-Path $locked) -and (Test-Path "$stage/swap-complete"))
    Check '08.5 unlocked backup of the same update is removed' (-not (Test-Path $free))
    Quit $p 'locked backup'
    $lock.Close()
    $p = Launch 'after the lock is released'
    Start-Sleep 3
    Check '08.5 a later launch finishes cleanup' (-not (Test-Path $locked) -and -not (Test-Path $stage))
    Intact '08 unrelated files still intact at the end' $before

    # ---- 15: Quick Connect header ----
    Quit $p 'before Quick Connect'
    $config = ConfigJson
    $config.session = $null
    $config | ConvertTo-Json -Depth 20 | Set-Content "$data/config.json"
    $p = Launch 'signed out'
    Keys $p '127.0.0.1:18096'
    Keys $p '{TAB}{TAB}{TAB}{TAB} '
    Start-Sleep 4
    Shot '05-quick-connect'
    Check '15 Quick Connect initiate reached the server' (@(Requests | Where-Object { $_ -match 'QuickConnect/Initiate 200' }).Count -ge 1)
    Quit $p 'Quick Connect'

    # ---- labels and secrets ----
    $headers = @(Requests | Where-Object { $_ -match 'MediaBrowser' })
    $labels = @($headers | ForEach-Object { if ($_ -match 'Device="([^"]*)"') { $Matches[1] } } | Sort-Object -Unique)
    Check '15 every request says Device="Windows"' ($labels.Count -eq 1 -and $labels[0] -eq 'Windows') ($labels -join ',')
    $ids = @($headers | ForEach-Object { if ($_ -match 'DeviceId="([^"]*)"') { $Matches[1] } } | Sort-Object -Unique)
    Check '15 one stable device ID on every request' ($ids.Count -eq 1 -and $ids[0] -eq $deviceId)
    Check '11.7 tbis.log holds no token or password' (-not (Select-String -Path "$data/tbis.log" -Pattern 'fake-token|fake-password|fake-secret' -Quiet))
} catch {
    Check 'script ran to the end' $false "$_ $($_.ScriptStackTrace)"
    Shot '99-error'
} finally {
    Get-Process tbis -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    if ($server -and -not $server.HasExited) { $server.Kill() }
    Set-Content $hosts $hostsBefore -NoNewline
    Remove-Item "Cert:\LocalMachine\Root\$($ca.Thumbprint)" -ErrorAction SilentlyContinue
    Copy-Item "$data/tbis.log" $evidence -ErrorAction SilentlyContinue
    Get-ChildItem $app -Recurse -Force | ForEach-Object { $_.FullName.Substring($app.Length + 1) } | Where-Object { $_ -notmatch '^licenses' } | Set-Content "$evidence/portable-final.txt"
    $results | Set-Content "$evidence/results.txt"
}
if ($failed) { throw "$failed check(s) failed" }
