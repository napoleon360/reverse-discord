VIAddVersionKey "CompanyName" "rcord"

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "Software\Classes\rcord" "" "URL:rcord"
  WriteRegStr HKCU "Software\Classes\rcord" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\rcord\DefaultIcon" "" "$INSTDIR\rcord.exe,0"
  WriteRegStr HKCU "Software\Classes\rcord\shell\open\command" "" '"$INSTDIR\rcord.exe" "%1"'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\Classes\rcord"
!macroend
