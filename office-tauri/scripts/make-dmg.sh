#!/bin/bash
# 다른 맥에 나눠 줄 Skein을 만든다: Apple Silicon + Intel 겸용 앱을 정식 설정으로 빌드해 .dmg와 .zip으로 묶는다.
#   bash scripts/make-dmg.sh             → 빌드 + 묶기 (이 맥에 깔린 Skein은 건드리지 않는다)
#   bash scripts/make-dmg.sh --no-build  → 이미 빌드한 두 칩의 실행 파일로 묶기만 (몇 초)
#   bash scripts/make-dmg.sh --publish   → 이미 만든 것을 GitHub Releases에 올린다 (skein-v<판> 태그가 먼저 올라가 있어야 한다)
# 보통은 손으로 부르지 않는다: skein-v<판> 태그를 올리면 .github/workflows/release.yml이 GitHub에서 둘을 차례로 부른다.
#
# .dmg는 브라우저로 받아 끌어 놓는 사람용, .zip은 터미널 한 줄 설치(저장소 맨 위 install.sh)가 받아 쓴다.
# 애플 공증(Developer ID, 1년 99달러)은 아직 없다 (2026-12-30 「일단 1번처럼」). 그래서 브라우저로 받은 .dmg는 처음 열 때
# 시스템 설정의 「그래도 열기」를 눌러야 한다. 공증을 붙일 때는 아래 sign-app.sh 자리를 Developer ID 서명 + notarytool로 바꾼다.
set -euo pipefail
cd "$(dirname "$0")/.."

REPO="NeatKYU/skein"
VERSION="$(node -p 'require("./src-tauri/tauri.conf.json").version')"
TAG="skein-v$VERSION"
OUT="src-tauri/target/dmg"
NAME="Skein-$VERSION-macos-universal"

if [[ ${1:-} == --publish ]]; then
  for f in "$OUT/$NAME.dmg" "$OUT/$NAME.zip"; do
    [[ -f $f ]] || { echo "$f 가 없어요. 먼저 bash scripts/make-dmg.sh" >&2; exit 1; }
  done
  git ls-remote --exit-code --tags origin "refs/tags/$TAG" >/dev/null ||
    { echo "$TAG 태그가 GitHub에 없어요. 먼저 올려 주세요" >&2; exit 1; }
  notes="$(mktemp)"
  trap 'rm -f "$notes"' EXIT
  {
    sed "s/@VERSION@/$VERSION/g" scripts/release-notes.md
    printf '\n## 바뀐 것\n\n'
    # 태그 메시지의 커밋 제목만 (판 이름 · 설명 줄은 빼고)
    git tag -l --format='%(contents)' "$TAG" | grep '^- ' || true
  } >"$notes"
  gh release create "$TAG" "$OUT/$NAME.dmg" "$OUT/$NAME.zip" -R "$REPO" \
    --verify-tag --latest --title "Skein $VERSION" --notes-file "$notes"
  exit 0
elif [[ $# -gt 0 && $1 != --no-build ]]; then
  echo "모르는 값: $1 (--no-build, --publish만 받아요)" >&2
  exit 2
fi

UNI="src-tauri/target/universal-apple-darwin/release"
if [[ ${1:-} != --no-build ]]; then
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  npx tauri build --no-bundle --target universal-apple-darwin
fi
# tauri는 주 실행 파일(skein)만 두 칩용으로 합치고 홀더(skein-hold)는 합치지 않아서, 한 번에 묶으면
# 「skein-hold does not exist」로 멈춘다 (2026-12-30). 그래서 빌드와 묶기를 나누고 그 사이에 홀더를 합친다
mkdir -p "$UNI"
for bin in skein skein-hold; do
  lipo -create -output "$UNI/$bin" src-tauri/target/{aarch64,x86_64}-apple-darwin/release/$bin
done
npx tauri bundle --bundles app --target universal-apple-darwin

APP="$UNI/bundle/macos/Skein.app"
# 두 실행 파일 모두 두 칩용인지 본다
for bin in skein skein-hold; do
  lipo "$APP/Contents/MacOS/$bin" -verify_arch arm64 x86_64 || { echo "$bin 이 겸용이 아니에요" >&2; exit 1; }
done
# 늘 같은 인증서로 서명한다: 받은 사람도 새 판으로 바꿨을 때 폴더 허락이 남는다
bash scripts/sign-app.sh "$APP"

rm -rf "$OUT"
mkdir -p "$OUT"
# ditto는 .app 안의 서명 · 권한을 그대로 보존한다 (zip 명령은 깨뜨릴 수 있다)
ditto -c -k --keepParent "$APP" "$OUT/$NAME.zip"
# 열면 Skein과 「응용 프로그램」 바로가기가 나란히 보인다. Finder를 부르는 tauri의 dmg 대신 hdiutil로 조용히 만든다
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
ditto "$APP" "$STAGE/Skein.app"
ln -s /Applications "$STAGE/Applications"
# GitHub의 맥에서는 가끔 "Resource busy"로 한 번 실패한다: 조금 기다렸다 다시
for try in 1 2 3; do
  hdiutil create -volname "Skein $VERSION" -srcfolder "$STAGE" -format UDZO -ov -quiet "$OUT/$NAME.dmg" && break
  [[ $try == 3 ]] && { echo "dmg를 만들지 못했어요" >&2; exit 1; }
  sleep 5
done
hdiutil verify -quiet "$OUT/$NAME.dmg"
echo "만듦:"
du -h "$PWD/$OUT/$NAME".*
