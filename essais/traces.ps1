# Pose dans Windows les traces qu'un programme mal élevé laisse derrière lui, avec des
# voisines qui doivent rester. « -Voir » dit ce qui est encore là. Machine jetable seulement.
param([Parameter(Mandatory)] [string] $Dir, [switch] $Voir)
$ErrorActionPreference = 'Stop'
$soft = 'HKLM:\SOFTWARE'
$cv = "$soft\Microsoft\Windows\CurrentVersion"
$other = Join-Path (Split-Path $Dir) 'Autre Jeu'

if ($Voir) {
  $run = Get-ItemProperty "$cv\Run"
  $service = { param($n) [bool](Get-Service $n -ErrorAction SilentlyContinue) }
  $task = { param($n) [bool](Get-ScheduledTask -TaskPath '\Studio Essai\' -TaskName $n -ErrorAction SilentlyContinue) }
  $rules = { param($n) @(Get-NetFirewallRule -DisplayName $n -ErrorAction SilentlyContinue).Count }
  [ordered]@{
    partis = [ordered]@{
      service = & $service JeuEssaiMaj; tache = & $task 'Mise à jour'; parefeu = (& $rules 'Jeu Essai') -gt 0
      registre = Test-Path "$soft\Studio Essai\Jeu Essai"; registre32 = Test-Path "$soft\WOW6432Node\Jeu Essai"
      demarrage = $null -ne $run.'Jeu Essai'; commande = Test-Path "$cv\App Paths\jeu-essai.exe"
      dossier = Test-Path "$env:ProgramFiles\Studio Essai\Jeu Essai"
    }
    restes = [ordered]@{
      service = & $service JeuEssaiEncore; tache = & $task 'Autre'; parefeu = (& $rules 'Autre Jeu Essai') -eq 1
      registre = Test-Path "$soft\Studio Essai\Autre Jeu"; demarrage = $null -ne $run.'Autre Jeu Essai'
      dossier = Test-Path "$env:ProgramFiles\Studio Essai\Autre Jeu"
    }
  } | ConvertTo-Json -Compress
  return
}

New-Item "$Dir\Saves" -ItemType Directory -Force | Out-Null
Copy-Item "$env:SystemRoot\System32\where.exe" "$Dir\Saves\encore.exe"
New-Service JeuEssaiMaj -BinaryPathName "`"$Dir\maj.exe`" -service" -DisplayName 'Mise à jour de Jeu Essai' -StartupType Manual | Out-Null
New-Service JeuEssaiEncore -BinaryPathName "`"$Dir\Saves\encore.exe`"" -StartupType Manual | Out-Null
$at = New-ScheduledTaskTrigger -Once -At (Get-Date).AddYears(1)
Register-ScheduledTask -TaskPath '\Studio Essai\' -TaskName 'Mise à jour' -Trigger $at -Action (New-ScheduledTaskAction -Execute "$Dir\maj.exe" -Argument '-a') -User SYSTEM | Out-Null
Register-ScheduledTask -TaskPath '\Studio Essai\' -TaskName 'Autre' -Trigger $at -Action (New-ScheduledTaskAction -Execute "$other\maj.exe") -User SYSTEM | Out-Null
foreach ($way in 'Inbound', 'Outbound') { New-NetFirewallRule -DisplayName 'Jeu Essai' -Direction $way -Program "$Dir\jeu.exe" -Action Allow | Out-Null }
New-NetFirewallRule -DisplayName 'Autre Jeu Essai' -Program "$other\autre.exe" -Action Allow | Out-Null
foreach ($k in 'Studio Essai\Jeu Essai', 'Studio Essai\Autre Jeu', 'WOW6432Node\Jeu Essai') { New-Item "$soft\$k" -Force | New-ItemProperty -Name version -Value 1 | Out-Null }
New-ItemProperty "$cv\Run" -Name 'Jeu Essai' -Value "`"$Dir\jeu.exe`" /tray" | Out-Null
New-ItemProperty "$cv\Run" -Name 'Autre Jeu Essai' -Value "`"$other\autre.exe`"" | Out-Null
New-Item "$cv\App Paths\jeu-essai.exe" -Value "$Dir\jeu.exe" -Force | Out-Null
foreach ($d in 'Jeu Essai', 'Autre Jeu') { New-Item "$env:ProgramFiles\Studio Essai\$d\journal.txt" -Value 'oublié' -Force | Out-Null }
