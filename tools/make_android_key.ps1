# Makes StarScreen's Android signing key, once, on your own PC. Every release has to be signed with
# the same key, or Android won't install a new version over an old one.
#
# It makes the key and a password, saves both in Documents\StarScreen signing key (keep that folder:
# without it, everyone has to uninstall and start over), then walks you through pasting the two
# into GitHub. Nothing is sent anywhere by this script.
#
# Run it: right-click, Run with PowerShell. Or: powershell -ExecutionPolicy Bypass -File make_android_key.ps1
$ErrorActionPreference = 'Stop'
$dir = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'StarScreen signing key'
$pfx = Join-Path $dir 'starscreen.pfx'
$txt = Join-Path $dir 'password.txt'
if (Test-Path $pfx) {
    Write-Host "You already have a key in $dir. Using that one."
    $pass = (Get-Content $txt -Raw).Trim()
} else {
    New-Item -ItemType Directory -Force $dir | Out-Null
    $bytes = New-Object byte[] 24
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    $pass = -join ($bytes | ForEach-Object { $_.ToString('x2') })
    $cert = New-SelfSignedCertificate -Type Custom -Subject 'CN=StarScreen' -FriendlyName 'starscreen' -KeyAlgorithm RSA -KeyLength 4096 `
        -HashAlgorithm SHA256 -KeyExportPolicy Exportable -KeyUsage DigitalSignature -NotAfter (Get-Date).AddYears(40) `
        -CertStoreLocation 'Cert:\CurrentUser\My'
    Export-PfxCertificate -Cert $cert -FilePath $pfx -Password (ConvertTo-SecureString $pass -AsPlainText -Force) | Out-Null
    Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)"
    Set-Content -Path $txt -Value $pass
    Write-Host "Made your key. It's in $dir"
    Write-Host 'Back that folder up somewhere safe, and never share it.'
}
$page = 'https://github.com/jade-on-mesh/StarScreen/settings/secrets/actions/new'
$steps = @(
    @('ANDROID_KEYSTORE_B64', [Convert]::ToBase64String([IO.File]::ReadAllBytes($pfx))),
    @('ANDROID_KEYSTORE_PASSWORD', $pass)
)
$n = 0
foreach ($s in $steps) {
    $n++
    Set-Clipboard $s[1]
    Start-Process $page
    Write-Host ''
    Write-Host "$n of 2. A GitHub page just opened. In it:"
    Write-Host "   Name:    $($s[0])"
    Write-Host '   Secret:  press Ctrl+V (it is on your clipboard)'
    Write-Host '   Then press Add secret.'
    Read-Host 'Press Enter here when that is done'
}
Set-Clipboard ' '
Write-Host 'Done. The next release is signed with your key.'
Read-Host 'Press Enter to close'
