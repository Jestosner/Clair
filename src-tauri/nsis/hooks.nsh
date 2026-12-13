; Custom NSIS hooks for Clair Windows installer/uninstaller.
;
; When the user ticks "Delete app data" on the uninstall confirmation page
; (and is not performing an in-place upgrade), also remove Clair's user data
; folder (%APPDATA%\Clair: SQLite flashcards, audio cache, Piper voices, logs).
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RmDir /r "$APPDATA\Clair"
  ${EndIf}
!macroend
