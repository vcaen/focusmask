#!/bin/sh
# Builds the two Shortcuts that the Quiet option runs: "focusmask on" and "focusmask off".
# Double-click each .shortcut file it writes, then click Add Shortcut.
# Signing needs an Apple account signed in on this Mac.
set -e
cd "$(dirname "$0")"
TMP=$(mktemp -d)
for state in on off; do
  enabled=$([ "$state" = on ] && echo true || echo false)
  cat > "$TMP/$state.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>WFWorkflowClientVersion</key><string>2607.0.2</string>
  <key>WFWorkflowMinimumClientVersion</key><integer>900</integer>
  <key>WFWorkflowMinimumClientVersionString</key><string>900</string>
  <key>WFWorkflowIcon</key><dict>
    <key>WFWorkflowIconStartColor</key><integer>463140863</integer>
    <key>WFWorkflowIconGlyphNumber</key><integer>59511</integer>
  </dict>
  <key>WFWorkflowImportQuestions</key><array/>
  <key>WFWorkflowTypes</key><array/>
  <key>WFWorkflowInputContentItemClasses</key><array/>
  <key>WFWorkflowHasShortcutInputVariables</key><false/>
  <key>WFWorkflowActions</key><array><dict>
    <key>WFWorkflowActionIdentifier</key><string>is.workflow.actions.dnd.set</string>
    <key>WFWorkflowActionParameters</key><dict>
      <key>Operation</key><string>Turn</string>
      <key>Enabled</key><$enabled/>
      <key>AssertionType</key><string>Turned Off</string>
      <key>FocusModes</key><dict>
        <key>Identifier</key><string>com.apple.donotdisturb.mode.default</string>
        <key>DisplayString</key><string>Do Not Disturb</string>
      </dict>
    </dict>
  </dict></array>
</dict></plist>
EOF
  plutil -convert binary1 "$TMP/$state.plist" -o "$TMP/$state.shortcut"
  shortcuts sign --mode anyone --input "$TMP/$state.shortcut" --output "focusmask $state.shortcut"
done
rm -rf "$TMP"
echo "Wrote: focusmask on.shortcut, focusmask off.shortcut"
