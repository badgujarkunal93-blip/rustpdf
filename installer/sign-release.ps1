# Run on the signing workstation after reviewing the release source.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^[a-fA-F0-9]{40}$')][string]$Thumbprint,
    [Parameter(Mandatory)][uri]$TimestampServer,
    [string]$Compiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
)
$ErrorActionPreference = 'Stop'
if ($TimestampServer.Scheme -ne 'https') { throw 'Use an HTTPS timestamp service.' }
$cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Where-Object Thumbprint -eq $Thumbprint
if (!$cert.HasPrivateKey -or $cert.NotAfter -lt (Get-Date)) { throw 'No valid code-signing key.' }
function Add-VerifiedSignature([string]$Path) {
    & signtool.exe sign /sha1 $Thumbprint /fd SHA256 /tr $TimestampServer.AbsoluteUri /td SHA256 $Path
    if ($LASTEXITCODE) { throw "Signing failed for $Path" }
    $verified = Get-AuthenticodeSignature -LiteralPath $Path
    if ($verified.Status -ne 'Valid' -or
        $verified.SignerCertificate.Thumbprint -ne $Thumbprint -or !$verified.TimeStamperCertificate) {
        throw "Signature or timestamp verification failed for $Path"
    }
}
Push-Location (Split-Path $PSScriptRoot)
try {
    $project = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot read package metadata.' }
    $version = $project.packages[0].version
    $output = Join-Path $PWD "dist/signed-$version"
    if (Test-Path -LiteralPath $output) { throw 'Signed output directory already exists.' }
    cargo build --locked --release
    if ($LASTEXITCODE) { throw 'Release build failed.' }
    $stage = New-Item -ItemType Directory -Path "$output/portable" -Force
    Copy-Item target/release/rustpdf.exe, README.md, LICENSE, assets/lucide-LICENSE.txt, assets/rustpdf.ico -Destination $stage.FullName
    $exe = Join-Path $stage.FullName rustpdf.exe
    Add-VerifiedSignature $exe
    $standalone = "$output/RustPDF-$version-Standalone-x64.exe"
    Copy-Item -LiteralPath $exe -Destination $standalone
    $zip = "$output/RustPDF-windows-x64-portable.zip"
    Compress-Archive -Path (Join-Path $stage.FullName '*') -DestinationPath $zip
    & $Compiler "/DMyAppVersion=$version" "/DMyAppSource=$exe" "/O$output" installer/rustpdf.iss
    if ($LASTEXITCODE) { throw 'Installer build failed.' }
    $setup = "$output/RustPDF-$version-Setup-x64.exe"
    Add-VerifiedSignature $setup
    & "$PSScriptRoot/verify-windows.ps1" -Directory $output -Version $version -ExpectedExe $exe
    Get-FileHash -LiteralPath $setup,$standalone,$zip -Algorithm SHA256 | ForEach-Object {
        "$($_.Hash.ToLowerInvariant())  $(Split-Path $_.Path -Leaf)"
    } | Set-Content -LiteralPath "$output/SHA256SUMS.txt" -Encoding ascii
} finally {
    Pop-Location
}
