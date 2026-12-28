# Instrumentation runs only on a disposable emulator, never on a physical device.
param(
    [Parameter(Mandatory)][ValidatePattern('^emulator-[0-9]+$')][string]$Serial,
    [Parameter(Mandatory)][string]$Apk
)
$ErrorActionPreference='Stop'
function Run([string]$Exe,[string[]]$Arguments) {
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Exe failed (exit $LASTEXITCODE)." }
}

$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { $env:ANDROID_SDK_ROOT }
$tools = Join-Path $sdk 'build-tools\36.0.0'
$api = Join-Path $sdk 'platforms\android-35\android.jar'
$adb = Join-Path $sdk 'platform-tools\adb.exe'
$java = Join-Path $env:JAVA_HOME 'bin'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot\..\..").Path
$app = (Resolve-Path -LiteralPath $Apk).Path
$emulator = Run $adb @('-s',$Serial,'shell','getprop','ro.kernel.qemu')
if ("$emulator".Trim() -ne '1') { throw 'Select a disposable Android emulator.' }
$work = Join-Path $root ('.qa\touchpad-ui-' + [guid]::NewGuid().ToString('N'))
foreach ($folder in @($work,"$work\classes","$work\dex")) {
    [void][IO.Directory]::CreateDirectory($folder)
}
$xml = @'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="app.linkloom.qa">
  <uses-sdk android:minSdkVersion="35" android:targetSdkVersion="35" />
  <application android:label="Linkloom isolated QA" />
  <instrumentation android:name=".TouchpadUiProbe" android:targetPackage="app.linkloom" />
</manifest>
'@
[IO.File]::WriteAllText("$work\AndroidManifest.xml",$xml,[Text.UTF8Encoding]::new($false))
Run "$java\javac.exe" @('--release','17','-encoding','UTF-8','-classpath',$api,'-d',"$work\classes","$PSScriptRoot\TouchpadUiProbe.java")
Run "$java\jar.exe" @('--create','--file',"$work\classes.jar",'-C',"$work\classes",'.')
Run "$java\java.exe" @('-cp',"$tools\lib\d8.jar",'com.android.tools.r8.D8','--release','--min-api','35',
    '--lib',$api,'--output',"$work\dex","$work\classes.jar")
Run "$tools\aapt2.exe" @('link','-I',$api,'--manifest',"$work\AndroidManifest.xml",'-o',"$work\qa.apk")
Run "$java\jar.exe" @('--update','--file',"$work\qa.apk",'-C',"$work\dex",'classes.dex')
Run "$tools\zipalign.exe" @('4',"$work\qa.apk","$work\aligned.apk")
$previous = $env:LINKLOOM_TEST_PASS
try {
    $secure = Get-Content -LiteralPath "$root\.qa\android-test.dpapi" | ConvertTo-SecureString
    $env:LINKLOOM_TEST_PASS = [pscredential]::new('linkloom-test',$secure).GetNetworkCredential().Password
    Run "$java\java.exe" @('-jar',"$tools\lib\apksigner.jar",'sign','--ks',"$root\.qa\android-test.keystore",
        '--ks-key-alias','linkloom-test','--ks-pass','env:LINKLOOM_TEST_PASS',
        '--v4-signing-enabled','false','--out',"$work\signed.apk","$work\aligned.apk")
} finally { $env:LINKLOOM_TEST_PASS = $previous }
Run $adb @('-s',$Serial,'install','-r','-g',$app)
Run $adb @('-s',$Serial,'install','-r',"$work\signed.apk")
$result = Run $adb @('-s',$Serial,'shell','am','instrument','-w','-r','app.linkloom.qa/.TouchpadUiProbe')
$result
if (($result -join [Environment]::NewLine) -notmatch '(?m)^INSTRUMENTATION_CODE: -1\s*$') {
    throw 'Touchpad UI probe failed.'
}
