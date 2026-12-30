param(
    [ValidateSet('build','test','check','run','fmt','clippy')][string]$Action = 'build',
    [switch]$Release,
    [switch]$UpdateLock,
    [switch]$Offline,
    [switch]$FixFormat,
    [string]$BuildRoot = $PSScriptRoot,
    [string]$Toolchain = '',
    [string]$VsDevCmd = '',
    [string[]]$CargoArgs = @()
)
$ErrorActionPreference='Stop'
$BuildRoot = [IO.Path]::GetFullPath($BuildRoot)
if (!$Toolchain) {
    $Toolchain = Split-Path -Parent (& rustup which cargo)
}
if (!$VsDevCmd) {
    $finder = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
    $install = & $finder -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (!$install) { throw '请安装 Visual Studio 的 C++ 桌面开发工具，或传入 -VsDevCmd 路径。' }
    $VsDevCmd = Join-Path $install 'Common7\Tools\VsDevCmd.bat'
}
$originalEnvironment = [Environment]::GetEnvironmentVariables('Process')
try {
$processDirectories = @{
    CARGO_HOME = Join-Path $BuildRoot 'cargo'
    CARGO_TARGET_DIR = Join-Path $BuildRoot 'target'
    TEMP = Join-Path $BuildRoot 'tmp'
    TMP = Join-Path $BuildRoot 'tmp'
}
foreach ($name in $processDirectories.Keys) {
    [Environment]::SetEnvironmentVariable($name, $processDirectories[$name], 'Process')
}
New-Item -ItemType Directory -Force -Path $env:TEMP,$env:CARGO_HOME,$env:CARGO_TARGET_DIR | Out-Null
$shellEnv=& cmd.exe /d /s /c "`"$VsDevCmd`" -no_logo -arch=x64 -host_arch=x64 >nul && set"
if ($LASTEXITCODE -ne 0) { throw "Failed to load MSVC environment from $VsDevCmd." }
foreach ($entry in $shellEnv) {
    if($entry -match '^([^=]+)=(.*)$') { [Environment]::SetEnvironmentVariable($Matches[1],$Matches[2],'Process') }
}
foreach ($name in $processDirectories.Keys) {
    $directory = $processDirectories[$name]
    [Environment]::SetEnvironmentVariable($name, $directory, 'Process')
}
$env:RUSTC = Join-Path $Toolchain 'rustc.exe'
$env:RUSTDOC = Join-Path $Toolchain 'rustdoc.exe'
$env:Path = $Toolchain + ';' + $env:Path
if ($Release) {
    $repoRoot = Split-Path -Parent $PSScriptRoot
    $toolchainRoot = Split-Path -Parent (Split-Path -Parent $Toolchain)
    $sep = [string][char]0x1f
    $remaps = @(
        "--remap-path-prefix=$PSScriptRoot=rust-timeline",
        "--remap-path-prefix=$repoRoot=workspace",
        "--remap-path-prefix=$BuildRoot=build",
        "--remap-path-prefix=$toolchainRoot=rust",
        "-C",
        "link-arg=/PDBALTPATH:%_PDB%"
    )
    if ($env:USERPROFILE) {
        $remaps += "--remap-path-prefix=$($env:USERPROFILE)=user"
    }
    $encoded = $remaps -join $sep
    $env:CARGO_ENCODED_RUSTFLAGS = if ($env:CARGO_ENCODED_RUSTFLAGS) {
        "$($env:CARGO_ENCODED_RUSTFLAGS)$sep$encoded"
    } else {
        $encoded
    }
    $trimFlag = "/d1trimfile:$BuildRoot\"
    $env:CL = if ($env:CL) { "$($env:CL) $trimFlag" } else { $trimFlag }
    $env:CFLAGS = if ($env:CFLAGS) { "$($env:CFLAGS) $trimFlag" } else { $trimFlag }
    $env:CXXFLAGS = if ($env:CXXFLAGS) { "$($env:CXXFLAGS) $trimFlag" } else { $trimFlag }
}
Push-Location -LiteralPath $PSScriptRoot
try {
    $argsList = @($Action)
    if ($Action -eq 'fmt') {
        if (!$FixFormat) { $argsList += '--check' }
    } else {
        if ($Release) { $argsList += '--release' }
        if (!$UpdateLock) { $argsList += '--locked' }
        if ($Offline) { $argsList += '--offline' }
    }
    & (Join-Path $Toolchain 'cargo.exe') @argsList @CargoArgs
    $status = $LASTEXITCODE
} finally {
    Pop-Location
}
} finally {
    $currentEnvironment = [Environment]::GetEnvironmentVariables('Process')
    foreach ($name in $currentEnvironment.Keys) {
        if (!$originalEnvironment.Contains($name)) {
            [Environment]::SetEnvironmentVariable($name, $null, 'Process')
        }
    }
    foreach ($name in $originalEnvironment.Keys) {
        if ($currentEnvironment[$name] -cne $originalEnvironment[$name]) {
            [Environment]::SetEnvironmentVariable($name, $originalEnvironment[$name], 'Process')
        }
    }
}
exit $status
