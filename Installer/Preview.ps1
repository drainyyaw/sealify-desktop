param([switch]$Test, [string]$Player, [string]$LyricsSyncDir)

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
Add-Type -AssemblyName PresentationFramework
$setup = if ($Test) { 'target\setup\test' } else { 'target\release' }
$assembly = [Reflection.Assembly]::LoadFrom((Resolve-Path "$setup\SealifySetup.exe"))
[Windows.Application]::ResourceAssembly = $assembly
$app = New-Object Windows.Application
$app.ShutdownMode = 'OnExplicitShutdown'
[Threading.SynchronizationContext]::SetSynchronizationContext((New-Object Windows.Threading.DispatcherSynchronizationContext($app.Dispatcher)))
function New-Preview {
    $view = New-Object Sealify.Setup
    $view.WindowStartupLocation = 'Manual'
    $view.Left = -10000
    $view.Top = -10000
    $view.ShowInTaskbar = $false
    $view.ShowActivated = $false
    $view.Show()
    return $view
}
$window = New-Preview
$motion = [Windows.SystemParameters]::ClientAreaAnimation -and ![Windows.SystemParameters]::HighContrast

function RenderFor([int]$milliseconds) {
    $frame = New-Object Windows.Threading.DispatcherFrame
    $clock = New-Object Windows.Threading.DispatcherTimer
    $clock.Interval = [TimeSpan]::FromMilliseconds($milliseconds)
    $clock.add_Tick({ $frame.Continue = $false })
    $clock.Start()
    try { [Windows.Threading.Dispatcher]::PushFrame($frame) } finally { $clock.Stop() }
}

function Capture($name) {
    $app.Dispatcher.Invoke([Action]{}, [Windows.Threading.DispatcherPriority]::ApplicationIdle)
    if ($motion -and $name -ne 'Installing') { RenderFor 500 }
    $size = New-Object Windows.Size($window.Width, $window.Height)
    $window.Measure($size)
    $window.Arrange((New-Object Windows.Rect($size)))
    $window.UpdateLayout()
    $step = $window.GetType().GetField('step', [Reflection.BindingFlags]'NonPublic,Instance').GetValue($window)
    if ($name -ne 'Installing' -and ($window.FindName('PageContent').Opacity -ne 1 -or $window.FindName('OldSleeve').Opacity -ne 0)) { throw "Unfinished transition: $step" }
    $cover = $window.FindName('Cover').ImageSource
    if ($cover.PixelWidth -lt 1 -or !$cover.UriSource.AbsolutePath.EndsWith("/Art/$step.jpg")) { throw "Wrong cover for $step" }
    $image = New-Object Windows.Media.Imaging.RenderTargetBitmap($size.Width, $size.Height, 96, 96, [Windows.Media.PixelFormats]::Pbgra32)
    $image.Render($window)
    $encoder = New-Object Windows.Media.Imaging.PngBitmapEncoder
    $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($image))
    $file = [IO.File]::Create("$pwd\$setup\$name.png")
    try { $encoder.Save($file) } finally { $file.Dispose() }
}

function ClickButton($name) {
    $button = $window.FindName($name)
    if (!$button.IsVisible -or !$button.IsEnabled) { throw "Button unavailable: $name" }
    $button.RaiseEvent((New-Object Windows.RoutedEventArgs([Windows.Controls.Button]::ClickEvent)))
}

if (!$window.FindName('WelcomeText').IsVisible) { throw 'Expected welcome screen' }
Capture 'SealifySetup'
ClickButton 'Primary'
if (!$window.FindName('Options').IsVisible) { throw 'Expected setup options' }
if ($motion -and !$window.FindName('PageOffset').HasAnimatedProperties) { throw 'Missing page slide' }
Capture 'SealifySetup-Options'
if (!$window.FindName('BuiltinPlaylists').IsVisible -or !$window.FindName('BuiltinPlaylists').IsEnabled) { throw 'Missing playlist choice' }
$lyrics = $window.FindName('LyricsSync')
if (!$lyrics.IsVisible -or !$lyrics.IsEnabled -or !$window.FindName('LyricsSize').Text.StartsWith('+')) { throw 'Missing LyricsSync choice' }
$lyricsHint = $window.FindName('LyricsHint')
if ($lyricsHint.TranslatePoint([Windows.Point]::new(0,$lyricsHint.ActualHeight), $window.FindName('Primary')).Y -gt -6) { throw 'LyricsSync overlaps primary button' }
$hint = $window.FindName('PlaylistsHint')
if ($hint.TranslatePoint([Windows.Point]::new(0,$hint.ActualHeight), $window.FindName('Primary')).Y -gt -6) { throw 'Playlist option overlaps primary button' }
if ($window.FindName('RecordOffset').X -ne 12) { throw 'Record did not move into the options position' }
if (!$Test) { return }

$package = $assembly.GetType('Sealify.Package')
$flags = [Reflection.BindingFlags]'NonPublic,Static'
$key = $package.GetField('UninstallKey', $flags).GetRawConstantValue()
if (!$key.StartsWith('HKEY_CURRENT_USER\Software\SealifySetupTest\')) { throw 'Expected a test build' }
if (!$package.GetMethod('HasRuntime', $flags).Invoke($null, @())) { throw 'Tests require WebView2' }
$hash = (Get-FileHash -LiteralPath $Player).Hash
$sandbox = "$pwd\target\setup\test\$([guid]::NewGuid().ToString('N'))"
$destination = "$sandbox\$([char]0x41c)$([char]0x443) 12\Sealify"
$local = [Reflection.BindingFlags]'NonPublic,Instance'
$window.GetType().GetMethod('SelectDirectory', $local).Invoke($window, @($destination))
if (!$window.FindName('BuiltinPlaylists').IsChecked) { throw 'Fresh installation should offer the built-in playlists' }
if (!$lyrics.IsChecked) { throw 'Fresh installation should include LyricsSync by default' }
$fullSize = $window.FindName('DiskSpace').Text
$lyrics.IsChecked = $false
if ($fullSize -eq $window.FindName('DiskSpace').Text) { throw 'Disk space ignores LyricsSync' }
$window.FindName('BuiltinPlaylists').IsChecked = $false
$window.FindName('Desktop').IsChecked = $false
ClickButton 'Back'
if (!$window.FindName('WelcomeText').IsVisible -or $window.FindName('Back').IsVisible) { throw 'Back failed' }
ClickButton 'Primary'
if ($window.FindName('Desktop').IsChecked -or $window.FindName('Location').ToolTip -ne $destination) { throw 'Lost setup options' }
if ($window.FindName('BuiltinPlaylists').IsChecked) { throw 'Back lost the playlist opt-out' }
if ($lyrics.IsChecked) { throw 'Back lost the LyricsSync opt-out' }
$window.FindName('Desktop').IsChecked = $true
Capture 'WithoutPlaylists'

$type = $window.GetType()
$timer = $type.GetField('jokeTimer', $local).GetValue($window)
$label = $window.FindName('JokeLabel')
$message = $window.FindName('Message')
$bar = $window.FindName('Progress')
$valueProperty = [Windows.Controls.ProgressBar]::ValueProperty
$installing = [Enum]::Parse($type.GetNestedType('Step', $flags), 'Installing')
$stage = $package.GetNestedType('Stage', $flags)
$type.GetMethod('ShowStatus', $local).Invoke($window, @($installing, $window.Title, '', $null))
$type.GetMethod('ShowStage', $local).Invoke($window, @([Enum]::Parse($stage, 'WebView2')))
if ($label.IsVisible -or $timer.IsEnabled -or $message.Text -notmatch 'WebView2') { throw 'Missing WebView2 status' }
$spin = $window.FindName('Spin')
if ($spin.HasAnimatedProperties -ne $motion) { throw 'Record did not respect Windows motion preference' }
if ($motion) {
    $angle = $spin.Angle
    RenderFor 510
    if ($angle -eq $spin.Angle -or $window.FindName('RecordOffset').X -ne 34) { throw 'Record did not slide out and spin' }
}
$type.GetMethod('ShowStage', $local).Invoke($window, @([Enum]::Parse($stage, 'Player')))
if (!$label.IsVisible -or !$timer.IsEnabled) { throw 'Missing player captions' }
$type.GetMethod('ShowStage', $local).Invoke($window, @([Enum]::Parse($stage, 'Unpacking')))
if ($bar.IsIndeterminate -or $bar.GetAnimationBaseValue($valueProperty) -ge $bar.Maximum) { throw 'Invalid unpacking progress' }
$jokeCount = $type.GetField('Jokes', $flags).GetValue($null).Length
$seen = @()
for ($i = 0; $i -lt $jokeCount; $i++) {
    $seen += $message.Text
    $window.UpdateLayout()
    if ($message.ActualHeight -gt 50) { throw 'Caption exceeds two lines' }
    if ($message.Text -match 'RAT') { Capture 'LongCaption' }
    $type.GetMethod('NextJoke', $local).Invoke($window, @())
}
if (($seen | Select-Object -Unique).Count -ne $jokeCount -or $message.Text -ne $seen[0]) { throw 'Broken caption rotation' }
$type.GetMethod('ShowOptions', $local).Invoke($window, @())
if ($label.IsVisible -or $timer.IsEnabled -or $spin.HasAnimatedProperties) { throw 'Installation animation still running' }

function ClickPrimary($expected) {
    ClickButton 'Primary'
    $state = $window.GetType().GetField('step', $local)
    $bar = $window.FindName('Progress')
    $last = 0
    $captured = $false
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($state.GetValue($window).ToString() -eq 'Installing') {
        if ($watch.Elapsed.TotalSeconds -gt 120) { throw 'Installation timed out' }
        $app.Dispatcher.Invoke([Action]{}, [Windows.Threading.DispatcherPriority]::ApplicationIdle)
        if ($bar.Value -lt $last) { throw 'Progress moved backwards' }
        $last = $bar.Value
        if ($expected -eq 'Complete' -and !$captured -and $last -ge 35 -and $last -lt 100) {
            $window.UpdateLayout()
            $indicator = $bar.Template.FindName('PART_Indicator', $bar)
            if (!$indicator -or [Math]::Abs($indicator.ActualWidth - $bar.ActualWidth * $last / 100) -gt 1) { throw 'Wrong fill width' }
            Capture 'Installing'
            $captured = $true
        }
        Start-Sleep -Milliseconds 30
    }
    if ($expected -eq 'Complete' -and $bar.Value -ne $bar.Maximum) { throw 'Incomplete progress on success' }
    if ($expected -eq 'Failed' -and $bar.Value -ge $bar.Maximum) { throw 'Full progress on failure' }
    if ($state.GetValue($window).ToString() -ne $expected) { throw "Expected ${expected}, saw $($state.GetValue($window)): $($window.FindName('Message').Text)" }
    if ($window.FindName('JokeLabel').IsVisible -or $window.GetType().GetField('jokeTimer', $local).GetValue($window).IsEnabled) { throw 'Stale installation caption' }
    if ($window.FindName('Spin').HasAnimatedProperties) { throw 'Record still spinning after installation' }
}

New-Item -Path $destination -ItemType Directory -Force | Out-Null
$other = "$destination\other.txt"
Set-Content -LiteralPath $other 'Keep me'
ClickPrimary 'Failed'
Capture 'Conflict'
if (Test-Path "$destination\Sealify.exe") { throw 'Overwrote a nonempty directory' }
Remove-Item -LiteralPath $other
New-Item -ItemType Directory -Path "$destination\SealifyData" | Out-Null
New-Item -ItemType File -Path "$destination\SealifyData\.sealify-v1" | Out-Null
Set-Content -LiteralPath "$destination\SealifyData\keep.txt" -Value 'Saved library'
ClickPrimary 'Options'
ClickPrimary 'Complete'
Capture 'Complete'
if ((Get-FileHash -LiteralPath "$destination\Sealify.exe").Hash -ne $hash) { throw 'Wrong player' }
if ([Microsoft.Win32.Registry]::GetValue($key, 'InstallLocation', $null) -ne $destination) { throw 'Wrong install location' }
if ([Microsoft.Win32.Registry]::GetValue($key, 'LoadBuiltinPlaylists', -1) -ne 0) { throw 'Playlist opt-out was not saved' }
$module = "$destination\LyricsSync"
if ((Test-Path -LiteralPath $module) -or [Microsoft.Win32.Registry]::GetValue($key, 'LyricsSync', -1) -ne 0) { throw 'LyricsSync opt-out failed' }
$baseSize = [Microsoft.Win32.Registry]::GetValue($key, 'EstimatedSize', 0)
$shell = New-Object -ComObject WScript.Shell
foreach ($link in @('Start Menu', 'Desktop')) {
    if ($shell.CreateShortcut("$destination\$link.lnk").TargetPath -ne "$destination\Sealify.exe") { throw "Wrong link: $link" }
}
$window.Close()
$window = New-Preview
ClickPrimary 'Options'
if ($window.FindName('Browse').IsVisible) { throw 'Update destination must be locked' }
if (!$window.FindName('Desktop').IsChecked) { throw 'Desktop shortcut preference not restored' }
if ($window.FindName('BuiltinPlaylists').IsChecked) { throw 'Update forgot the playlist opt-out' }
if ($window.FindName('LyricsSync').IsChecked) { throw 'Update forgot the LyricsSync opt-out' }
$window.FindName('LyricsSync').IsChecked = $true
if ($fullSize -ne $window.FindName('DiskSpace').Text) { throw 'Wrong total size after enabling LyricsSync' }
$window.FindName('BuiltinPlaylists').IsChecked = $true
$window.FindName('Desktop').IsChecked = $false
Capture 'Update'
$lock = [IO.File]::OpenRead("$destination\Sealify.exe")
try { ClickPrimary 'Failed' } finally { $lock.Dispose() }
if ((Get-FileHash -LiteralPath "$destination\Sealify.exe").Hash -ne $hash) { throw 'Damaged locked player' }
if ([Microsoft.Win32.Registry]::GetValue($key, 'LoadBuiltinPlaylists', -1) -ne 0) { throw 'Failed update changed the playlist choice' }
if (Test-Path -LiteralPath $module) { throw 'Locked update left a partial LyricsSync installation' }
ClickPrimary 'Options'
if (!$window.FindName('BuiltinPlaylists').IsChecked) { throw 'Retry lost the playlist choice' }
ClickPrimary 'Complete'
if ([Microsoft.Win32.Registry]::GetValue($key, 'LoadBuiltinPlaylists', -1) -ne 1) { throw 'Playlist opt-in was not saved' }
if ([Microsoft.Win32.Registry]::GetValue($key, 'LyricsSync', -1) -ne 1) { throw 'LyricsSync opt-in was not saved' }
if ([Microsoft.Win32.Registry]::GetValue($key, 'EstimatedSize', 0) -le $baseSize) { throw 'Incorrect LyricsSync size in Windows' }
$payload = @(Get-ChildItem -LiteralPath $LyricsSyncDir -Recurse -File -Force)
foreach ($item in $payload) {
    $file = $module + $item.FullName.Substring($LyricsSyncDir.Length)
    if ((Get-FileHash -LiteralPath $file).Hash -ne (Get-FileHash -LiteralPath $item.FullName).Hash) { throw "Wrong LyricsSync file: $file" }
}
Write-Output "Verified all $($payload.Count) installed LyricsSync files."
$window.Close()
$window = New-Preview
ClickPrimary 'Options'
if (!$window.FindName('LyricsSync').IsChecked) { throw 'Update forgot the LyricsSync opt-in' }
$window.FindName('LyricsSync').IsChecked = $false
$lock = [IO.File]::OpenRead("$destination\Sealify.exe")
try { ClickPrimary 'Failed' } finally { $lock.Dispose() }
if (!(Test-Path -LiteralPath "$module\LyricsSync.exe") -or !(Test-Path -LiteralPath "$module\silero.onnx")) { throw 'Failed update did not restore LyricsSync' }
ClickPrimary 'Options'
ClickPrimary 'Complete'
if ((Test-Path -LiteralPath $module) -or [Microsoft.Win32.Registry]::GetValue($key, 'LyricsSync', -1) -ne 0) { throw 'LyricsSync removal failed' }
New-Item -ItemType Directory -Path $module | Out-Null
Set-Content -LiteralPath "$module\keep.txt" -Value 'Manual copy'
$window.Close()
$window = New-Preview
ClickPrimary 'Options'
$window.FindName('LyricsSync').IsChecked = $true
ClickPrimary 'Failed'
if ((Get-Content -LiteralPath "$module\keep.txt") -ne 'Manual copy') { throw 'Manual LyricsSync copy changed' }
Remove-Item -LiteralPath "$module\keep.txt"
Remove-Item -LiteralPath $module
if (Test-Path -LiteralPath "$destination\Desktop.lnk") { throw 'Unchecked shortcut was not removed' }

function Update-Player([bool]$desktop, [bool]$withLyrics = $false) {
    $script:window.Close()
    $script:window = New-Preview
    ClickPrimary 'Options'
    if (!$window.FindName('BuiltinPlaylists').IsChecked) { throw 'Update forgot the playlist opt-in' }
    $window.FindName('Desktop').IsChecked = $desktop
    $window.FindName('LyricsSync').IsChecked = $withLyrics
    ClickPrimary 'Complete'
}
$portable = $shell.CreateShortcut("$destination\Desktop.lnk")
$portable.TargetPath = (Resolve-Path -LiteralPath $Player).Path
$portable.Save()
Set-Content -LiteralPath "$destination\Start Menu.lnk" -Value 'Unrecognized file'
Set-Content -LiteralPath "$destination\Start Menu (2).lnk" -Value 'Keep this too'
$foreign = @{}
foreach ($file in Get-ChildItem -LiteralPath $destination -Filter '*.lnk') {
    $foreign[$file.FullName] = (Get-FileHash -LiteralPath $file.FullName).Hash
}
Update-Player $true
Capture 'ShortcutConflict'
$resultText = $window.FindName('Message').Text
if (!$resultText.Contains('Sealify (2)') -or !$resultText.Contains('Sealify (3)')) { throw 'Fallback names missing from the completion screen' }
Update-Player $true
foreach ($link in @('Start Menu (3)', 'Desktop (2)')) {
    if ($shell.CreateShortcut("$destination\$link.lnk").TargetPath -ne "$destination\Sealify.exe") { throw "Wrong alternate link: $link" }
}
if (@(Get-ChildItem -LiteralPath $destination -Filter '*.lnk').Count -ne 5) { throw 'Duplicate shortcuts after update' }
Update-Player $false
if (Test-Path -LiteralPath "$destination\Desktop (2).lnk") { throw 'Alternate desktop shortcut survived opt-out' }
foreach ($i in 2..10) { Set-Content -LiteralPath "$destination\Desktop ($i).lnk" -Value 'Occupied' }
Update-Player $true
if ([Microsoft.Win32.Registry]::GetValue($key, 'DesktopShortcut', -1) -ne 0 -or !$window.FindName('Primary').IsEnabled) { throw 'Optional desktop failure interfered with installation' }
if ($window.FindName('Message').Text -eq $resultText -or !$window.FindName('Message').Text.Contains('Sealify (3)')) { throw 'Incorrect shortcut warning' }
Capture 'ShortcutWarning'
foreach ($i in 2..10) {
    $file = "$destination\Desktop ($i).lnk"
    if ((Get-Content -LiteralPath $file) -ne 'Occupied') { throw "Changed occupied file $file" }
    Remove-Item -LiteralPath $file
}
Update-Player $true $true
if (!(Test-Path -LiteralPath "$destination\Desktop (2).lnk")) { throw 'No shortcut after retry' }
Set-Content -LiteralPath "$module\keep.txt" -Value 'Local file'
Update-Player $true $true
if ((Get-Content -LiteralPath "$module\keep.txt") -ne 'Local file') { throw 'LyricsSync update removed another file' }
Set-Content -LiteralPath $other 'Keep me'
$result = Start-Process -FilePath "$destination\Uninstall.exe" -ArgumentList '/S' -Wait -PassThru
if ($result.ExitCode -ne 0 -or [Microsoft.Win32.Registry]::GetValue($key, 'InstallLocation', $null)) { throw 'Uninstall failed' }
if ((Get-ChildItem -LiteralPath $module -Force).Name -join ',' -ne 'keep.txt') { throw 'Wrong LyricsSync uninstall leftovers' }
if ((Get-Content -LiteralPath "$module\keep.txt") -ne 'Local file') { throw 'Uninstall removed another file' }
Remove-Item -LiteralPath "$module\keep.txt"
Remove-Item -LiteralPath $module
foreach ($path in $foreign.Keys) {
    if ((Get-FileHash -LiteralPath $path).Hash -ne $foreign[$path]) { throw "Unrelated shortcut changed: $path" }
    Remove-Item -LiteralPath $path
}
if ((Get-Content -LiteralPath "$destination\SealifyData\keep.txt") -ne 'Saved library') { throw 'Library changed' }
if ((Get-ChildItem -LiteralPath $destination | Sort-Object Name).Name -join ',' -ne 'other.txt,SealifyData') { throw 'Unexpected uninstall leftovers' }
if ((Get-Content -LiteralPath $other) -ne 'Keep me') { throw 'Unrelated file changed' }
Remove-Item -LiteralPath $sandbox -Recurse
Write-Output 'Passed: LyricsSync installation, opt-out, update, rollback, removal, manual copy protection, playlists, shortcuts and uninstall.'
