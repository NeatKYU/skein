// 색 · 글자 · 여러 화면이 같이 쓰는 조각(얼굴, 도는 고리)과 앱 틀. 색은 맥 Skein의 어둡게 · 밝게 테마(app.css)와 같고, 어느 쪽인지는
// 설정(settings_page.dart)에서 고른다. 상태 색은 herdr · Skein과 같은 catppuccin mocha · latte.
import 'dart:async';
import 'dart:math';

import 'package:flutter/material.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:xterm/xterm.dart';

import 'icons.dart';

/// 지금 쓰는 색 (앞이 어둡게, 뒤가 밝게). 밝게에서 작은 글자로도 쓰는 색(`text2` · `muted` · `ask`)은 바탕과 대비가 4.5를 넘게
/// 맥보다 조금 진하다
class C {
  /// 어두운 화면인지. 앱 틀(`SkeinFrame`)이 정하고, 바뀌면 화면 전체를 다시 그린다
  static bool dark = true;
  static Color _of(int onDark, int onLight) => Color(dark ? onDark : onLight);

  static Color get bg => _of(0xff212224, 0xffe2e3e6);

  /// 답 말풍선 · 입력칸 · 아래에서 올라오는 칸 · 설정의 카드
  static Color get surface => _of(0xff2c2d31, 0xfff1f2f4);

  /// 잠깐 떠 있는 알림
  static Color get surface2 => _of(0xff33353b, 0xfffafbfc);
  static Color get line => _of(0xff3e4147, 0xffd5d7db);

  /// 멈추기 단추 · 인용 줄 (맥 --line-2)
  static Color get line2 => _of(0xff4d5159, 0xffc2c5cb);

  /// 내 말풍선 (맥 --brand-soft)
  static Color get soft => _of(0xff47342d, 0xfff0dcd3);

  /// 답 말풍선 안의 코드 · 표
  static Color get code => _of(0xff232427, 0xffe4e6ea);

  /// 허락 칸의 거절 · 보기 단추
  static Color get plain => _of(0xff3a3c42, 0xffe0e2e6);

  /// 허락을 기다리는 줄의 바탕, 기다리는 수의 동그라미
  static Color get askRow => _of(0xff362d31, 0xfff3dde3);
  static Color get askSoft => _of(0xff4a3540, 0xfff6d5dd);
  static Color get text => _of(0xffedebe7, 0xff25272c);
  static Color get text2 => _of(0xffbdb8b0, 0xff4a4e56);
  static Color get muted => _of(0xff9c9890, 0xff61666f);
  static Color get brand => _of(0xffe48a69, 0xffcc6a4a);
  static Color get onBrand => _of(0xff1d1410, 0xffffffff);

  /// 브랜드 색 글자 (링크 · 「다시 연결」, 맥 --brand-ink)
  static Color get brandInk => _of(0xffe48a69, 0xffa5462a);
  static Color get work => _of(0xfff9e2af, 0xffdf8e1d);
  static Color get ask => _of(0xfff38ba8, 0xffc00d35);
  static Color get done => _of(0xff94e2d5, 0xff179299);
  static Color get idle => _of(0xff7f849c, 0xff9ca0b0);

  /// 고친 줄 수 (+N)
  static Color get add => _of(0xffa6e3a1, 0xff17663a);
}

/// 앱 아이콘(`logo`) · 글자 로고(`wordmark`) 그림: 밝게는 맥 Skein처럼 따로 있다
String brand(String name) => 'assets/brand/$name${C.dark ? '' : '-light'}.png';

/// 화면 모드 (설정 › 화면). 처음은 어둡게
enum Look { dark, light, phone }

final look = ValueNotifier(Look.dark);
const _lookKey = 'look';

/// 고른 화면 모드를 첫 그림 전에 읽는다 (다른 색이 번쩍이지 않게). 못 읽어도 앱은 켠다
Future<void> loadLook() async {
  try {
    final saved = (await SharedPreferences.getInstance()).getString(_lookKey);
    look.value = Look.values.asNameMap()[saved] ?? Look.dark;
  } catch (_) {}
}

void pickLook(Look v) {
  look.value = v;
  SharedPreferences.getInstance().then((p) => p.setString(_lookKey, v.name));
}

/// 앱 틀: 고른 화면 모드로 색(`C`)을 정한다
class SkeinFrame extends StatefulWidget {
  const SkeinFrame({super.key, required this.home});
  final Widget home;

  @override
  State<SkeinFrame> createState() => _SkeinFrameState();
}

class _SkeinFrameState extends State<SkeinFrame> with WidgetsBindingObserver {
  bool get _dark => switch (look.value) {
    Look.dark => true,
    Look.light => false,
    Look.phone => WidgetsBinding.instance.platformDispatcher.platformBrightness == Brightness.dark,
  };

  @override
  void initState() {
    super.initState();
    C.dark = _dark;
    look.addListener(_paint);
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    look.removeListener(_paint);
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangePlatformBrightness() => _paint();

  void _paint() {
    if (C.dark == _dark) return;
    C.dark = _dark;
    // 색은 위젯마다 `C`에서 바로 읽어서 누가 쓰는지 Flutter가 모른다: 모두 다시 그린다 (연 화면 · 스크롤 · 쓰던 글은 그대로)
    void all(Element e) {
      e.markNeedsBuild();
      e.visitChildren(all);
    }

    all(context as Element);
  }

  @override
  Widget build(BuildContext context) => MaterialApp(
    title: 'Skein',
    debugShowCheckedModeBanner: false,
    theme: skeinTheme(),
    themeAnimationStyle: AnimationStyle.noAnimation,
    builder: (context, child) => MediaQuery(data: _sane(MediaQuery.of(context)), child: child!),
    home: widget.home,
  );
}

/// 자판이 올라오고 내려가는 동안 폰이 바쁘면 iOS 쪽 Flutter가 한 장면쯤 엉뚱한 자판 여백을 준다 (시뮬레이터에서 −8,476). 그러면 홈 막대
/// 여백이 화면보다 커져서 그 장면에 입력칸이 사라진다: 있을 수 있는 값으로만 받는다
MediaQueryData _sane(MediaQueryData m) {
  final got = m.viewInsets.bottom, keys = got.clamp(0.0, m.size.height * .8);
  if (got == keys) return m;
  return m.copyWith(
    viewInsets: m.viewInsets.copyWith(bottom: keys),
    padding: m.padding.copyWith(bottom: max(0, m.viewPadding.bottom - keys)),
  );
}

Color statusColor(String s) => switch (s) {
  'working' || 'quiet' => C.work,
  'blocked' => C.ask,
  'done' => C.done,
  _ => C.idle,
};

/// 화면에는 쓰지 않는다 (상태는 링 색 · 점으로만, 2026-12-17 폰 점검 MF1). 읽어 주기(Semantics)에만
String statusText(String s) => switch (s) {
  'working' || 'quiet' => '일하는 중',
  'blocked' => '허락을 기다려요',
  'done' => '끝났어요',
  'idle' => '쉬는 중',
  _ => '모름',
};

/// 글자 (자간은 크기의 −1%, 줄 간격은 글자 위아래로 똑같이: 2026-12-21 시안과 같게)
TextStyle type(
  double size, {
  Color? color,
  FontWeight weight = FontWeight.w400,
  double height = 1.3,
  double track = -.01,
}) => TextStyle(
  fontSize: size,
  color: color ?? C.text,
  fontWeight: weight,
  height: height,
  letterSpacing: size * track,
  leadingDistribution: TextLeadingDistribution.even,
);

/// 명령 · 파일 이름 · 코드. D2Coding은 같은 크기라도 옆의 글보다 작고 좁게 생겨서 키운다
TextStyle mono(double size, {Color? color, double height = 1.45}) => TextStyle(
  fontFamily: 'D2Coding',
  fontSize: size * 1.1,
  color: color ?? C.text,
  fontWeight: FontWeight.w400,
  height: height,
  letterSpacing: 0,
  leadingDistribution: TextLeadingDistribution.even,
);

/// 한글은 낱말 사이에서만 줄을 바꾼다 (글자 사이에 보이지 않는 이음표). 붙여 쓴 숫자 · 영문도 한 낱말이다 (「시즌3가」가 3 앞에서
/// 갈라졌다). `upTo`자가 넘는 낱말은 그 칸에서 넘칠 수 있어 그대로 둔다 (영문이 붙어 길어진 것이면 한글끼리만 잇는다).
/// 그리는 글에만 쓴다: 복사 · 읽어 주기는 원래 글로. 이음표는 U+200D (U+2060은 자간이 있으면 iOS가 글 폭을 좁게 재서 끝 글자가 잘렸다)
String keepWords(String s, {int upTo = 12}) {
  String join(String w) => w.length > upTo ? w : w.replaceAll(_seam, '\u200d');
  return s.replaceAllMapped(_word, (m) {
    final w = m[0]!;
    return w.length > upTo ? w.replaceAllMapped(_hangul, (h) => join(h[0]!)) : join(w);
  });
}

final _word = RegExp('[A-Za-z0-9]*[가-힣][A-Za-z0-9가-힣]*');
final _hangul = RegExp('[가-힣]{2,}');

/// 이음표를 넣을 자리: 한글과 옆 글자 사이
final _seam = RegExp('(?<=[가-힣])(?=[A-Za-z0-9가-힣])|(?<=[A-Za-z0-9])(?=[가-힣])');

/// `keepWords`한 글의 모양: 자간이 이음표에도 한 번씩 붙어서 절반으로
TextStyle keptStyle(TextStyle s) => s.copyWith(letterSpacing: (s.letterSpacing ?? 0) / 2);

/// 한글 낱말을 지키는 글
class Words extends StatelessWidget {
  const Words(this.text, {super.key, required this.style, this.align, this.maxLines, this.upTo = 12});
  final String text;
  final TextStyle style;
  final TextAlign? align;
  final int? maxLines;
  final int upTo;

  @override
  Widget build(BuildContext context) => Text(
    keepWords(text, upTo: upTo),
    semanticsLabel: text,
    textAlign: align,
    maxLines: maxLines,
    overflow: maxLines == null ? null : TextOverflow.ellipsis,
    style: keptStyle(style),
    // 한글이 든 줄과 영문만 있는 줄의 높이가 같게
    strutStyle: StrutStyle.fromTextStyle(style, forceStrutHeight: true),
  );
}

/// 누르는 동안 옅어지는 단추 (물결 없이). `label`은 읽어 주기에만
class Press extends StatefulWidget {
  const Press({super.key, required this.onTap, required this.child, this.label, this.onLongPress});
  final VoidCallback? onTap, onLongPress;
  final Widget child;
  final String? label;

  @override
  State<Press> createState() => _PressState();
}

class _PressState extends State<Press> {
  bool _down = false;

  void _set(bool v) {
    if (_down != v) setState(() => _down = v);
  }

  @override
  Widget build(BuildContext context) => Semantics(
    button: true,
    enabled: widget.onTap != null,
    label: widget.label,
    excludeSemantics: widget.label != null,
    onTap: widget.onTap,
    child: GestureDetector(
      behavior: HitTestBehavior.opaque,
      excludeFromSemantics: true,
      onTap: widget.onTap,
      onLongPress: widget.onLongPress,
      onTapDown: widget.onTap == null ? null : (_) => _set(true),
      onTapUp: (_) => _set(false),
      onTapCancel: () => _set(false),
      child: AnimatedOpacity(
        opacity: _down ? .55 : 1,
        duration: Duration(milliseconds: _down ? 0 : 160),
        child: widget.child,
      ),
    ),
  );
}

ThemeData skeinTheme() => ThemeData(
  colorScheme: ColorScheme.fromSeed(seedColor: C.brand, brightness: C.dark ? Brightness.dark : Brightness.light)
      .copyWith(
        surface: C.bg,
        onSurface: C.text,
        onSurfaceVariant: C.text2,
        primary: C.brand,
        onPrimary: C.onBrand,
        secondary: C.brand,
        outline: C.line,
      ),
  scaffoldBackgroundColor: C.bg,
  appBarTheme: AppBarTheme(backgroundColor: C.bg, foregroundColor: C.text, elevation: 0, scrolledUnderElevation: 0),
);

/// 머리 왼쪽의 ‹
class BackPress extends StatelessWidget {
  const BackPress({super.key, required this.onTap});
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Press(
    onTap: onTap,
    label: '목록으로',
    child: SizedBox.square(
      dimension: 44,
      child: Center(child: SkIcon(Ic.left, size: 24, stroke: 2, color: C.text)),
    ),
  );
}

/// 대화창 색: 맥 Skein 대화창(AgentTerminal.tsx의 DARK · LIGHT)과 같다
TerminalTheme get termTheme => C.dark ? _termDark : _termLight;

const _termDark = TerminalTheme(
  cursor: Color(0xffe48a69),
  selection: Color(0x40e48a69),
  foreground: Color(0xffcdd6f4),
  background: Color(0xff2c2d31),
  black: Color(0xff585a6e),
  red: Color(0xfff38ba8),
  green: Color(0xffa6e3a1),
  yellow: Color(0xfff9e2af),
  blue: Color(0xff89b4fa),
  magenta: Color(0xfff5c2e7),
  cyan: Color(0xff94e2d5),
  white: Color(0xffbac2de),
  brightBlack: Color(0xff6c6f85),
  brightRed: Color(0xfff38ba8),
  brightGreen: Color(0xffa6e3a1),
  brightYellow: Color(0xfff9e2af),
  brightBlue: Color(0xff89b4fa),
  brightMagenta: Color(0xfff5c2e7),
  brightCyan: Color(0xff94e2d5),
  brightWhite: Color(0xffa6adc8),
  searchHitBackground: Color(0xfff9e2af),
  searchHitBackgroundCurrent: Color(0xffe48a69),
  searchHitForeground: Color(0xff1e1e2e),
);

const _termLight = TerminalTheme(
  cursor: Color(0xffcc6a4a),
  selection: Color(0x40cc6a4a),
  foreground: Color(0xff3a3d46),
  background: Color(0xfff1f2f4),
  black: Color(0xff5c5f77),
  red: Color(0xffd20f39),
  green: Color(0xff40a02b),
  yellow: Color(0xffdf8e1d),
  blue: Color(0xff1e66f5),
  magenta: Color(0xffea76cb),
  cyan: Color(0xff179299),
  white: Color(0xffacb0be),
  brightBlack: Color(0xff6c6f85),
  brightRed: Color(0xffd20f39),
  brightGreen: Color(0xff40a02b),
  brightYellow: Color(0xffdf8e1d),
  brightBlue: Color(0xff1e66f5),
  brightMagenta: Color(0xffea76cb),
  brightCyan: Color(0xff179299),
  brightWhite: Color(0xffbcc0cc),
  searchHitBackground: Color(0xffdf8e1d),
  searchHitBackgroundCurrent: Color(0xffcc6a4a),
  searchHitForeground: Color(0xffffffff),
);

/// 자리의 얼굴: 회사 아이콘 + 상태 링 (맥 Skein 목록과 같은 말). 일하는 중은 링 둘레가 은은하게 빛나고,
/// 허락 기다림 · 끝남(안 읽음)은 링 바깥 모서리에 점(아이콘을 가리지 않는다), 쉬는 에이전트는 아이콘을 옅게, 쉬는데 뒤에서 도는 일이
/// 있으면 일하는 색 점선 링. 터미널(`shell`)은 둥근 네모.
/// 폰에는 Claude · Codex 아이콘만 있다 (맥 brandIcons.tsx를 96px로 찍은 것). 다른 에이전트는 로봇 아이콘
class Face extends StatelessWidget {
  const Face({super.key, required this.kind, required this.status, this.size = 46, this.on, this.behind = false});

  /// 에이전트 종류, 터미널이면 `shell`
  final String kind;
  final String status;
  final double size;

  /// 얼굴이 놓인 바탕 (모서리 점의 테두리 색, 처음은 `C.bg`)
  final Color? on;

  /// 뒤에서 도는 일이 있다
  final bool behind;

  @override
  Widget build(BuildContext context) {
    final shell = kind == 'shell';
    final idle = !const {'working', 'quiet', 'blocked', 'done'}.contains(status);
    final dashed = status == 'quiet' || (idle && behind);
    final ring = dashed ? C.work : statusColor(status);
    final icon = size * .54;
    final asset = switch (kind) {
      'claude' => 'assets/brand/claude.png',
      'codex' => 'assets/brand/codex.png',
      _ => null,
    };
    return Semantics(
      label: shell ? '터미널' : (idle && behind ? '쉬는 중, 뒤에서 도는 일이 있어요' : statusText(status)),
      child: SizedBox.square(
        dimension: size,
        child: Stack(
          clipBehavior: Clip.none,
          fit: StackFit.expand,
          children: [
            if (status == 'working' && !shell) _Glow(size),
            if (shell)
              DecoratedBox(
                decoration: BoxDecoration(color: C.surface, borderRadius: BorderRadius.circular(size * .32)),
                child: Center(
                  child: SkIcon(Ic.term, size: size * .46, color: C.muted),
                ),
              )
            else
              CustomPaint(
                painter: _RingPainter(C.surface, ring, idle || dashed ? 1.5 : (size >= 40 ? 2.5 : 2), dashed),
                child: Center(
                  child: asset != null
                      ? Image.asset(asset, width: icon, height: icon, opacity: AlwaysStoppedAnimation(idle ? .55 : 1))
                      : Icon(
                          Icons.smart_toy_outlined,
                          size: icon,
                          color: C.text2.withValues(alpha: idle ? .55 : 1),
                        ),
                ),
              ),
            if (!shell && (status == 'blocked' || status == 'done'))
              Positioned(right: -1, top: -1, child: _Dot(ring, on ?? C.bg, size >= 40 ? 13 : 11)),
          ],
        ),
      ),
    );
  }
}

/// 링 바깥 모서리의 점 (바탕색 테두리로 링과 떨어져 보인다)
class _Dot extends StatelessWidget {
  const _Dot(this.color, this.on, this.size);
  final Color color, on;
  final double size;

  @override
  Widget build(BuildContext context) => Container(
    width: size,
    height: size,
    padding: EdgeInsets.all(size >= 13 ? 2.5 : 2),
    decoration: BoxDecoration(color: on, shape: BoxShape.circle),
    child: DecoratedBox(
      decoration: BoxDecoration(color: color, shape: BoxShape.circle),
    ),
  );
}

class _RingPainter extends CustomPainter {
  const _RingPainter(this.fill, this.ring, this.width, this.dashed);
  final Color fill, ring;
  final double width;
  final bool dashed;

  @override
  void paint(Canvas canvas, Size size) {
    final center = size.center(Offset.zero), r = size.width / 2 - width / 2;
    canvas.drawCircle(center, r, Paint()..color = fill);
    final line = Paint()
      ..color = ring
      ..style = PaintingStyle.stroke
      ..strokeWidth = width;
    if (!dashed) {
      canvas.drawCircle(center, r, line);
      return;
    }
    // 한 칸 약 7px, 그 가운데 60%를 긋는다
    final n = (2 * pi * r / 7).round();
    for (var i = 0; i < n; i++) {
      canvas.drawArc(Rect.fromCircle(center: center, radius: r), 2 * pi * i / n, 2 * pi / n * .6, false, line);
    }
  }

  @override
  bool shouldRepaint(_RingPainter o) => o.fill != fill || o.ring != ring || o.width != width || o.dashed != dashed;
}

/// 일하는 에이전트의 링 둘레 빛. 1.6초에 한 번 밝아졌다 어두워진다
class _Glow extends StatefulWidget {
  const _Glow(this.size);
  final double size;

  @override
  State<_Glow> createState() => _GlowState();
}

class _GlowState extends State<_Glow> {
  bool _on = false;

  void _tick() => setState(() {});

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    // 다른 화면에 가려졌거나 아이폰의 「동작 줄이기」면 가만히 밝혀 둔다
    final on = TickerMode.valuesOf(context).enabled && !MediaQuery.disableAnimationsOf(context);
    if (on == _on) return;
    _on = on;
    on ? _beat.addListener(_tick) : _beat.removeListener(_tick);
  }

  @override
  void dispose() {
    if (_on) _beat.removeListener(_tick);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Opacity(
    opacity: _on ? _beat.value : 1,
    child: DecoratedBox(
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        boxShadow: [BoxShadow(color: C.work.withValues(alpha: .38), blurRadius: widget.size * .24)],
      ),
    ),
  );
}

/// 빛의 박자: 모든 얼굴이 하나를 같이 써서 같이 밝아진다. 초당 20번이면 충분히 부드럽고(화면 새로 그리기의 3분의 1),
/// 빛나는 얼굴이 없으면 타이머도 없다
final _beat = _Beat();

class _Beat extends ChangeNotifier {
  Timer? _timer;

  double get value => .625 + .375 * cos(2 * pi * (DateTime.now().millisecondsSinceEpoch % 1600) / 1600);

  @override
  void addListener(VoidCallback listener) {
    super.addListener(listener);
    _timer ??= Timer.periodic(const Duration(milliseconds: 50), (_) => notifyListeners());
  }

  @override
  void removeListener(VoidCallback listener) {
    super.removeListener(listener);
    if (hasListeners) return;
    _timer?.cancel();
    _timer = null;
  }
}

/// 일하는 중 고리 (0.9초에 한 바퀴)
class Spin extends StatefulWidget {
  const Spin({super.key, this.size = 17, this.color});
  final double size;
  final Color? color;

  @override
  State<Spin> createState() => _SpinState();
}

class _SpinState extends State<Spin> with SingleTickerProviderStateMixin {
  late final _turn = AnimationController(vsync: this, duration: const Duration(milliseconds: 900))..repeat();

  @override
  void dispose() {
    _turn.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Semantics(
    label: '하는 중',
    child: RotationTransition(
      turns: _turn,
      child: CustomPaint(size: Size.square(widget.size), painter: _SpinPainter(widget.color ?? C.work)),
    ),
  );
}

class _SpinPainter extends CustomPainter {
  const _SpinPainter(this.color);
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 24);
    final line = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 3
      ..strokeCap = StrokeCap.round;
    const at = Offset(12, 12);
    canvas.drawCircle(at, 9, line..color = color.withValues(alpha: .22));
    canvas.drawArc(Rect.fromCircle(center: at, radius: 9), -pi / 2, pi / 2, false, line..color = color);
  }

  @override
  bool shouldRepaint(_SpinPainter o) => o.color != color;
}
