; Registers the installed Threadix as a web browser for this user, so that it can be picked in
; Windows Settings > Default apps. The portable copy registers nothing.
!define TX_CLIENT "Software\Clients\StartMenuInternet\Threadix"
!define TX_CLASS "Software\Classes\ThreadixURL"

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "${TX_CLASS}" "" "Threadix link"
  WriteRegStr HKCU "${TX_CLASS}" "URL Protocol" ""
  WriteRegStr HKCU "${TX_CLASS}\DefaultIcon" "" "$INSTDIR\${MAINBINARYNAME}.exe,0"
  WriteRegStr HKCU "${TX_CLASS}\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'

  WriteRegStr HKCU "${TX_CLIENT}" "" "Threadix"
  WriteRegStr HKCU "${TX_CLIENT}\DefaultIcon" "" "$INSTDIR\${MAINBINARYNAME}.exe,0"
  WriteRegStr HKCU "${TX_CLIENT}\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe"'
  WriteRegStr HKCU "${TX_CLIENT}\Capabilities" "ApplicationName" "Threadix"
  WriteRegStr HKCU "${TX_CLIENT}\Capabilities" "ApplicationDescription" "Threadix web browser"
  WriteRegStr HKCU "${TX_CLIENT}\Capabilities" "ApplicationIcon" "$INSTDIR\${MAINBINARYNAME}.exe,0"
  WriteRegStr HKCU "${TX_CLIENT}\Capabilities\StartMenu" "StartMenuInternet" "Threadix"
  WriteRegStr HKCU "${TX_CLIENT}\Capabilities\URLAssociations" "http" "ThreadixURL"
  WriteRegStr HKCU "${TX_CLIENT}\Capabilities\URLAssociations" "https" "ThreadixURL"
  WriteRegStr HKCU "Software\RegisteredApplications" "Threadix" "${TX_CLIENT}\Capabilities"
  ; tell Windows the associations changed
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegValue HKCU "Software\RegisteredApplications" "Threadix"
  DeleteRegKey HKCU "${TX_CLIENT}"
  DeleteRegKey HKCU "${TX_CLASS}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ; "Delete the application data": the sign-ins, saved passwords and site storage of the web engine
  ; live here (src-tauri/src/vault.rs), which Tauri's own step does not know about.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RMDir /r "$LOCALAPPDATA\Threadix\work"
    RMDir "$LOCALAPPDATA\Threadix" ; only if nothing else is in it
  ${EndIf}
!macroend
