[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$SourceDirectory,
    [Parameter(Mandatory = $true)][string]$OutputDirectory,
    [switch]$RegisterShell
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:RUNNER_ARCH -ne 'X64' -or
    -not [Environment]::Is64BitProcess -or $PSVersionTable.PSVersion.Major -ne 5) {
    throw 'Use Windows PowerShell 5 on a GitHub-hosted Windows x64 runner.'
}
$runnerTemp = (Resolve-Path -LiteralPath $env:RUNNER_TEMP).Path.TrimEnd('\')
$source = (Resolve-Path -LiteralPath $SourceDirectory).Path
$output = [IO.Path]::GetFullPath($OutputDirectory)
if (-not $source.StartsWith($runnerTemp + '\', [StringComparison]::OrdinalIgnoreCase) -or
    -not $output.StartsWith($runnerTemp + '\', [StringComparison]::OrdinalIgnoreCase) -or
    (Test-Path -LiteralPath $output)) {
    throw 'Use an isolated source tree and a new test directory under RUNNER_TEMP.'
}

$leaf = 'R6-WinX86-Hosted-f4f4c42b'
$r51Sha = 'c55353eddea92a6f3da2a209cdc276da48cfbf49b6e4916b3d32e3638028c0f8'
$evidence = Join-Path $output 'Evidence'
$null = New-Item -ItemType Directory -Path $evidence
$r51 = Join-Path $output 'Public-R5.1.exe'
$uri = 'https://github.com/SomJsA/HyperHLE_ds_compat-pc/releases/download/20261125-r5.1/DEAD-SPACE-MOBILE-PC-Installer-20261125-R5.1.exe'
$receipt = [ordered]@{
    status = 'running'
    github_source_commit = $env:GITHUB_SHA
    run_id = $env:GITHUB_RUN_ID
    attempt = $env:GITHUB_RUN_ATTEMPT
    r6_source_commit = $env:R6_SOURCE_COMMIT
    source_tree = $env:R6_SOURCE_TREE
    official_r51_sha256 = $r51Sha
    registered_install_requested = $RegisterShell.IsPresent
}

function EmbeddedSha([Reflection.Assembly]$Assembly, [string]$Name) {
    $resource = $Assembly.GetManifestResourceStream($Name)
    if (-not $resource) { throw "Required installer resource is missing: $Name" }
    $crypto = [Security.Cryptography.SHA256]::Create()
    try { return ([BitConverter]::ToString($crypto.ComputeHash($resource))).Replace('-', '').ToLowerInvariant() }
    finally { $resource.Dispose(); $crypto.Dispose() }
}

try {
    Invoke-WebRequest -UseBasicParsing -Uri $uri -OutFile $r51 -TimeoutSec 300
    if ((Get-FileHash -LiteralPath $r51 -Algorithm SHA256).Hash -ne $r51Sha) {
        throw 'Public R5.1 installer SHA-256 mismatch.'
    }
    if ((Get-Item -LiteralPath $r51).Length -ne 95428096) { throw 'Public R5.1 installer size mismatch.' }
    $zipPath = Join-Path $output 'Public-R5.1-Program.zip'
    $zip = ([Reflection.Assembly]::ReflectionOnlyLoadFrom($r51)).GetManifestResourceStream('DeadSpaceInstaller.Program.zip')
    if (-not $zip) { throw 'Public R5.1 Program ZIP resource was not found.' }
    try {
        $target = [IO.File]::Open($zipPath, [IO.FileMode]::CreateNew)
        try { $zip.CopyTo($target) } finally { $target.Dispose() }
    } finally { $zip.Dispose() }

    $builtLauncher = Join-Path $output 'Launcher'
    & (Join-Path $source 'tools/pc-runtime/Build-Launcher.ps1') -OutputDirectory $builtLauncher | Out-Null
    $launcher = Join-Path $builtLauncher 'DeadSpace Launcher.exe'
    $native = Join-Path $source 'target/x86_64-pc-windows-msvc/release/touchHLE.exe'
    $pdb = Join-Path $source 'target/x86_64-pc-windows-msvc/release/touchHLE.pdb'
    $program = Join-Path $output 'Program'
    & python (Join-Path $PSScriptRoot 'Stage-HostedR6.py') --repo $source --public-zip $zipPath --launcher $launcher `
        --native $native --pdb $pdb --output $program --evidence $evidence
    if ($LASTEXITCODE -ne 0) { throw 'Lean program staging failed.' }
    $stage = Get-Content -LiteralPath (Join-Path $evidence 'STAGE-VERIFIED.json') -Raw | ConvertFrom-Json
    if ($stage.native_implementation_commit -cne $receipt.r6_source_commit -or $stage.source_tree -cne $receipt.source_tree) {
        throw 'Staging provenance does not match the pinned R6 checkout.'
    }
    $receipt.runtime_implementation_commit = $stage.native_implementation_commit
    $receipt.launcher_implementation_commit = $stage.launcher_implementation_commit
    $receipt.installer_implementation_commit = $stage.installer_implementation_commit
    $receipt.diagnostic_map_implementation_commit = $stage.diagnostic_map_implementation_commit

    $installerDirectory = Join-Path $output 'Installer'
    & (Join-Path $source 'tools/pc-installer/Build-Installer.ps1') -ProgramDirectory $program `
        -ReleaseLabel $leaf -OutputDirectory $installerDirectory | Out-Null
    $installer = Join-Path $installerDirectory "DEAD-SPACE-MOBILE-PC-Installer-20261115-$leaf.exe"
    $embedded = Join-Path $installerDirectory 'embedded-check.txt'
    if (-not (Select-String -LiteralPath $embedded -SimpleMatch 'PASS embedded program ZIP entries=80' -Quiet)) {
        throw 'Embedded program did not confirm all 80 files.'
    }
    $installerImage = [Reflection.Assembly]::ReflectionOnlyLoadFrom($installer)
    if ($installerImage.GetName().ProcessorArchitecture -ne 'Amd64') { throw 'Installer must be native-hosted x64.' }
    $receipt.embedded_zip_sha256 = EmbeddedSha $installerImage 'DeadSpaceInstaller.Program.zip'
    $receipt.embedded_uninstaller_sha256 = EmbeddedSha $installerImage 'DeadSpaceInstaller.Uninstall.exe'
    if ($receipt.embedded_zip_sha256 -ne (Get-FileHash -LiteralPath (Join-Path $installerDirectory 'program-payload.zip')).Hash -or
        $receipt.embedded_uninstaller_sha256 -ne (Get-FileHash -LiteralPath (Join-Path $installerDirectory 'DeadSpace-Uninstall.exe')).Hash) {
        throw 'Compiled installer resources differ from the staged ZIP or uninstaller.'
    }
    Copy-Item -LiteralPath $embedded -Destination (Join-Path $evidence 'embedded-check.log')
    $receipt.installer_sha256 = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash.ToLowerInvariant()
    $receipt.installer_bytes = (Get-Item -LiteralPath $installer).Length
    $receipt.launcher_sha256 = $stage.launcher_sha256
    $receipt.runtime_sha256 = $stage.runtime_sha256
    $receipt.native_pdb_sha256 = $stage.native_pdb_sha256
    $receipt.program_files = $stage.program_files

    & (Join-Path $PSScriptRoot 'Invoke-HostedUpgradeAcceptance.ps1') -CandidateInstaller $installer `
        -CandidateSha256 $receipt.installer_sha256 -LauncherSha256 $stage.launcher_sha256 -RuntimeSha256 $stage.runtime_sha256 `
        -SourceCommit $receipt.r6_source_commit -SourceTree $receipt.source_tree `
        -SourceDirectory $source -R51Installer $r51 `
        -OutputDirectory (Join-Path $output 'Acceptance') -RegisterShell:$RegisterShell
    $receipt.status = 'passed'
} catch {
    $receipt.status = 'failed'
    $receipt.error = $_.Exception.Message
    throw
} finally {
    $receipt | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $evidence 'HOSTED-BUILD.json') -Encoding UTF8
}
