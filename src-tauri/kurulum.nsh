; Kurulum sonunda hook'ları sorar, kaldırmadan önce hook'ları siler.
!macro NSIS_HOOK_POSTINSTALL
  ${If} $UpdateMode <> 1
    MessageBox MB_YESNO|MB_ICONQUESTION "Yaratık, Claude Code onay beklerken ve işi bitince seni uyarabilsin diye Claude ayarlarına hook eklensin mi?$\r$\n$\r$\nÖnce ayar dosyanın yedeği alınır, mevcut hook'ların korunur. Sonradan Ayarlar > Claude bağlantısı bölümünden kaldırabilirsin." /SD IDNO IDNO hook_bitti
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --hook-kur' $0
    ${If} $0 <> 0
      MessageBox MB_OK|MB_ICONEXCLAMATION "Hook'lar eklenemedi, ayar dosyana dokunulmadı. Uygulamayı açıp Ayarlar > Claude bağlantısı bölümünden yeniden dene." /SD IDOK
    ${EndIf}
    hook_bitti:
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --hook-kaldir' $0
    ${If} $0 <> 0
      MessageBox MB_OK|MB_ICONEXCLAMATION "Hook'ların bir kısmı kaldırılamadı. Claude ayar dosyandan (CLAUDE_CONFIG_DIR ayarlıysa oradaki settings.json dosyasından da) 127.0.0.1:47831 adresli , --claude-olay ve --baslat içeren hook'ları, .gemini klasöründeki config\hooks.json ve antigravity-cli\settings.json dosyalarından --agy- içeren satırları elle silebilirsin." /SD IDOK
    ${EndIf}
  ${EndIf}
!macroend
