; Destino Downloader NSIS installer hooks (based on Prism) (included by Tauri's NSIS template).
; Registers the browser native messaging host and the magnet: link handler for the
; current user, and removes them again on uninstall.

; Show the install log on the progress page instead of hiding it behind "Show details".
ShowInstDetails show

; The browser keeps the native messaging host running while the extension is connected, which
; locks prism-native-host.exe. Stop it before files are replaced or removed; the extension
; reconnects on its own afterwards. Copies moved aside by an earlier update (see below) go too.
!macro PRISM_STOP_HOST
  DetailPrint "Encerrando o auxiliar do navegador..."
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /IM prism-native-host.exe'
  Sleep 300
  Delete "$INSTDIR\prism-native-host.old*.exe"
!macroend

; The extension starts the host again with its next message, often before the installer gets
; to the file, and writing it then fails ("Error opening file for writing"). Windows lets a
; running program be renamed, so a host that is still there is moved aside and the new one is
; written under its name. The moved copy is deleted by the next update or uninstall.
!macro PRISM_FREE_HOST_FILE
  ClearErrors
  Delete "$INSTDIR\prism-native-host.exe"
  ${If} ${Errors}
    StrCpy $R9 0
    ${Do}
      IntOp $R9 $R9 + 1
    ${LoopWhile} ${FileExists} "$INSTDIR\prism-native-host.old$R9.exe"
    DetailPrint "O auxiliar do navegador está em uso; ele será movido para o lado."
    Rename "$INSTDIR\prism-native-host.exe" "$INSTDIR\prism-native-host.old$R9.exe"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro PRISM_STOP_HOST
  !insertmacro PRISM_FREE_HOST_FILE
!macroend

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Registrando a integração com o navegador..."
  nsExec::ExecToLog '"$INSTDIR\prism-native-host.exe" register'
  WriteRegStr HKCU "Software\Classes\magnet" "" "URL:Link magnético"
  WriteRegStr HKCU "Software\Classes\magnet" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\magnet\DefaultIcon" "" "$INSTDIR\destino-downloader.exe,0"
  WriteRegStr HKCU "Software\Classes\magnet\shell\open\command" "" '"$INSTDIR\destino-downloader.exe" "%1"'
  ; Windows offers only registered applications in "Select an app to open this 'magnet' link"
  ; and in Default apps, once another program has claimed magnet links (#197): Prism's own
  ; ProgID, its capabilities, and its entry in RegisteredApplications.
  WriteRegStr HKCU "Software\Classes\DestinoDownloader.Magnet" "" "Link magnético"
  WriteRegStr HKCU "Software\Classes\DestinoDownloader.Magnet" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\DestinoDownloader.Magnet\DefaultIcon" "" "$INSTDIR\destino-downloader.exe,0"
  WriteRegStr HKCU "Software\Classes\DestinoDownloader.Magnet\shell\open\command" "" '"$INSTDIR\destino-downloader.exe" "%1"'
  WriteRegStr HKCU "Software\DestinoDownloader\Capabilities" "ApplicationName" "Destino Downloader"
  WriteRegStr HKCU "Software\DestinoDownloader\Capabilities" "ApplicationDescription" "Gerenciador de downloads de arquivos, vídeos e torrents"
  WriteRegStr HKCU "Software\DestinoDownloader\Capabilities" "ApplicationIcon" "$INSTDIR\destino-downloader.exe,0"
  WriteRegStr HKCU "Software\DestinoDownloader\Capabilities\URLAssociations" "magnet" "DestinoDownloader.Magnet"
  WriteRegStr HKCU "Software\RegisteredApplications" "Destino Downloader" "Software\DestinoDownloader\Capabilities"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DetailPrint "Removendo a integração com o navegador..."
  nsExec::ExecToLog '"$INSTDIR\prism-native-host.exe" unregister'
  !insertmacro PRISM_STOP_HOST
  ; Only remove the magnet handler if it still points at this installation.
  ReadRegStr $0 HKCU "Software\Classes\magnet\shell\open\command" ""
  StrCmp $0 '"$INSTDIR\destino-downloader.exe" "%1"' 0 +2
    DeleteRegKey HKCU "Software\Classes\magnet"
  ; Prism's registration as a magnet handler (#197), when it belongs to this installation.
  ReadRegStr $0 HKCU "Software\Classes\DestinoDownloader.Magnet\shell\open\command" ""
  StrCmp $0 '"$INSTDIR\destino-downloader.exe" "%1"' 0 +4
    DeleteRegKey HKCU "Software\Classes\DestinoDownloader.Magnet"
    DeleteRegKey HKCU "Software\DestinoDownloader\Capabilities"
    DeleteRegValue HKCU "Software\RegisteredApplications" "Destino Downloader"
!macroend
