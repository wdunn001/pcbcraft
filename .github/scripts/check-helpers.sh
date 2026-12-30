#!/usr/bin/env bash
# Fail unless every desktop package keeps the programs the app starts at run time next to the app.
# The coding agent backend starts pcbcraft-cli from the app's own folder (docs/assistant.md).
#
# usage: check-helpers.sh <package-or-folder>...
#   folder, .tar.gz, .zip, .deb, .rpm, .AppImage, .snap, .dmg (macOS), .msi (Windows)
#
# Used by .github/workflows/build-dist.yml, cd.yml and packaging/linux/flatpak-bundle.sh.
# Tested by xtask/src/package_helpers.rs. Runs on bash 3.2 (macOS).
set -euo pipefail

helpers=(pcbcraft-cli)

[ $# -gt 0 ] || { echo "usage: check-helpers.sh <package-or-folder>..." >&2; exit 2; }

work=$(mktemp -d)
mounted=""
cleanup() {
  [ -z "$mounted" ] || hdiutil detach -quiet "$mounted" || true
  rm -rf "$work"
}
trap cleanup EXIT

# check_tree <folder> <label>: each app executable in the folder has its helpers beside it.
check_tree() {
  local apps=0 app dir ext helper
  while IFS= read -r app; do
    apps=$((apps + 1))
    dir=$(dirname "$app")
    ext=""
    case "$app" in *.exe) ext=.exe ;; esac
    for helper in "${helpers[@]}"; do
      if [ ! -s "$dir/$helper$ext" ]; then
        echo "$2: $helper$ext is missing beside ${app#"$1"/}" >&2
        return 1
      fi
      if [ -z "$ext" ] && [ ! -x "$dir/$helper" ]; then
        echo "$2: $helper beside ${app#"$1"/} is not executable" >&2
        return 1
      fi
    done
  done < <(find "$1/" -type f \( -name pcbcraft -o -name pcbcraft.exe \))
  if [ "$apps" = 0 ]; then
    echo "$2: no app executable found" >&2
    return 1
  fi
  echo "$2: helpers found beside the app"
}

n=0
for package in "$@"; do
  [ -e "$package" ] || { echo "$package: no such package" >&2; exit 1; }
  if [ -d "$package" ]; then
    check_tree "${package%/}" "$package"
    continue
  fi
  n=$((n + 1))
  out="$work/$n"
  mkdir -p "$out"
  file="$(cd "$(dirname "$package")" && pwd)/$(basename "$package")"
  case "$package" in
    *.tar.gz) tar -xzf "$file" -C "$out" ;;
    *.zip) unzip -q "$file" -d "$out" ;;
    *.deb) dpkg-deb -x "$file" "$out" ;;
    *.rpm) (cd "$out" && rpm2cpio "$file" | cpio -idm --quiet) ;;
    *.AppImage)
      chmod +x "$file"
      (cd "$out" && "$file" --appimage-extract >/dev/null)
      ;;
    *.snap) unsquashfs -no-progress -d "$out/root" "$file" >/dev/null ;;
    *.dmg)
      hdiutil attach -quiet -nobrowse -readonly -mountpoint "$out" "$file"
      mounted="$out"
      ;;
    *.msi)
      # An administrative install unpacks the files without installing anything.
      MSI="$(cygpath -w "$file")" TARGET="$(cygpath -w "$out")" powershell -NoProfile -Command \
        'exit (Start-Process msiexec -Wait -PassThru -ArgumentList "/a `"$env:MSI`" /qn TARGETDIR=`"$env:TARGET`"").ExitCode'
      ;;
    *) echo "$package: unknown package format" >&2; exit 2 ;;
  esac
  check_tree "$out" "$package"
  if [ -n "$mounted" ]; then
    hdiutil detach -quiet "$mounted"
    mounted=""
  fi
done
