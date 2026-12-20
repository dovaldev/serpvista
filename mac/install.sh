#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
app="$HOME/Applications/SerpVista.app"
label=com.dovaldev.serpvista.monitor
domain="gui/$(id -u)"
plist="$HOME/Library/LaunchAgents/$label.plist"
mkdir -p "$HOME/Applications" "$HOME/Library/LaunchAgents"
codesign --verify --deep --strict dist/SerpVista.app
if launchctl print "$domain/$label" >/dev/null 2>&1; then
 launchctl bootout "$domain/$label"
fi
backup="$HOME/Library/Application Support/SerpVista/backup-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$backup"
menulabel=com.dovaldev.serpvista.menu
menuplist="$HOME/Library/LaunchAgents/$menulabel.plist"
if launchctl print "$domain/$menulabel" >/dev/null 2>&1; then
 launchctl bootout "$domain/$menulabel"
fi
if [[ -e "$menuplist" ]]; then mv "$menuplist" "$backup/"; fi
if [[ -e "$app" ]]; then mv "$app" "$backup/"; fi
if [[ -e "$plist" ]]; then mv "$plist" "$backup/"; fi
ditto dist/SerpVista.app "$app"
plutil -create xml1 "$plist"
plutil -insert Label -string "$label" "$plist"
plutil -insert ProgramArguments -array "$plist"
plutil -insert ProgramArguments.0 -string "$app/Contents/MacOS/SerpVista" "$plist"
plutil -insert ProgramArguments.1 -string --tick "$plist"
plutil -insert RunAtLoad -bool YES "$plist"
plutil -insert StartInterval -integer 300 "$plist"
plutil -insert ProcessType -string Background "$plist"
plutil -insert LowPriorityIO -bool YES "$plist"
plutil -lint "$plist"
launchctl bootstrap "$domain" "$plist"
plutil -create xml1 "$menuplist"
plutil -insert Label -string "$menulabel" "$menuplist"
plutil -insert ProgramArguments -array "$menuplist"
plutil -insert ProgramArguments.0 -string "$app/Contents/Helpers/SerpVista Menu.app/Contents/MacOS/Status" "$menuplist"
plutil -insert RunAtLoad -bool YES "$menuplist"
plutil -insert LimitLoadToSessionType -string Aqua "$menuplist"
plutil -lint "$menuplist"
launchctl bootstrap "$domain" "$menuplist"
open "$app"
