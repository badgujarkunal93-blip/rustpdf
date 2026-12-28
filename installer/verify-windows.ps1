[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][string]$Version,
    [string]$Ref,
    [string]$ExpectedExe
)
$ErrorActionPreference = 'Stop'
if ($Ref -like 'refs/tags/*' -and $Ref -cne "refs/tags/v$Version") {
    throw "Tag $Ref does not match version $Version."
}
$standalone = Join-Path $Directory "RustPDF-$Version-Standalone-x64.exe"
$setup = Join-Path $Directory "RustPDF-$Version-Setup-x64.exe"
foreach ($path in $standalone, $setup) {
    $actual = (Get-Item -LiteralPath $path).VersionInfo.ProductVersion
    if (!$actual -or $actual.Trim() -cne $Version) { throw "Incorrect product version in $path" }
}

$root = Split-Path $PSScriptRoot
if (!$ExpectedExe) { $ExpectedExe = Join-Path $root 'target/release/rustpdf.exe' }
$expected = @{
    'rustpdf.exe' = $ExpectedExe
    'rustpdf.ico' = Join-Path $root 'assets/rustpdf.ico'
    'LICENSE' = Join-Path $root 'LICENSE'
    'lucide-LICENSE.txt' = Join-Path $root 'assets/lucide-LICENSE.txt'
    'README.md' = Join-Path $root 'README.md'
}
if ((Get-FileHash -LiteralPath $standalone).Hash -ne (Get-FileHash -LiteralPath $ExpectedExe).Hash) {
    throw 'Standalone executable differs from the expected build.'
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead((Get-Item -LiteralPath (Join-Path $Directory 'RustPDF-windows-x64-portable.zip')).FullName)
try {
    if ($zip.Entries.Count -ne $expected.Count) { throw 'Unexpected portable archive contents.' }
    foreach ($name in $expected.Keys) {
        $entry = $zip.GetEntry($name)
        if (!$entry -or !$entry.Length) { throw "Missing or empty portable file $name" }
        $source = Get-Item -LiteralPath $expected[$name]
        if ($entry.Length -ne $source.Length) { throw "Incorrect portable file size for $name" }
        $stream = $entry.Open()
        try {
            $hash = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash
            if ($hash -ne (Get-FileHash -LiteralPath $source.FullName -Algorithm SHA256).Hash) {
                throw "Portable file differs from source: $name"
            }
        } finally { $stream.Dispose() }
    }
} finally { $zip.Dispose() }
