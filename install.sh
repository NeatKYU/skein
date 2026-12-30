#!/bin/sh
# Skein 설치 · 업데이트:
#   curl -fsSL https://raw.githubusercontent.com/NeatKYU/skein/main/install.sh | sh
# 가장 새 Skein을 GitHub Releases에서 이 맥의 칩에 맞는 것으로 받아 /Applications에 깔고 켠다. 다시 실행하면 새 판으로 바뀐다.
# curl로 받은 파일에는 macOS 격리 표시(quarantine)가 붙지 않아서, 브라우저로 받았을 때 뜨는
# 「Apple에서 확인할 수 없음」 창 없이 바로 열린다.
#   SKEIN_APP_DIR=폴더   앱을 둘 곳 (기본: /Applications, 쓸 수 없으면 ~/Applications)
#   SKEIN_ZIP_URL=주소   받을 .zip (기본: 가장 새 릴리스)
#   SKEIN_NO_OPEN=1      깔기만 하고, 떠 있는 Skein을 끄거나 새로 켜지 않는다
set -eu

REPO="NeatKYU/skein"
if [ -n "${SKEIN_APP_DIR:-}" ]; then
  APP_DIR="$SKEIN_APP_DIR"
elif [ -w /Applications ]; then
  APP_DIR=/Applications
else
  APP_DIR="$HOME/Applications"
fi

if [ "$(uname -s)" != Darwin ]; then
  echo "Skein은 macOS 전용이에요." >&2
  exit 1
fi

# 이 맥의 칩. uname은 Rosetta로 도는 터미널에서 Apple Silicon도 x86_64라고 답해서 하드웨어에 묻는다
CHIP=intel
if [ "$(sysctl -n hw.optional.arm64 2>/dev/null || true)" = 1 ]; then CHIP=apple-silicon; fi

# 릴리스 목록에서 가장 새 Skein .zip을 고른다. 칩별 파일이 없으면 두 칩용(universal)을 받는다
URL="${SKEIN_ZIP_URL:-}"
if [ -z "$URL" ]; then
  LIST="$(curl -fsSL "https://api.github.com/repos/$REPO/releases?per_page=30" \
    | grep -o 'https://[^"]*/Skein-[0-9.]*-macos-[a-z-]*\.zip' || true)"
  for KIND in "$CHIP" universal; do
    URL="$(printf '%s\n' "$LIST" | grep -- "-macos-$KIND\.zip" | head -n 1 || true)"
    if [ -n "$URL" ]; then break; fi
  done
fi
if [ -z "$URL" ]; then
  echo "받을 Skein을 찾지 못했어요: https://github.com/$REPO/releases" >&2
  exit 1
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
echo "받는 중: $URL"
curl -fL --progress-bar -o "$TMP/Skein.zip" "$URL"
# ditto는 .app 안의 서명 · 권한을 그대로 보존한다
ditto -x -k "$TMP/Skein.zip" "$TMP"
# 받다가 깨졌으면 깔려 있던 앱을 지우기 전에 멈춘다
if ! codesign --verify --strict "$TMP/Skein.app" 2>/dev/null; then
  echo "받은 앱이 깨졌어요. 다시 실행해 주세요." >&2
  exit 1
fi

mkdir -p "$APP_DIR"
rm -rf "$APP_DIR/Skein.app"
ditto "$TMP/Skein.app" "$APP_DIR/Skein.app"
echo "설치: $APP_DIR/Skein.app"

if [ "${SKEIN_NO_OPEN:-}" != 1 ]; then
  # 앱만 끈다. 에이전트를 붙잡는 키퍼(`skein keep`)는 그대로 둬서, 새 판으로 바꿔도 에이전트는 꺼지지 않는다.
  # -a: Skein의 터미널 안에서 이 줄을 실행하면 앱이 이 스크립트의 조상이라 pkill이 기본으로 빼고 고른다
  if pkill -a -f "MacOS/skein$"; then sleep 1; fi
  open "$APP_DIR/Skein.app"
fi
