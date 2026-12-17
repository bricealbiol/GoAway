; Petit programme installé puis désinstallé par essais/appli.mjs. Comme beaucoup de vrais
; jeux, il oublie des fichiers, un raccourci et des réglages en partant.
Unicode true
Name "Jeu Essai Launcher"
OutFile "jeu-essai-setup.exe"
InstallDir "D:\essai\Programmes\Jeu Essai"
RequestExecutionLevel user
SilentInstall silent
SilentUnInstall silent
!define ENTRY "Software\Microsoft\Windows\CurrentVersion\Uninstall\JeuEssai"

Section
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninst.exe"
  FileOpen $0 "$INSTDIR\reste.log" w
  FileWrite $0 "oublié"
  FileClose $0
  CreateDirectory "$INSTDIR\Saves"
  FileOpen $0 "$INSTDIR\Saves\partie.sav" w
  FileWrite $0 "à garder"
  FileClose $0
  CreateDirectory "$APPDATA\Jeu Essai\install"
  FileOpen $0 "$APPDATA\Jeu Essai\install\jeu.pak" w
  FileWrite $0 "jeu"
  FileClose $0
  CreateDirectory "$APPDATA\Jeu Essai\UserData\Saves"
  FileOpen $0 "$APPDATA\Jeu Essai\UserData\Saves\monde.sav" w
  FileWrite $0 "à garder"
  FileClose $0
  CreateShortcut "$SMPROGRAMS\Jeu Essai Launcher.lnk" "$INSTDIR\uninst.exe"
  WriteRegStr HKCU "Software\Studio Essai\Jeu Essai" "langue" "fr"
  WriteRegStr HKCU "Software\Studio Essai\Autre Jeu" "langue" "fr"
  WriteRegStr HKCU "${ENTRY}" "DisplayName" "Jeu Essai Launcher"
  WriteRegStr HKCU "${ENTRY}" "Publisher" "Studio Essai"
  WriteRegStr HKCU "${ENTRY}" "InstallLocation" "$INSTDIR"
  ; Sans guillemets malgré l'espace, une erreur très courante.
  WriteRegStr HKCU "${ENTRY}" "UninstallString" "$INSTDIR\uninst.exe"
SectionEnd

Section Uninstall
  Sleep 2500
  Delete "$INSTDIR\data.pak"
  Delete "$INSTDIR\uninst.exe"
  DeleteRegKey HKCU "${ENTRY}"
SectionEnd
