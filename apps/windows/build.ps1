param(
    [ValidateSet("win-x64", "win-arm64")]
    [string]$Rid = "win-x64",
    [switch]$SkipNative
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$rustTarget = if ($Rid -eq "win-arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
$publishDir = Join-Path $PSScriptRoot "LiteMD\bin\publish\$Rid"

function Invoke-Checked {
    param([string]$Label, [scriptblock]$Command)
    Write-Host "==> $Label"
    & $Command
    if ($LASTEXITCODE -ne 0) {
        throw "$Label failed with exit code $LASTEXITCODE"
    }
}

Push-Location $root
try {
    if (-not $SkipNative) {
        if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
            throw "cargo was not found. Install Rust stable and the $rustTarget target first."
        }
        Invoke-Checked "Building litemd-ffi for $rustTarget" {
            cargo build -p litemd-ffi --release --target $rustTarget
        }
    }

    $dll = Join-Path $root "target\$rustTarget\release\litemd_ffi.dll"
    if (-not (Test-Path $dll)) {
        throw "Native library not found: $dll. Run without -SkipNative after installing the Rust target."
    }

    if (-not (Get-Command dotnet -ErrorAction SilentlyContinue)) {
        throw "dotnet was not found. Install the .NET 8 SDK first."
    }
    Invoke-Checked "Publishing LiteMD ($Rid)" {
        dotnet publish apps/windows/LiteMD/LiteMD.csproj `
            -c Release `
            -r $Rid `
            --self-contained true `
            -p:WindowsPackageType=None `
            -p:WindowsAppSDKSelfContained=true `
            -p:EnableWindowsTargeting=true `
            -o $publishDir
    }

    Copy-Item $dll (Join-Path $publishDir "litemd_ffi.dll") -Force
    Write-Host "Published to $publishDir"

    $cargoToml = Get-Content (Join-Path $root "Cargo.toml") -Raw
    if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
        throw "Unable to read the workspace version from Cargo.toml."
    }
    $version = $Matches[1]

    $iscc = $null
    $command = Get-Command iscc -ErrorAction SilentlyContinue
    if ($command) {
        $iscc = $command.Source
    }
    if (-not $iscc) {
        $candidates = @()
        foreach ($base in @(${env:ProgramFiles(x86)}, $env:ProgramFiles)) {
            if ($base) {
                $candidates += Join-Path $base "Inno Setup 6\ISCC.exe"
            }
        }
        foreach ($candidate in $candidates) {
            if (Test-Path $candidate) {
                $iscc = $candidate
                break
            }
        }
    }
    if (-not $iscc) {
        throw "Inno Setup 6 (ISCC.exe) was not found. Install Inno Setup 6 from https://jrsoftware.org/isdl.php"
    }

    Invoke-Checked "Building installer ($Rid)" {
        & $iscc "/DMyArch=$Rid" "/DMyVersion=$version" (Join-Path $root "apps\windows\installer.iss")
    }
    $installer = Join-Path $root "apps\windows\dist\LiteMD-$version-$Rid-setup.exe"
    if (-not (Test-Path $installer)) {
        throw "Installer was not created: $installer"
    }
    Write-Host "Installer: $installer"
}
finally {
    Pop-Location
}
