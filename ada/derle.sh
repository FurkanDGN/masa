#!/bin/zsh
# Üst çubuk parçasını derleyip verilen Masa.app'in içine koyar. Mac'in araçları yetmiyorsa atlar.
set -euo pipefail
here="${0:A:h}"; app="$1"; out="$here/../target/ada"
sdk="$(xcrun --sdk macosx --show-sdk-path)"; target="arm64-apple-macos27.3"
if ! xcrun -f appintentsmetadataprocessor >/dev/null 2>&1 || ! grep -qs "macOS 27.3" "$sdk"/System/Library/Frameworks/ActivityKit.framework/Versions/A/Modules/ActivityKit.swiftmodule/arm64e-apple-macos.swiftinterface; then
  echo "Üst çubuk atlandı: macOS 27.3 araçları yok"; exit 0
fi
stamp="$(cat "$here"/*.swift "$here/derle.sh" | shasum; xcrun swiftc --version 2>/dev/null)"
if [[ "$(cat "$out/damga" 2>/dev/null)" != "$stamp" ]]; then
  rm -rf "$out"; mkdir -p "$out/Masa/Metadata" "$out/MasaAda/Metadata"
  toolchain="$(dirname "$(dirname "$(dirname "$(xcrun -f swiftc)")")")"
  echo '["AppIntent","LiveActivityIntent","SystemIntent","AppIntentsPackage"]' > "$out/protokoller.json"
  build() {
    local name="$1" sources=("$here/ortak.swift" "$here/$2"); shift 2
    local dir="$out/$name"
    xcrun swiftc -sdk "$sdk" -target "$target" -O -wmo -swift-version 5 -module-name "$name" \
      -emit-const-values-path "$dir/degerler" -Xfrontend -const-gather-protocols-file \
      -Xfrontend "$out/protokoller.json" "$@" -o "$dir/$name" "${sources[@]}"
    print -l "${sources[@]}" > "$dir/kaynaklar"; echo "$dir/degerler" > "$dir/deger-listesi"
    xcrun appintentsmetadataprocessor --output "$dir/Metadata" --toolchain-dir "$toolchain" \
      --module-name "$name" --sdk-root "$sdk" --xcode-version 27A000 --platform-family macOS \
      --deployment-target 27.3 --target-triple "$target" --binary-file "$dir/$name" \
      --source-file-list "$dir/kaynaklar" --swift-const-vals-list "$dir/deger-listesi" --force >/dev/null 2>&1
  }
  build Masa kopru.swift -emit-library -Xlinker -install_name -Xlinker @rpath/libada.dylib &
  first=$!
  build MasaAda uzanti.swift -parse-as-library -application-extension -Xlinker -e -Xlinker _NSExtensionMain
  wait $first
  echo "$stamp" > "$out/damga"
fi
extension="$app/Contents/PlugIns/MasaAda.appex/Contents"
mkdir -p "$app/Contents/Frameworks" "$app/Contents/Resources" "$extension/MacOS" "$extension/Resources"
cp "$out/Masa/Masa" "$app/Contents/Frameworks/libada.dylib"
cp -R "$out/Masa/Metadata/Metadata.appintents" "$app/Contents/Resources/"
cp "$out/MasaAda/MasaAda" "$extension/MacOS/"
cp -R "$out/MasaAda/Metadata/Metadata.appintents" "$extension/Resources/"
cat > "$extension/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>app.masa.desktop.ada</string>
<key>CFBundleName</key><string>Masa kapsülü</string>
<key>CFBundleExecutable</key><string>MasaAda</string>
<key>CFBundlePackageType</key><string>XPC!</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleSupportedPlatforms</key><array><string>MacOSX</string></array>
<key>LSMinimumSystemVersion</key><string>27.3</string>
<key>NSExtension</key><dict>
<key>NSExtensionPointIdentifier</key><string>com.apple.widgetkit-extension</string>
</dict></dict></plist>
PLIST
