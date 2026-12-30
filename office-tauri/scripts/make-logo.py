# Skein 로고 그리기: 실 세 가닥이 판 한쪽 끝에서 들어와 엉키지 않고 S를 그린 뒤 반대쪽 끝으로 나간다.
# 2026-12-30 캔버스 「Skein 시안 모음」 › 로고 (12-30)의 1-3b (남색 · 강철 · 테라코타). 그 전에는 파랑 바탕의 꼬인 매듭이었다.
#   src/assets/logo.svg       밝은 모드: 흰 판 (앱 아이콘. 화면 왼쪽 위 · 설정 로고는 make-icon.sh가 찍은 logo-128.png)
#   src/assets/logo-dark.svg  다크 모드: 짙은 남색 판
#   --phone <폴더>: 폰 앱 아이콘 바탕 그림 (모서리 없이 꽉 찬 네모, mobile/scripts/make-icons.sh가 쓴다)
#     icon.svg · icon-dark.svg (아이폰 밝게 · 다크) · icon-android.svg 밝게, S를 2/3로 (안드로이드 적응형 아이콘은 108 중 72만 보인다)
# 세 가닥은 가운데 줄 하나를 STEP씩 옆으로 민 것이라 굽이마다 사이가 똑같다.
# 쓰는 법: cd office-tauri && python3 scripts/make-logo.py && sh scripts/make-icon.sh
import os
import sys

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src", "assets")
C = 512         # 칸 1024의 가운데
R = 160         # 가운데 가닥이 도는 반지름
STEP = 108      # 가닥 사이 (가운데에서 가운데)
WIDTH = 94      # 가닥 굵기
FLAT = 20       # 굽이가 끝나고 가운데를 건너는 곧은 부분의 반
FAR = 1200      # 가닥 끝: 판 밖으로 넉넉히 나가고 판이 자른다 (S를 줄여 그려도 끝이 안 보이게)
CORNER = 229    # 판 모서리

# 가닥은 위 굽이의 안쪽부터. 테라코타는 앱 강조색(app.css --brand)보다 조금 깊다
LIGHT = {"tile": ("#FFFFFF", "#ECEEF1"), "edge": "rgba(20,24,32,.10)", "yarn": ("#C75F3E", "#8294A9", "#24344A")}
DARK = {"tile": ("#252B34", "#191E26"), "edge": "rgba(255,255,255,.10)", "yarn": ("#D9744F", "#6C7F96", "#D5DAE1")}


def strand(i):
    """위 굽이는 왼쪽으로, 아래 굽이는 오른쪽으로 돈다. 바깥으로 민 만큼 위에서는 커지고 아래에서는 작아진다"""
    off = (i - 1) * STEP
    up, down = R + off, R - off
    left, right = C - FLAT, C + FLAT
    return (f"M{C + FAR} {C - 2 * R - off}H{left}A{up} {up} 0 0 0 {left} {C + off}"
            f"H{right}A{down} {down} 0 0 1 {right} {C + 2 * R - off}H{C - FAR}")


def icon(path, note, look, *, corner=CORNER, k=1.0):
    """corner 0이면 모서리 없는 네모 (폰: 모서리는 폰이 깎는다). k = S의 크기"""
    top, bottom = look["tile"]
    yarn = "\n".join(f'    <path d="{strand(i)}" stroke="{c}"/>' for i, c in enumerate(look["yarn"]))
    size = f' transform="translate({C} {C}) scale({k:.4f}) translate(-{C} -{C})"' if k != 1 else ""
    edge = f'  <rect x="3" y="3" width="1018" height="1018" rx="{corner - 3}" fill="none" stroke="{look["edge"]}" stroke-width="6"/>\n' if corner else ""
    with open(path, "w") as f:
        f.write(f"""<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
<!-- {note} scripts/make-logo.py가 만든다. 손으로 고치지 말고 스크립트를 고친다. -->
  <defs>
    <linearGradient id="tile" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{bottom}"/></linearGradient>
    <clipPath id="cut"><rect width="1024" height="1024" rx="{corner}"/></clipPath>
  </defs>
  <rect width="1024" height="1024" rx="{corner}" fill="url(#tile)"/>
{edge}  <g clip-path="url(#cut)"><g fill="none" stroke-width="{WIDTH}"{size}>
{yarn}
  </g></g>
</svg>
""")


if "--phone" in sys.argv:
    to = sys.argv[sys.argv.index("--phone") + 1]
    icon(os.path.join(to, "icon.svg"), "Skein 폰 앱 아이콘 (밝게).", LIGHT, corner=0)
    icon(os.path.join(to, "icon-dark.svg"), "Skein 폰 앱 아이콘 (다크 모드).", DARK, corner=0)
    icon(os.path.join(to, "icon-android.svg"), "Skein 안드로이드 아이콘 바탕.", LIGHT, corner=0, k=2 / 3)
    print(f"{to} 에 폰 아이콘 그림을 만들었어요")
else:
    icon(os.path.join(OUT, "logo.svg"), "Skein 로고 (밝은 모드): 흰 판을 지나며 S를 그리는 실 세 가닥.", LIGHT)
    icon(os.path.join(OUT, "logo-dark.svg"), "Skein 로고 (다크 모드): 짙은 남색 판.", DARK)
    print("src/assets/logo.svg, logo-dark.svg 를 새로 만들었어요")
