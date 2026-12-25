param([switch]$SkipTests, [switch]$Phone)

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

function Invoke-Step([string]$Name, [scriptblock]$Command) {
    Write-Host "== $Name"
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$Name failed" }
}

foreach ($tool in 'cargo', 'cmake', 'python', 'npx') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool is not installed or not on PATH" }
}

if (-not $env:VULKAN_SDK -or -not (Test-Path "$env:VULKAN_SDK/Bin/glslc.exe")) { throw 'The Vulkan SDK was not found; install it and set VULKAN_SDK' }
$loader = "$env:SystemRoot/System32/vulkan-1.dll"
if (-not (Test-Path $loader)) { throw 'vulkan-1.dll was not found; install the Vulkan runtime' }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }

if (-not $SkipTests) {
    Invoke-Step 'Tests' { cargo test --workspace --locked }
}
Invoke-Step 'Licences' { python scripts/third_party.py src-tauri/THIRD-PARTY.txt }
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$roots = & $vswhere -products * -property installationPath
$crt = $roots | ForEach-Object { Get-ChildItem "$_\VC\Redist\MSVC\14.*\x64\Microsoft.VC*.CRT" -Directory -ErrorAction SilentlyContinue } |
    Sort-Object { [version]$_.Parent.Parent.Name } | Select-Object -Last 1
if (-not $crt) { throw 'The Visual C++ runtime files were not found; install the C++ build tools' }
New-Item -ItemType Directory -Force src-tauri/runtime | Out-Null
'msvcp140', 'msvcp140_1', 'vcruntime140', 'vcruntime140_1' | ForEach-Object { Copy-Item "$($crt.FullName)\$_.dll" src-tauri/runtime/ }
Copy-Item $loader src-tauri/runtime/

Invoke-Step 'Installer' { npx --yes '@tauri-apps/cli@2' build -- --locked }

New-Item -ItemType Directory -Force dist | Out-Null
$setup = Get-ChildItem $target/release/bundle/nsis/*-setup.exe | Sort-Object LastWriteTime | Select-Object -Last 1
Copy-Item $setup.FullName dist/
$file = Join-Path dist $setup.Name
(Get-FileHash $file -Algorithm SHA256).Hash.ToLower() + "  $($setup.Name)" | Out-File "$file.sha256" -Encoding ascii
Write-Host ("Done: {0} ({1:N1} MB)" -f $file, ($setup.Length / 1MB))

if ($Phone) {
    Push-Location mobile
    try {
        if (-not $SkipTests) {
            Invoke-Step 'Phone app checks' { flutter analyze }
            Invoke-Step 'Phone app tests' { flutter test }
        }
        Invoke-Step 'Phone app' { flutter build apk --release --target-platform 'android-arm,android-arm64' }
    } finally { Pop-Location }
    $version = (Select-String -Path mobile/pubspec.yaml -Pattern '^version:\s*([\d.]+)').Matches[0].Groups[1].Value
    $apk = "dist/Nova-$version.apk"
    Copy-Item mobile/build/app/outputs/flutter-apk/app-release.apk $apk
    (Get-FileHash $apk -Algorithm SHA256).Hash.ToLower() + "  Nova-$version.apk" | Out-File "$apk.sha256" -Encoding ascii
    Write-Host ("Done: {0} ({1:N1} MB)" -f $apk, ((Get-Item $apk).Length / 1MB))
}
