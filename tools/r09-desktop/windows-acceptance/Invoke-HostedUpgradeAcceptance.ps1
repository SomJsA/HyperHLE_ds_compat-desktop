[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$CandidateInstaller,
    [Parameter(Mandatory = $true)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$CandidateSha256,
    [Parameter(Mandatory = $true)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$LauncherSha256,
    [Parameter(Mandatory = $true)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$RuntimeSha256,
    [Parameter(Mandatory = $true)][ValidatePattern('^[0-9a-fA-F]{40}$')][string]$SourceCommit,
    [Parameter(Mandatory = $true)][ValidatePattern('^[0-9a-fA-F]{40}$')][string]$SourceTree,
    [Parameter(Mandatory = $true)][string]$SourceDirectory,
    [Parameter(Mandatory = $true)][string]$R51Installer,
    [Parameter(Mandatory = $true)][string]$OutputDirectory,
    [switch]$RegisterShell
)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:RUNNER_ARCH -ne 'X64' -or
    -not [Environment]::Is64BitProcess -or -not $env:RUNNER_TEMP) {
    throw 'This acceptance script requires a fresh GitHub-hosted Windows x64 runner.'
}
$os = Get-CimInstance -ClassName Win32_OperatingSystem
$cpu = Get-CimInstance -ClassName Win32_Processor -Property Architecture | Select-Object -First 1
if ($os.ProductType -ne 3 -or $cpu.Architecture -ne 9) {
    throw 'Expected native Windows Server x64 on the hosted runner.'
}

function Assert-LocalPath([string]$Path) {
    $absolute = [IO.Path]::GetFullPath($Path)
    if ($absolute -notmatch '^[A-Za-z]:\\') { throw 'Expected a local runner drive.' }
    for ($ancestor = $absolute; $ancestor; $ancestor = [IO.Path]::GetDirectoryName($ancestor)) {
        $item = Get-Item -LiteralPath $ancestor -Force -ErrorAction SilentlyContinue
        if ($item -and ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Unexpected reparse point: $ancestor"
        }
    }
}

function Digest([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Snapshot([string]$Root) {
    $snapshot = [ordered]@{}
    foreach ($file in Get-ChildItem -LiteralPath $Root -Force -Recurse -File | Sort-Object FullName) {
        Assert-LocalPath $file.FullName
        $relative = $file.FullName.Substring($Root.Length + 1).Replace('\', '/')
        $snapshot[$relative] = Digest $file.FullName
    }
    $snapshot
}

function Invoke-Hidden([string]$Program, [string]$Arguments, [string]$Directory) {
    $process = Start-Process -FilePath $Program -ArgumentList $Arguments -WorkingDirectory $Directory -PassThru -WindowStyle Hidden
    try {
        if (-not $process.WaitForExit(180000)) {
            if (-not $process.HasExited) { $process.Kill() }
            throw "Timed out waiting for owned process $($process.Id) in $Directory."
        }
        if ($process.ExitCode -ne 0) { throw "$Program returned $($process.ExitCode)." }
    } finally {
        $process.Dispose()
    }
}

function New-UpgradeIpa([string]$Path) {
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::Open($Path, [IO.Compression.ZipArchiveMode]::Create)
    try {
        $bytes = [Text.Encoding]::UTF8.GetBytes('synthetic fixture for the R5.1 overlay upgrade')
        foreach ($name in 'Payload/Fixture.app/Info.plist', 'Payload/Fixture.app/Dead Space', 'Payload/Fixture.app/published/test') {
            $entry = $archive.CreateEntry($name).Open()
            try { $entry.Write($bytes, 0, $bytes.Length) } finally { $entry.Dispose() }
        }
    } finally {
        $archive.Dispose()
    }
}

function Invoke-SilentInstall([string]$Installer, [string]$Dir, [string]$Resources,
                              [string]$Log, [string]$Fixture, [switch]$UseRegisteredRoots) {
    if ($UseRegisteredRoots -and (-not $RegisterShell -or $Fixture)) {
        throw 'Only a registered EXE-only upgrade can use the HKCU roots.'
    }
    $arguments = '--silent --log "{0}"' -f $Log
    if (-not $UseRegisteredRoots) { $arguments += ' --program-root "{0}" --game-data-root "{1}"' -f $Dir, $Resources }
    if (-not $RegisterShell) { $arguments += ' --no-shortcut --no-register' }
    if ($Fixture) { $arguments += ' --resource "{0}"' -f $Fixture }
    Invoke-Hidden $Installer $arguments $output
    if (-not (Select-String -LiteralPath $Log -SimpleMatch 'PASS silent install' -Quiet)) {
        throw "Missing successful silent-install evidence in $Log."
    }
}

function Installed([string]$Program, [string]$GameData) {
    $state = Get-Content -LiteralPath (Join-Path $Program 'installer.json') -Encoding UTF8 -Raw | ConvertFrom-Json
    $launcher = Digest (Join-Path $Program 'DeadSpace Launcher.exe')
    if ($state.program_root -ine $Program -or $state.game_data_root -ine $GameData -or
        $state.launcher_sha256 -ne $launcher) {
        throw 'Installed metadata does not match the test roots or launcher.'
    }
    [ordered]@{
        version = $state.version
        launcher_sha256 = $launcher
        runtime_sha256 = Digest (Join-Path $Program 'Game/touchHLE.exe')
        uninstaller_sha256 = Digest (Join-Path $Program 'DeadSpace-Uninstall.exe')
        texture_tier = $state.texture_tier
        desktop_shortcut = $state.desktop_shortcut
        start_menu_shortcut = $state.start_menu_shortcut
    }
}

function Find-CleanShellLocations([string]$Profile, [string]$R51, [string]$Candidate) {
    $product = 'Software\DeadSpaceLegacy\R15'
    $uninstall = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\DeadSpaceLegacyR15'
    $locations = @{
        product = "Registry::HKEY_CURRENT_USER\$product"
        uninstall = "Registry::HKEY_CURRENT_USER\$uninstall"
        machine_keys = @("Registry::HKEY_LOCAL_MACHINE\$product", "Registry::HKEY_LOCAL_MACHINE\$uninstall")
        links = [ordered]@{}
    }
    foreach ($folder in 'DesktopDirectory', 'Programs') {
        $directory = [Environment]::GetFolderPath(
            [Environment+SpecialFolder]$folder, [Environment+SpecialFolderOption]::DoNotVerify)
        Assert-LocalPath $directory
        if (-not $directory.StartsWith($Profile + '\', [StringComparison]::OrdinalIgnoreCase)) {
            throw "Expected $folder in the isolated runner profile."
        }
        $locations.links[$folder] = Join-Path $directory 'DEAD SPACE MOBILE.lnk'
        if (Test-Path -LiteralPath (Join-Path $directory 'Dead Space Legacy.lnk')) {
            throw 'An older product shortcut already exists.'
        }
    }
    $local = [Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData)
    Assert-LocalPath $local
    if (-not $local.StartsWith($Profile + '\', [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Expected LocalApplicationData in the isolated runner profile.'
    }
    $locations.default_roots = @((Join-Path $local 'Programs/DeadSpaceLegacy'), (Join-Path $local 'DeadSpaceLegacy/GameData'))
    foreach ($exe in $R51, $Candidate) {
        foreach ($name in 'vandal.marker', 'DeadSpace.ipa') {
            if (Test-Path -LiteralPath (Join-Path (Split-Path -Parent $exe) $name)) {
                throw 'An adjacent game resource would invalidate the EXE-only upgrade.'
            }
        }
    }
    foreach ($path in @($locations.product, $locations.uninstall) + $locations.machine_keys +
                      @($locations.links.Values) + $locations.default_roots) {
        if (Test-Path -LiteralPath $path) { throw "Expected a clean hosted runner at $path." }
    }
    $locations
}

function Read-RegisteredShell($Locations, [string]$Program, [string]$GameData, $Installed) {
    $product = Get-ItemProperty -LiteralPath $Locations.product
    $uninstall = Get-ItemProperty -LiteralPath $Locations.uninstall
    $launcher = Join-Path $Program 'DeadSpace Launcher.exe'
    $uninstaller = Join-Path $Program 'DeadSpace-Uninstall.exe'
    if ($product.ProgramRoot -ine $Program -or $product.GameDataRoot -ine $GameData -or
        $product.TextureTier -ne $Installed.texture_tier -or $product.TextureTiers -ne $Installed.texture_tier -or
        $product.Version -cne $Installed.version -or $uninstall.DisplayVersion -cne $Installed.version -or
        $uninstall.InstallLocation -ine $Program -or $uninstall.DisplayIcon -ine "$launcher,0" -or
        $uninstall.UninstallString -ine ('"{0}"' -f $uninstaller) -or $uninstall.NoModify -ne 1 -or $uninstall.NoRepair -ne 1 -or
        $uninstall.Publisher -cne 'SomJs' -or $uninstall.DisplayName -cne 'DEAD SPACE MOBILE R2' -or
        -not $Installed.desktop_shortcut -or -not $Installed.start_menu_shortcut) {
        throw 'Product registration or Programs and Features entry differs from the installed product.'
    }
    foreach ($path in $Locations.machine_keys + $Locations.default_roots) {
        if (Test-Path -LiteralPath $path) { throw "Installation escaped its declared per-user roots at $path." }
    }
    $links = [ordered]@{}
    $shell = New-Object -ComObject WScript.Shell
    try {
        foreach ($kind in $Locations.links.Keys) {
            $path = $Locations.links[$kind]
            Assert-LocalPath $path
            if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing $kind shell link." }
            $link = $shell.CreateShortcut($path)
            try {
                $icon, $index = $link.IconLocation -split ',(?=[^,]+$)', 2
                if ($link.TargetPath -ine $launcher -or $link.WorkingDirectory -ine $Program -or
                    $link.Arguments -or $icon.Trim() -ine $launcher -or -not $index -or $index.Trim() -ne '0') {
                    throw "Incorrect $kind shell link."
                }
                $links[$kind] = [ordered]@{ path = $path; sha256 = Digest $path; target = $link.TargetPath
                                           working_directory = $link.WorkingDirectory; icon = $link.IconLocation }
            } finally {
                [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($link)
            }
        }
    } finally {
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($shell)
    }
    [ordered]@{
        product_key = $Locations.product
        program_root = $product.ProgramRoot
        game_data_root = $product.GameDataRoot
        texture_tiers = $product.TextureTiers
        uninstall_key = $Locations.uninstall
        display_version = $uninstall.DisplayVersion
        uninstall_command = $uninstall.UninstallString
        links = $links
    }
}

function LauncherIniState([string]$Path) {
    $managedKeys = 'ipa', 'resource_profile', 'overlay_enabled', 'hd_text_language',
                   'advanced_lighting', 'native_inputs', 'native_hud', 'hd_textures'
    $managed = @{}
    $settings = @(foreach ($line in [IO.File]::ReadAllLines($Path)) {
        $separator = $line.IndexOf('=')
        if ($separator -gt 0 -and $managedKeys -contains $line.Substring(0, $separator).Trim()) {
            $key = $line.Substring(0, $separator).Trim()
            if ($managed.ContainsKey($key)) { throw "Duplicate launcher resource setting: $key" }
            $managed[$key] = $line.Substring($separator + 1)
        } else {
            $line
        }
    })
    $selected = [ordered]@{}
    foreach ($key in $managedKeys) {
        if ($managed.ContainsKey($key)) { $selected[$key] = $managed[$key] }
    }
    [ordered]@{ settings = $settings; resource_selection = $selected }
}

function Assert-Candidate($Installed) {
    if ($Installed.launcher_sha256 -ne $LauncherSha256 -or $Installed.runtime_sha256 -ne $RuntimeSha256) {
        throw 'Installed launcher or runtime differs from the candidate build.'
    }
}

$runnerTemp = (Resolve-Path -LiteralPath $env:RUNNER_TEMP).Path.TrimEnd('\')
$output = [IO.Path]::GetFullPath($OutputDirectory).TrimEnd('\')
Assert-LocalPath $output
Assert-LocalPath $CandidateInstaller
Assert-LocalPath $R51Installer
Assert-LocalPath $SourceDirectory
if (-not $output.StartsWith($runnerTemp + '\', [StringComparison]::OrdinalIgnoreCase) -or
    (Test-Path -LiteralPath $output)) {
    throw 'Expected a new output folder under RUNNER_TEMP.'
}
$CandidateInstaller = (Resolve-Path -LiteralPath $CandidateInstaller).Path
$R51Installer = (Resolve-Path -LiteralPath $R51Installer).Path
$SourceDirectory = (Resolve-Path -LiteralPath $SourceDirectory).Path
foreach ($inputPath in $CandidateInstaller, $R51Installer, $SourceDirectory) {
    if (-not $inputPath.StartsWith($runnerTemp + '\', [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Acceptance inputs must be on the isolated runner.'
    }
}
if ((Digest $CandidateInstaller) -ne $CandidateSha256) { throw 'Candidate installer SHA-256 mismatch.' }

$documents = [Environment]::GetFolderPath([Environment+SpecialFolder]::MyDocuments)
$profileDirectory = [IO.Path]::GetFullPath($env:USERPROFILE).TrimEnd('\')
if (-not $documents -or -not $documents.StartsWith($profileDirectory + '\', [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Expected the hosted runner Documents directory inside its profile.'
}
$projectDocuments = Join-Path $documents 'DeadSpaceLegacy'
Assert-LocalPath $projectDocuments
if (Test-Path -LiteralPath $projectDocuments) { throw 'Hosted runner Documents already contains project data.' }
$shellLocations = if ($RegisterShell) { Find-CleanShellLocations $profileDirectory $R51Installer $CandidateInstaller }

$evidence = Join-Path $output 'Evidence'
$null = New-Item -ItemType Directory -Path $evidence
$receipt = [ordered]@{
    status = 'running'
    scenario = 'Synthetic clean install and public R5.1 EXE-only upgrade'
    save_locations = @('Documents', 'Portable')
    run_id = $env:GITHUB_RUN_ID
    attempt = $env:GITHUB_RUN_ATTEMPT
    runner = $env:RUNNER_ENVIRONMENT
    windows = $os.Caption
    windows_build = $os.BuildNumber
    candidate_source_commit = $SourceCommit
    candidate_source_tree = $SourceTree
    candidate_installer_sha256 = $CandidateSha256
    release_r51_sha256 = 'c55353eddea92a6f3da2a209cdc276da48cfbf49b6e4916b3d32e3638028c0f8'
    game_resource = 'synthetic IPA and marker files generated on this runner'
    protected_saves = 'synthetic files in the three canonical slots'
    registration_requested = $RegisterShell.IsPresent
    registration_tested = $false
    gameplay_tested = $false
}
try {
    if ((Digest $R51Installer) -ne $receipt.release_r51_sha256) { throw 'Public R5.1 installer SHA-256 mismatch.' }

    $clean = Join-Path $output 'Clean'
    try {
        & (Join-Path $SourceDirectory 'tools/pc-installer/Test-Installer.ps1') -Installer $CandidateInstaller -Output $clean
        $receipt.clean_marker = Installed (Join-Path $clean 'Program') (Join-Path $clean 'GameData')
        $receipt.clean_ipa = Installed (Join-Path $clean 'Program-Ipa') (Join-Path $clean 'GameData-Ipa')
        Assert-Candidate $receipt.clean_marker
        Assert-Candidate $receipt.clean_ipa
        $receipt.clean_status = 'passed'
    } catch {
        $receipt.clean_status = 'failed'
        $receipt.clean_error = $_.Exception.Message
    } finally {
        foreach ($name in 'RESULT.json', 'install-marker.log', 'add-tier-2.log', 'upgrade.log',
                         'install-ipa.log', 'install-multiple.log') {
            $log = Join-Path $clean $name
            if (Test-Path -LiteralPath $log -PathType Leaf) {
                Copy-Item -LiteralPath $log -Destination (Join-Path $evidence ('Clean-' + $name))
            }
        }
    }

    $fixture = Join-Path $output 'upgrade-fixture.ipa'
    New-UpgradeIpa $fixture
    $fixtureSha = Digest $fixture
    (Get-Item -LiteralPath $fixture).IsReadOnly = $true
    $program = Join-Path $output 'Upgrade-Program'
    $gameData = Join-Path $output 'Upgrade-GameData'
    Invoke-SilentInstall $R51Installer $program $gameData (Join-Path $evidence 'R5.1.log') $fixture
    $receipt.installed_r51 = Installed $program $gameData
    if ($RegisterShell) { $receipt.registered_r51 = Read-RegisteredShell $shellLocations $program $gameData $receipt.installed_r51 }

    $active = Get-Content -LiteralPath (Join-Path $gameData 'active-resource.json') -Encoding UTF8 -Raw | ConvertFrom-Json
    if ($active.schema -ne 1 -or $active.content_id -notmatch '^[A-Za-z0-9][A-Za-z0-9._-]*$') {
        throw 'R5.1 did not record the synthetic resource selection.'
    }
    $installedIpa = Join-Path $gameData "marker-content/$($active.content_id)/payload/DeadSpace.ipa"
    if ((Digest $installedIpa) -ne $fixtureSha) { throw 'R5.1 imported different resource bytes.' }

    $config = Join-Path $projectDocuments 'config/pc'
    $slotPath = 'touchHLE_sandbox/com.ea.deadspace.bv/Documents/var'
    $documentsSlots = Join-Path $projectDocuments $slotPath
    $portableSlots = Join-Path (Join-Path $program 'UserData') $slotPath
    $null = New-Item -ItemType Directory -Path $documentsSlots, $portableSlots
    $launcherIni = Join-Path $config 'DeadSpace-Launcher.ini'
    $utf8 = [Text.UTF8Encoding]::new($false)
    $configFiles = [ordered]@{
        'DeadSpace-Keys.ini' = "# synthetic keys fixture" + [Environment]::NewLine
        'DeadSpace-Gamepad.ini' = "# synthetic gamepad fixture" + [Environment]::NewLine
        'DeadSpace-VisualCompat.ini' = "# synthetic visual fixture" + [Environment]::NewLine
        'overlay-style.json' = '{"fixture":"preserve"}'
    }
    if ($RegisterShell) {
        Assert-LocalPath $launcherIni
        if (-not (Test-Path -LiteralPath $launcherIni -PathType Leaf)) { throw 'Registered R5.1 did not seed the launcher INI.' }
        [IO.File]::AppendAllText($launcherIni, "pad_look_sensitivity=137`r`nci_synthetic_setting=preserve`r`n", $utf8)
        $iniBefore = LauncherIniState $launcherIni
        $iniBeforeSha = Digest $launcherIni
    } else {
        $null = New-Item -ItemType Directory -Path $config
        $configFiles['DeadSpace-Launcher.ini'] = "texture_scale=4" + [Environment]::NewLine
    }
    foreach ($file in $configFiles.Keys) { [IO.File]::WriteAllText((Join-Path $config $file), $configFiles[$file], $utf8) }
    $saveFiles = 'AchievementsSave.sb', 'Core.sb', 'settings.sb'
    foreach ($slot in 0..2) {
        foreach ($kind in 'CheckpointSave', 'LevelSave', 'SurvivalSave') {
            $saveFiles += '{0:D2}_{1}.sb' -f $slot, $kind
        }
    }
    foreach ($file in $saveFiles) {
        [IO.File]::WriteAllText((Join-Path $documentsSlots $file), "synthetic Documents $file", $utf8)
        [IO.File]::WriteAllText((Join-Path $portableSlots $file), "synthetic Portable $file", $utf8)
    }
    $sentinel = Join-Path $program 'ci-unknown-program-file.txt'
    [IO.File]::WriteAllText($sentinel, 'keep this synthetic file', $utf8)
    $unknownSha = Digest $sentinel
    $before = [ordered]@{ config = Snapshot $config; documents_saves = Snapshot $documentsSlots
                         portable_saves = Snapshot $portableSlots; game_data = Snapshot $gameData }

    Invoke-SilentInstall $CandidateInstaller $program $gameData (Join-Path $evidence 'R6-upgrade.log') '' -UseRegisteredRoots:$RegisterShell
    $receipt.installed_r6 = Installed $program $gameData
    Assert-Candidate $receipt.installed_r6
    $after = [ordered]@{ config = Snapshot $config; documents_saves = Snapshot $documentsSlots
                        portable_saves = Snapshot $portableSlots; game_data = Snapshot $gameData }
    if ($RegisterShell) {
        $iniAfter = LauncherIniState $launcherIni
        if (($iniBefore | ConvertTo-Json -Depth 5 -Compress) -cne ($iniAfter | ConvertTo-Json -Depth 5 -Compress) -or
            $iniAfter.resource_selection.ipa -ine $installedIpa -or
            $iniAfter.resource_selection.resource_profile -cne $active.profile) {
            throw 'Registered upgrade changed launcher settings or selected a different resource.'
        }
        $receipt.launcher_ini = [ordered]@{ before_sha256 = $iniBeforeSha; after_sha256 = Digest $launcherIni
                                           settings_and_resource_selection_preserved = $true }
        $before.config.Remove('DeadSpace-Launcher.ini')
        $after.config.Remove('DeadSpace-Launcher.ini')
        $receipt.registered_r6 = Read-RegisteredShell $shellLocations $program $gameData $receipt.installed_r6
        if ($receipt.registered_r6.display_version -ceq $receipt.registered_r51.display_version) {
            throw 'The registered upgrade did not update DisplayVersion.'
        }
        $receipt.upgrade_roots_from_hkcu = $true
        $receipt.registration_tested = $true
    }
    $unchanged = ($before | ConvertTo-Json -Depth 6 -Compress) -ceq ($after | ConvertTo-Json -Depth 6 -Compress)
    if (-not $unchanged -or (Digest $installedIpa) -ne $fixtureSha -or
        (Digest $fixture) -ne $fixtureSha -or (Digest $sentinel) -ne $unknownSha) {
        throw 'Overlay upgrade changed synthetic protected bytes.'
    }
    $receipt.protected_files_sha256 = $after
    $receipt.synthetic_ipa_sha256 = $fixtureSha
    $receipt.overlay_status = 'passed'

    $runtime = Join-Path $program 'Game/touchHLE.exe'
    $stdout = Join-Path $evidence 'runtime-help.out'
    $stderr = Join-Path $evidence 'runtime-help.err'
    $probe = @'
import os
from pathlib import Path
import subprocess
import sys

runtime, user_data, stdout, stderr = map(Path, sys.argv[1:])
user_data.mkdir()
with stdout.open("xb") as out, stderr.open("xb") as err:
    result = subprocess.run(
        [str(runtime), "--help"], cwd=runtime.parent,
        env=dict(os.environ, TOUCHHLE_USER_DATA_DIR=str(user_data)),
        stdout=out, stderr=err, timeout=60, creationflags=subprocess.CREATE_NO_WINDOW,
    )
if result.returncode:
    print(f"Installed runtime --help exited with code {result.returncode}", file=sys.stderr)
    sys.exit(1)
'@
    $probe | & python - $runtime (Join-Path $output 'Runtime-Help-Data') $stdout $stderr
    if ($LASTEXITCODE -ne 0) { throw 'Installed runtime help probe failed. See runtime-help.err.' }
    if (-not (Select-String -LiteralPath $stdout, $stderr -SimpleMatch 'Usage:' -Quiet)) {
        throw 'Installed runtime did not show its native CLI help.'
    }
    $receipt.native_help = 'passed'
    if ($receipt.clean_status -ne 'passed') { throw $receipt.clean_error }
    $receipt.status = 'passed'
} catch {
    $receipt.status = 'failed'
    $receipt.error = $_.Exception.Message
    if (-not $receipt.overlay_status) { $receipt.overlay_status = 'failed' }
    throw
} finally {
    $receipt | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $evidence 'CI-ACCEPTANCE.json')
}
