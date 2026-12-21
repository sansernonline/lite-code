# Free test signing for Windows builds (D127): a self-signed code-signing cert in CurrentUser\My, test builds only.
# A real release still needs a paid OV cert (row 47r); this proves the signing step and tamper check cost nothing.
# Usage: powershell -ExecutionPolicy Bypass -File scripts/qa/sign-test.ps1 -Path <file.exe> [-Remove]
param(
  [Parameter(Mandatory = $true)][string]$Path,
  [switch]$Remove  # delete the test cert afterwards
)
$ErrorActionPreference = 'Stop'
$subject = 'CN=Lite Code QA (test only)'

$cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Where-Object Subject -eq $subject | Select-Object -First 1
if (-not $cert) {
  $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject `
    -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddYears(1)
}

$null = Set-AuthenticodeSignature -FilePath $Path -Certificate $cert -HashAlgorithm SHA256
$sig = Get-AuthenticodeSignature -FilePath $Path
$signedBy = if ($sig.SignerCertificate) { $sig.SignerCertificate.Thumbprint } else { 'none' }
# Untrusted root is expected for a self-signed cert: 'UnknownError' means signed, 'NotSigned' or 'HashMismatch' means a fault.
Write-Output "file: $Path"
Write-Output "status: $($sig.Status)"
Write-Output "signer: $signedBy (expected $($cert.Thumbprint))"

if ($Remove) { Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)"; Write-Output 'test cert removed' }
if ($signedBy -ne $cert.Thumbprint -or $sig.Status -in 'NotSigned', 'HashMismatch') { exit 1 }
