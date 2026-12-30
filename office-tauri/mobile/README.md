# Skein 폰 앱

맥에서 도는 Skein의 에이전트를 폰에서 보고, 말을 걸고, 허락하는 Flutter 앱이에요.
무엇을 할 수 있는지는 [맨 위 README의 「주머니 속 Skein」](../../README.md#주머니-속-skein)에 있어요.

## 깔기

[Flutter](https://flutter.dev) 3.41 이상이 필요해요. 폰을 USB로 맥에 이어 두고:

```sh
flutter run --release
```

아이폰은 처음 한 번 `open ios/Runner.xcworkspace`로 Xcode를 열어 Signing & Capabilities에서 서명 팀을 골라요.
깐 뒤에는 맥 Skein의 `설정 → 폰 연결`에서 QR을 띄워 폰 앱으로 찍어요.

## 시험

맥의 브리지와 진짜로 붙어 보는 시험이에요. 먼저 `office-tauri/src-tauri`에서 `cargo build`를 하고:

```sh
SKEIN_BIN=$PWD/../src-tauri/target/debug/skein flutter test
```

고칠 곳과 맥과 주고받는 말은 [CLAUDE.md](../../CLAUDE.md)의 「폰 연결」 줄에 있어요.
