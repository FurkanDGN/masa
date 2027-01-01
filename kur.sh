#!/bin/zsh
# Masa'yı derler, ~/Applications'a (taşındıysa /Applications'a) kurar ve Mac açılınca başlatır.
set -euo pipefail
cd "${0:A:h}"
cargo build --release
app="$HOME/Applications/Masa.app"
if [[ -d /Applications/Masa.app ]]; then app=/Applications/Masa.app; fi
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/Masa.app/Contents/MacOS" "$work/Masa.app/Contents/Resources" "$work/masa.iconset"
cp target/release/masa "$work/Masa.app/Contents/MacOS/masa"
target/release/masa simge "$work/simge.png"
for size in 16 32 128 256 512; do
  sips -z $size $size "$work/simge.png" --out "$work/masa.iconset/icon_${size}x${size}.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) "$work/simge.png" --out "$work/masa.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$work/masa.iconset" -o "$work/Masa.app/Contents/Resources/masa.icns"
cat > "$work/Masa.app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>app.masa.desktop</string>
<key>CFBundleName</key><string>Masa</string>
<key>CFBundleExecutable</key><string>masa</string>
<key>CFBundleIconFile</key><string>masa</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSSupportsLiveActivities</key><true/>
</dict></plist>
PLIST
./ada/derle.sh "$work/Masa.app"
# Sürüm numarası değişmezse macOS üst çubukta eski çizimi gösterir.
for info in "$work/Masa.app/Contents/Info.plist" "$work/Masa.app/Contents/PlugIns/MasaAda.appex/Contents/Info.plist"(N); do
  plutil -replace CFBundleVersion -string "$(date +%Y%m%d.%H%M%S)" "$info"
done
# İmza sabit kalmazsa macOS her kurulumda klasör izinlerini yeniden sorar.
identity="$(security find-identity -v -p codesigning | awk '/Apple Development/ { print $2; exit }')"
if [[ -d "$work/Masa.app/Contents/PlugIns" ]]; then
  codesign --force --timestamp=none --sign "${identity:--}" "$work/Masa.app/Contents/Frameworks/libada.dylib"
  codesign --force --timestamp=none --sign "${identity:--}" --entitlements ada/uzanti.entitlements "$work/Masa.app/Contents/PlugIns/MasaAda.appex"
fi
codesign --force --timestamp=none --sign "${identity:--}" "$work/Masa.app"
mkdir -p "$HOME/Applications" "$HOME/Library/LaunchAgents"
rm -rf "$app"
mv "$work/Masa.app" "$app"
# Üst çubuğu çizen süreç açık kalırsa eski hâlini çizer.
pkill -f "^$app/Contents/PlugIns/MasaAda.appex/" || true
cat > "$HOME/Library/LaunchAgents/app.masa.desktop.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>app.masa.desktop</string>
<key>ProgramArguments</key><array><string>/usr/bin/open</string><string>$app</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>
PLIST
echo "Kuruldu: $app"
