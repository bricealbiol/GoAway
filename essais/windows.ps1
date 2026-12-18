# Prépare un vrai Windows de test : un faux pilote en deux versions, de faux rapports de
# plantage et de vieilles mises à jour. Ne jamais lancer ailleurs que sur une machine jetable.
$ErrorActionPreference = 'Stop'
$w = $env:SystemRoot

function New-Fichier($path, $mo, $days) {
  New-Item (Split-Path $path) -ItemType Directory -Force | Out-Null
  $f = [IO.File]::Create($path); $f.SetLength($mo * 1MB); $f.Close()
  $d = (Get-Date).AddDays(-$days)
  (Get-Item $path).CreationTime = $d; (Get-Item $path).LastWriteTime = $d
}
New-Fichier "$w\Minidump\essai-vieux.dmp" 30 10
New-Fichier "$w\Minidump\essai-recent.dmp" 20 0
New-Fichier "$w\Minidump\essai-notes.txt" 20 10
New-Fichier "$w\LiveKernelReports\WATCHDOG\essai-direct.dmp" 40 10
New-Fichier "$w\SoftwareDistribution\Download\essai-vieux\paquet.cab" 25 30
New-Fichier "$w\SoftwareDistribution\Download\essai-recent.cab" 15 3

# Windows n'accepte un pilote que signé : un certificat fait pour l'occasion suffit ici.
$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Studio Essai' -CertStoreLocation Cert:\LocalMachine\My
Export-Certificate -Cert $cert -FilePath "$env:RUNNER_TEMP\essai.cer" | Out-Null
foreach ($store in 'Root', 'TrustedPublisher') { Import-Certificate -FilePath "$env:RUNNER_TEMP\essai.cer" -CertStoreLocation "Cert:\LocalMachine\$store" | Out-Null }
$inf2cat = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter Inf2Cat.exe -ErrorAction SilentlyContinue | Select-Object -First 1
foreach ($v in @('1', '01/01/2025'), @('2', '06/01/2026')) {
  $dir = "$env:RUNNER_TEMP\pilote$($v[0])"
  New-Item $dir -ItemType Directory -Force | Out-Null
  (Get-Content "$PSScriptRoot\pilote\ecran-essai.inf" -Raw).Replace('01/01/2025,1.0.0.0', "$($v[1]),$($v[0]).0.0.0") | Set-Content "$dir\ecran-essai.inf" -Encoding ascii
  $bytes = New-Object byte[] (12MB); (New-Object Random ([int]$v[0])).NextBytes($bytes); [IO.File]::WriteAllBytes("$dir\ecran-essai.bin", $bytes)
  if ($inf2cat) { & $inf2cat.FullName /driver:$dir /os:10_X64 | Select-Object -Last 3 }
  if (-not (Test-Path "$dir\ecran-essai.cat")) { New-FileCatalog -Path $dir -CatalogFilePath "$dir\ecran-essai.cat" -CatalogVersion 2.0 | Out-Null }
  Set-AuthenticodeSignature "$dir\ecran-essai.cat" $cert -HashAlgorithm SHA256 | Format-Table Status, StatusMessage
  pnputil /add-driver "$dir\ecran-essai.inf"
  if ($LASTEXITCODE -ne 0) { throw "Pilote $($v[0]) refusé ($LASTEXITCODE)" }
}
Get-ChildItem "$w\System32\DriverStore\FileRepository" -Filter 'ecran-essai.inf_*' | Select-Object Name
