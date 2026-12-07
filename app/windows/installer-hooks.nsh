; Overlay Studio's additions to Tauri's Windows installer.

; Uninstalling with "Delete the application data" ticked clears Tauri's
; folders (the window's and the output pages' WebView2 data). This also
; clears what Overlay Studio keeps in a folder of its own: its settings,
; scenes and pictures. Updates never do.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RMDir /r "$APPDATA\Overlay Studio"
    ; Where test builds kept the output pages' data, inside the default
    ; install folder; the folder itself goes too once it's empty.
    RMDir /r "$LOCALAPPDATA\Overlay Studio\Output Pages"
    RMDir "$INSTDIR"
  ${EndIf}
!macroend
