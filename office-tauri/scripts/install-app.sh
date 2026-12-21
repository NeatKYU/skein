#!/bin/bash
# Skein(예전 이름 ggl office)을 빌드해서 /Applications에 깐다 (Finder의 응용 프로그램·Launchpad·Spotlight에 보이게).
#   sh scripts/install-app.sh            → 빌드 + 설치
#   sh scripts/install-app.sh --open     → 설치한 앱을 뒤에서 켠다 (떠 있던 Skein은 끄고)
#   sh scripts/install-app.sh --release  → 정식 설정으로 빌드한다 (느리지만 가장 작고 빠른 앱. 판을 올렸을 때, 남이 처음 깔 때)
# 보통은 가벼운 설정(src-tauri/Cargo.toml의 [profile.local])으로 바뀐 곳만 다시 빌드한다
# (2026-12-21 「점점 앱을 다시 설치하는게 오래걸리는데」: 정식 설정은 화면 한 줄만 고쳐도 앱 전체를 코어 하나로 다시 묶는다)
set -euo pipefail
cd "$(dirname "$0")/.."

PROFILE=local
OPEN=0
for arg in "$@"; do
  case "$arg" in
    --open) OPEN=1 ;;
    --release) PROFILE=release ;;
    *) echo "모르는 값: $arg (--open, --release만 받아요)" >&2; exit 2 ;;
  esac
done

APP="Skein.app"
APP_DIR=/Applications
[[ -w $APP_DIR ]] || APP_DIR="$HOME/Applications"

npx tauri build --bundles app -- --profile "$PROFILE"
# 홀더(skein-hold, 창마다 에이전트의 PTY를 쥔다): tauri가 src/bin의 실행 파일도 앱 안에 넣는다. 안 넣었으면 직접 넣는다
BUNDLE="src-tauri/target/$PROFILE/bundle/macos/$APP"
if [[ ! -x $BUNDLE/Contents/MacOS/skein-hold ]]; then
  cp "src-tauri/target/$PROFILE/skein-hold" "$BUNDLE/Contents/MacOS/skein-hold"
fi
# 늘 같은 자체 서명 (sign-app.sh): 빌드마다 바뀌는 임시 서명이면 macOS가 폴더 허락(바탕화면·문서·다운로드…)을
# 다시 깔 때마다 잊어서, 키퍼의 에이전트가 그 폴더를 건드릴 때마다 또 물었다
bash scripts/sign-app.sh "$BUNDLE" ||
  echo "경고: 서명하지 못했어요. 이번 판은 폴더 허락을 다시 물을 수 있어요" >&2
mkdir -p "$APP_DIR"
rm -rf "$APP_DIR/$APP"
ditto "$BUNDLE" "$APP_DIR/$APP"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$APP_DIR/$APP"
echo "설치: $APP_DIR/$APP ($PROFILE)"

if [[ $OPEN == 1 ]]; then
  # 앱만 끈다. 키퍼(`skein keep`)는 같은 실행 파일이지만 끄면 그 안의 에이전트가 모두 꺼진다.
  # -a: 이 스크립트를 Skein의 창(에이전트) 안에서 돌리면 앱은 이 스크립트의 조상(앱 → 키퍼 → 홀더 → 셸)이라
  # pkill이 기본으로 빼고 고른다 (2026-12-10 다시 깔았는데 앱이 안 꺼져서 새 판이 안 켜졌다)
  pkill -a -f "MacOS/skein$" && sleep 1 || true
  open -g "$APP_DIR/$APP"
fi
