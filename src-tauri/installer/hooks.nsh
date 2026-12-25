!macro NSIS_HOOK_POSTINSTALL
  System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x1005, w "$INSTDIR\${MAINBINARYNAME}.exe", p 0)'
  System::Call 'shell32::SHChangeNotify(i 0x8000000, i 0x1000, p 0, p 0)'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ${IfNot} ${Silent}
      ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --firewall-check' $0
      ${If} $0 = 0
        ExecShellWait "runas" "$INSTDIR\${MAINBINARYNAME}.exe" "--firewall-close" SW_HIDE
      ${EndIf}
    ${EndIf}
    ${If} $DeleteAppDataCheckboxState = 1
      ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --forget-everything'
    ${EndIf}
  ${EndIf}
!macroend
