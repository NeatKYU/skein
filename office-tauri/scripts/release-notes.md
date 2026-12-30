## 설치

**터미널 한 줄 (추천).** 이 맥에 맞는 것으로 경고 창 없이 깔리고 바로 켜져요. 이미 쓰고 있으면 앱 왼쪽 아래에 뜨는 카드에서 「업데이트」만 누르면 돼요 (0.14.0까지는 이 줄로).

```sh
curl -fsSL https://raw.githubusercontent.com/NeatKYU/skein/main/install.sh | sh
```

**또는 dmg로.**

1. 내 맥에 맞는 파일을 받아 열어요. 사과 메뉴의 「이 Mac에 관하여」에서 칩이 `Apple M…`이면 Apple Silicon이에요.
   - **Apple Silicon (M1부터)**: [Skein-@VERSION@-macos-apple-silicon.dmg](https://github.com/NeatKYU/skein/releases/download/skein-v@VERSION@/Skein-@VERSION@-macos-apple-silicon.dmg)
   - **Intel**: [Skein-@VERSION@-macos-intel.dmg](https://github.com/NeatKYU/skein/releases/download/skein-v@VERSION@/Skein-@VERSION@-macos-intel.dmg)
2. `Skein`을 옆의 `Applications` 폴더로 끌어다 놓아요.
3. 응용 프로그램에서 Skein을 열면 「Apple에서 확인할 수 없음」 창이 떠요. **완료**를 누르고
   `시스템 설정 → 개인정보 보호 및 보안` 맨 아래에서 **그래도 열기**를 눌러요. 처음 한 번만 하면 돼요.

아직 애플 공증을 받지 않은 앱이라 뜨는 창이에요. Assets의 zip 파일은 터미널 설치와 앱 안 업데이트가 쓰는 것이라 받지 않아도 돼요.
