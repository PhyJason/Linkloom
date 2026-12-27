# Compare downloaded bytes separately from native bytes per device architecture.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true, Position=0, ValueFromRemainingArguments=$true)]
    [string[]]$Apk
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem

foreach ($path in $Apk) {
    $inputFile = Get-Item -LiteralPath $path
    if ($inputFile.PSIsContainer -or $inputFile.Extension -ne '.apk') {
        throw "Expected an APK file: $path"
    }
    $zip = [IO.Compression.ZipFile]::OpenRead($inputFile.FullName)
    try {
        $native = @($zip.Entries | Where-Object FullName -match '^lib/([^/]+)/[^/]+\.so$')
        if ($native.Count -eq 0) { throw "No embedded native libraries: $path" }
        [long]$nativeZip = ($native | Measure-Object -Property CompressedLength -Sum).Sum
        [long]$nativeRaw = ($native | Measure-Object -Property Length -Sum).Sum
        $abis = @($native | ForEach-Object { $_.FullName.Split('/')[1] } | Sort-Object -Unique)
        [PSCustomObject]@{
            Name = $inputFile.Name
            DownloadBytes = $inputFile.Length
            NativeZipBytes = $nativeZip
            NativeRawBytes = $nativeRaw
            OtherBytes = $inputFile.Length - $nativeZip
            ABIs = $abis -join ','
        }
    } finally {
        $zip.Dispose()
    }
}
