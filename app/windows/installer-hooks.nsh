; Quiver's additions to Tauri's Windows installer.

; Quiver was called Overlay Studio. Installing over a copy of Overlay Studio
; (its updater runs this installer) removes that copy the way its own
; uninstaller does when run quietly: its files, shortcuts and entry in
; Installed apps go, and its settings folder stays (Quiver copies it to its
; own on its first launch). Quiver gets the shortcuts Overlay Studio had (an
; update makes none of its own), and if Overlay Studio opened at sign-in,
; Quiver does instead.
!macro NSIS_HOOK_POSTINSTALL
  Push $R0
  Push $R1
  Push $R2
  SetShellVarContext current
  ReadRegStr $R0 HKCU "Software\Artemis AV\Overlay Studio" ""
  ${If} $R0 == ""
    StrCpy $R0 "$LOCALAPPDATA\Overlay Studio"
  ${EndIf}
  ReadRegStr $R1 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Overlay Studio"
  ${If} ${FileExists} "$R0\uninstall.exe"
    StrCpy $R2 0
    ${If} ${FileExists} "$DESKTOP\Overlay Studio.lnk"
      StrCpy $R2 1
    ${EndIf}
    ; Without /DELETEAPPDATA, its uninstaller leaves the settings alone.
    ExecWait '"$R0\uninstall.exe" /S _?=$R0'
    Delete "$R0\uninstall.exe"
    ; Where test builds kept the output pages' data.
    RMDir /r "$R0\Output Pages"
    RMDir "$R0"
    DeleteRegKey HKCU "Software\Artemis AV\Overlay Studio"
    CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ${If} $R2 = 1
      CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
      !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}
  ${If} $R1 != ""
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Overlay Studio"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Quiver" '"$INSTDIR\${MAINBINARYNAME}.exe"'
  ${EndIf}
  Pop $R2
  Pop $R1
  Pop $R0
!macroend

; Uninstalling with "Delete the application data" ticked clears Tauri's
; folders (the window's and the output pages' WebView2 data). This also
; clears what Quiver keeps in a folder of its own: its settings, scenes and
; pictures (and Overlay Studio's folder, if it's still there). Updates never
; do.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RMDir /r "$APPDATA\Quiver"
    RMDir /r "$APPDATA\Overlay Studio"
  ${EndIf}
!macroend
