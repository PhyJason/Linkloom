# Windows; PowerShell 5.1+, JDK 21, Android SDK 35 / Build Tools 36.0.0.
# -SkipRust packages existing release .so files. This signs TEST builds only.
# -Abi optionally builds a smaller device-specific APK; default includes all three ABIs.
param(
    [switch]$SkipRust,
    [ValidateSet('universal','arm64-v8a','armeabi-v7a','x86_64')]
    [string]$Abi = 'universal'
)
$ErrorActionPreference = 'Stop'

function Run([string]$exe, [string[]]$params) {
    & $exe @params
    if ($LASTEXITCODE -ne 0) { throw "$exe failed (exit $LASTEXITCODE)." }
}

$root = Split-Path $PSScriptRoot -Parent
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { $env:ANDROID_SDK_ROOT }
$bt = "$sdk\build-tools\36.0.0"
$ndk = "$sdk\ndk\28.2.13676358\toolchains\llvm\prebuilt\windows-x86_64\bin"
$api = "$sdk\platforms\android-35\android.jar"
$jdk = "$env:JAVA_HOME\bin"
$src = "$PSScriptRoot\app\src\main"
# An isolated scratch folder avoids stale .class / dex entries and recursive deletes.
$work = Join-Path $PSScriptRoot ("build\" + [guid]::NewGuid().ToString('N'))
$dist = "$root\dist"
$abiSuffix = if ($Abi -eq 'universal') { '' } else { '-' + $Abi.ToLowerInvariant() }
$apk = "$dist\Linkloom-Android-0.6.1$abiSuffix.apk"
$key = "$root\.qa\android-test.keystore"
$passwordFile = "$root\.qa\android-test.dpapi"
$targets = [ordered]@{
    'aarch64-linux-android' = 'arm64-v8a'
    'x86_64-linux-android' = 'x86_64'
    'armv7-linux-androideabi' = 'armeabi-v7a'
}
if ($Abi -ne 'universal') {
    $target = @($targets.Keys | Where-Object { $targets[$_] -eq $Abi })[0]
    $targets = [ordered]@{ $target = $targets[$target] }
}
$androidClang = @{
    'aarch64-linux-android' = 'aarch64-linux-android26'
    'x86_64-linux-android' = 'x86_64-linux-android26'
    'armv7-linux-androideabi' = 'armv7a-linux-androideabi26'
}
$saved = @{}
foreach ($name in @('RUSTFLAGS','RUSTUP_HOME','LINKLOOM_TEST_PASS') +
        @($targets.Keys | ForEach-Object {
            'CARGO_TARGET_' + $_.ToUpperInvariant().Replace('-','_') + '_LINKER'
            $suffix = $_.Replace('-','_')
            "CC_$suffix"; "AR_$suffix"; "CFLAGS_$suffix"
        })) {
    $saved[$name] = [Environment]::GetEnvironmentVariable($name)
}
Push-Location -LiteralPath $PSScriptRoot
try {
    foreach ($folder in @("$work\gen","$work\classes","$work\dex","$root\.qa",$dist)) {
        [void][IO.Directory]::CreateDirectory($folder)
    }
    if (!$SkipRust) {
        if (Test-Path -LiteralPath "$root\.qa\rustup\toolchains") { $env:RUSTUP_HOME = "$root\.qa\rustup" }
        $cargo = if (Test-Path -LiteralPath "$HOME\.cargo\bin\cargo.exe") { "$HOME\.cargo\bin\cargo.exe" } else { 'cargo.exe' }
        foreach ($target in $targets.Keys) {
            $suffix = $target.Replace('-','_')
            [Environment]::SetEnvironmentVariable("CARGO_TARGET_$($suffix.ToUpperInvariant())_LINKER", "$ndk\$($androidClang[$target])-clang.cmd")
            [Environment]::SetEnvironmentVariable("CC_$suffix", "$ndk\clang.exe")
            [Environment]::SetEnvironmentVariable("AR_$suffix", "$ndk\llvm-ar.exe")
            [Environment]::SetEnvironmentVariable("CFLAGS_$suffix", "--target=$($androidClang[$target])")
        }
        $env:RUSTFLAGS = '-Clink-arg=-Wl,-z,max-page-size=16384'
        $build = @('build','--locked','--release','--manifest-path','native/Cargo.toml','--target-dir','native/target')
        foreach ($target in $targets.Keys) { $build += @('--target',$target) }
        Run $cargo $build
    }
    foreach ($target in $targets.Keys) {
        $folder = "$work\lib\" + $targets[$target]
        [void][IO.Directory]::CreateDirectory($folder)
        $so = "$PSScriptRoot\native\target\$target\release\liblinkloom.so"
        $symbols = Run "$ndk\llvm-nm.exe" @('-D','--defined-only',$so)
        if (!($symbols -match 'Java_app_linkloom_BridgeService_nativeInit|JNI_OnLoad')) {
            throw "Missing JNI bridge for $target; rebuild without -SkipRust."
        }
        Copy-Item -LiteralPath $so -Destination $folder
    }

    Run "$bt\aapt2.exe" @('compile','--dir',"$src\res",'-o',"$work\res.zip")
    Run "$bt\aapt2.exe" @('link','-I',$api,'--manifest',"$src\AndroidManifest.xml",'--java',"$work\gen",'-o',"$work\base.apk","$work\res.zip")
    $sources = @(Get-ChildItem -LiteralPath "$src\java","$work\gen" -Recurse -File -Filter '*.java' | ForEach-Object FullName)
    Run "$jdk\javac.exe" (@('--release','17','-encoding','UTF-8','-classpath',$api,'-d',"$work\classes") + $sources)
    Run "$jdk\jar.exe" @('--create','--file',"$work\classes.jar",'-C',"$work\classes",'.')
    Run "$jdk\java.exe" @('-cp',"$bt\lib\d8.jar",'com.android.tools.r8.D8','--release','--min-api','26','--lib',$api,'--output',"$work\dex","$work\classes.jar")
    Run "$jdk\jar.exe" @('--update','--no-compress','--file',"$work\base.apk",'-C',"$work\dex",'classes.dex','-C',$work,'lib')
    Run "$bt\zipalign.exe" @('-P','16','4',"$work\base.apk","$work\aligned.apk")

    # Project-only test identity. DPAPI binds the passphrase to this Windows user.
    if (!(Test-Path -LiteralPath $key)) {
        $env:LINKLOOM_TEST_PASS = [guid]::NewGuid().ToString('N') + [guid]::NewGuid().ToString('N')
        ConvertTo-SecureString $env:LINKLOOM_TEST_PASS -AsPlainText -Force | ConvertFrom-SecureString |
            Set-Content -LiteralPath $passwordFile -Encoding ASCII
        Run "$jdk\keytool.exe" @('-genkeypair','-storetype','PKCS12','-keystore',$key,'-alias','linkloom-test',
            '-storepass:env','LINKLOOM_TEST_PASS','-keypass:env','LINKLOOM_TEST_PASS','-keyalg','RSA',
            '-keysize','3072','-validity','10000','-dname','CN=Linkloom Local Test','-noprompt')
    } else {
        $secure = Get-Content -LiteralPath $passwordFile | ConvertTo-SecureString
        $env:LINKLOOM_TEST_PASS = [pscredential]::new('linkloom-test',$secure).GetNetworkCredential().Password
    }
    $signer = @('-jar',"$bt\lib\apksigner.jar")
    Run "$jdk\java.exe" ($signer + @('sign','--ks',$key,'--ks-key-alias','linkloom-test','--ks-pass','env:LINKLOOM_TEST_PASS',
        '--v4-signing-enabled','false','--out',"$work\signed.apk","$work\aligned.apk"))
    Run "$jdk\java.exe" ($signer + @('verify','--verbose',"$work\signed.apk"))
    Run "$bt\zipalign.exe" @('-c','-P','16','4',"$work\signed.apk")
    Copy-Item -LiteralPath "$work\signed.apk" -Destination $apk -Force
    Get-FileHash -LiteralPath $apk -Algorithm SHA256
} finally {
    foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name,$saved[$name]) }
    Pop-Location
}
