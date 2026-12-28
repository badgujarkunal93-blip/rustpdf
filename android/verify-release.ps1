[CmdletBinding()]
param([Parameter(Mandatory)][string]$Apk)

$ErrorActionPreference = 'Stop'
$file = (Get-Item -LiteralPath $Apk).FullName
$gradle = Get-Content -LiteralPath "$PSScriptRoot/build.gradle" -Raw
function Read-AndroidSetting([string]$Name) {
    $value = [regex]::Match($gradle, "(?m)^\s*$Name\s+'?([\w.]+)'?\s*$").Groups[1].Value
    if (!$value) { throw "Missing Gradle setting $Name" }
    return $value
}

$sdk = $env:ANDROID_HOME
if (!$sdk) { $sdk = $env:ANDROID_SDK_ROOT }
if (!$sdk) { $sdk = "$env:LOCALAPPDATA/Android/Sdk" }
$tools = Join-Path $sdk "build-tools/$(Read-AndroidSetting buildToolsVersion)"
# Public certificate fingerprint shared by the 0.5.4 and 0.5.5 releases.
$expected = '0c4a7bab5226eba8a7286e6b55618ec6e683fdce70284857a1ab91d4ad56feec'
$report = & "$tools/apksigner.bat" verify --print-certs $file
if ($LASTEXITCODE) { throw 'APK signature verification failed.' }
$signers = @($report | Where-Object { $_ -match 'certificate SHA-256 digest:' })
if ($signers.Count -ne 1 -or $signers[0] -notmatch "certificate SHA-256 digest: $expected\s*$") {
    throw 'Unexpected Android release signing certificate.'
}

$info = & "$tools/aapt.exe" dump badging $file
if ($LASTEXITCODE) { throw 'Cannot read APK metadata.' }
$version = Read-AndroidSetting versionName
$package = "package: name='$(Read-AndroidSetting applicationId)' versionCode='$(Read-AndroidSetting versionCode)' versionName='$version'"
if (!($info -clike "$package*") -or $info -cmatch '^application-debuggable' -or
    $info -cnotcontains "sdkVersion:'$(Read-AndroidSetting minSdk)'" -or
    $info -cnotcontains "targetSdkVersion:'$(Read-AndroidSetting targetSdk)'") {
    throw 'APK does not match the release manifest.'
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($file)
try {
    foreach ($abi in 'arm64-v8a','armeabi-v7a','x86','x86_64') {
        $library = $zip.GetEntry("lib/$abi/librustpdf_mobile.so")
        if (!$library -or !$library.Length) { throw "Missing native library for $abi" }
    }
} finally { $zip.Dispose() }
return $version
