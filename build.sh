#!/bin/sh
# Compile Fichero et assemble dist/Fichero.app.
#   ./build.sh            pour ce Mac
#   ./build.sh install    et la place dans Applications
#   ./build.sh dmg        Mac Apple Silicon et Intel, dans dist/Fichero-mac.dmg
set -eu
cd "$(dirname "$0")"
PATH="$HOME/.cargo/bin:$PATH"
export MACOSX_DEPLOYMENT_TARGET=13.0
app=dist/Fichero.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
if [ "${1:-}" = dmg ]; then
  for cpu in aarch64 x86_64; do cargo build --release --locked --target "$cpu-apple-darwin"; done
  lipo -create -output "$app/Contents/MacOS/fichero" target/*-apple-darwin/release/fichero
else
  cargo build --release
  cp target/release/fichero "$app/Contents/MacOS/fichero"
fi
cp macos/Info.plist "$app/Contents/Info.plist"
cp -R macos/icon.icns macos/en.lproj macos/fr.lproj "$app/Contents/Resources/"
# Identité fixe : sans elle, macOS lie l'autorisation Bluetooth à cette version précise et la redemande à chaque mise à jour
id=$(plutil -extract CFBundleIdentifier raw macos/Info.plist)
codesign --force --sign - --requirements "=designated => identifier \"$id\"" "$app"
du -sh "$app"
case "${1:-}" in
  install)
    rm -rf /Applications/Fichero.app
    mv "$app" /Applications/
    echo "Installée dans Applications"
    ;;
  dmg)
    rm -rf dist/dmg dist/Fichero-mac.dmg
    mkdir dist/dmg
    cp -R "$app" dist/dmg/
    ln -s /Applications dist/dmg/Applications
    hdiutil create -quiet -volname Fichero -srcfolder dist/dmg -format ULFO dist/Fichero-mac.dmg
    rm -rf dist/dmg
    ls -lh dist/Fichero-mac.dmg
    ;;
esac
