# From a clean checkout. Requires NSIS, Rust MSVC, JDK 21, and the Android SDK/NDK.
param(
    [string]$Makensis = 'makensis.exe',
    [switch]$WindowsOnly
)
$ErrorActionPreference = 'Stop'
$root=Split-Path $PSScriptRoot -Parent
$version=(Get-Content -LiteralPath "$root\release-version.txt" -Raw).Trim()
if ($version -notmatch '^(?<base>[0-9]+\.[0-9]+\.[0-9]+)(?:-preview\.(?<round>[1-9][0-9]{0,3}))?$') {
    throw 'Invalid release-version.txt (expected X.Y.Z or X.Y.Z-preview.N).'
}
$base=$Matches.base
$round=if($Matches.round){[int]$Matches.round}else{0}
$fileVersion="$base.$round"
$nsis=(Get-Command $Makensis -ErrorAction Stop).Source
$cargo=if(Test-Path -LiteralPath "$HOME\.cargo\bin\cargo.exe"){"$HOME\.cargo\bin\cargo.exe"}else{'cargo.exe'}
$prior=$env:RUSTUP_HOME
Push-Location -LiteralPath $root
try {
    if (Test-Path -LiteralPath '.qa\rustup\toolchains') {
        $env:RUSTUP_HOME="$root\.qa\rustup"
    }
    [void][IO.Directory]::CreateDirectory("$root\dist")
    & $cargo build --locked --release
    if($LASTEXITCODE -ne 0){throw 'Windows release build failed.'}
    & $nsis /INPUTCHARSET UTF8 "/DVERSION=$version" "/DFILE_VERSION=$fileVersion" installer.nsi
    if($LASTEXITCODE -ne 0){throw 'NSIS failed to build the Windows installer.'}
    $assets=@("dist\Linkloom-Setup-$version-x64.exe")
    # Preview 15 only recognizes the old asset name. One transition release
    # includes an identical binary so built-in updates keep working.
    if($version -eq '0.7.0-preview.16'){
        $legacy="dist\AISlope-Setup-$version-x64.exe"
        Copy-Item -LiteralPath $assets[0] -Destination $legacy -Force
        $assets+=@($legacy)
    }
    if(!$WindowsOnly){
        $android=@{Version=$base}
        if($round){$android.Preview=$true;$android.PreviewRound=$round}
        .\android\build.ps1 @android
        .\android\build.ps1 @android -SkipRust -Abi arm64-v8a
        $suffix=if($round){"-preview.$round"}else{''}
        $assets+=@("dist\Linkloom-Android-$base$suffix.apk","dist\Linkloom-Android-$base-arm64-v8a$suffix.apk")
    }
    $assets | ForEach-Object {
        $path=Get-Item -LiteralPath $_
        $hash=Get-FileHash -LiteralPath $path.FullName -Algorithm SHA256
        '{0}  {1}' -f $hash.Hash.ToLowerInvariant(),$path.Name
    } | Set-Content -LiteralPath "dist\SHA256SUMS-Linkloom-$version.txt" -Encoding ASCII
    Get-Item -LiteralPath $assets
} finally {
    $env:RUSTUP_HOME=$prior
    Pop-Location
}
