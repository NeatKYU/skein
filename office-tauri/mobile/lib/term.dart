// 자리의 터미널: 맥 키퍼에 붙어 화면을 받는다. 폰 크기로 자리 크기를 바꾸고, 내려가면(목록으로 가거나 대화로 바꾸면) 떨어진다
// (맥 Skein 화면이 제 크기로 돌아간다). 보기만 한다: 폰 자판으로 터미널에 바로 치지 않는다 (한글 조합이 깨진다). 글은 입력칸이 보낸다.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:xterm/xterm.dart';

import 'link.dart';
import 'theme.dart';

/// 다시 붙을 때(키퍼가 지금 화면을 다시 보낸다) 먼저 비운다. xterm 4.0.0은 ESC c(처음 상태로)를 모르는 체해서
/// (2026-12-17 폰 점검 MF6: 셸 자리에 다시 붙으면 위로 넘긴 줄이 두 번 쌓였다) 하나씩: 대체 화면에서 나오기 · 글자 모양 ·
/// 마우스 알림 끄기 (끝난 Claude가 켜 둔 채면 셸에 휠 글자가 들어간다) · 커서 보이기 · 화면과 위로 넘긴 줄 지우기
const _fresh = '\x1b[?1049l\x1b[0m\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?25h\x1b[H\x1b[2J\x1b[3J';

/// 터미널: 붙으면 지금 화면부터 받고, 내려가면(목록으로 · 대화로 바꿈) 떨어진다
class TermView extends StatefulWidget {
  const TermView({super.key, required this.link, required this.id, required this.onEnded});
  final Link link;
  final String id;

  /// 끝남 · 오류(그 말), 다시 붙음(null)
  final void Function(String? why) onEnded;

  @override
  State<TermView> createState() => _TermViewState();
}

class _TermViewState extends State<TermView> {
  late final terminal = Terminal(maxLines: 2000, onResize: _resized, onOutput: _scrolled);
  late final ByteConversionSink _utf8 = const Utf8Decoder(allowMalformed: true).startChunkedConversion(_Into(terminal));
  StreamSubscription? _out, _ev;
  Timer? _size;
  bool _attached = false;

  Link get link => widget.link;

  @override
  void initState() {
    super.initState();
    _out = link.output.listen((d) {
      if (link.attached == widget.id) _utf8.add(d);
    });
    _ev = link.events.listen((m) {
      if (m['id'] != null && m['id'] != widget.id) return;
      switch (m['t']) {
        case 'attached':
          // 맥이 붙었다고 알린 뒤에 지금 화면을 보낸다 (중계로 다시 붙을 때 `Link`가 다시 붙여도 여기서 비운다)
          terminal.write(_fresh);
          widget.onEnded(null);
        case 'ended' when m['slow'] == true:
          _attach(); // 폰이 화면을 못 따라왔다: 지금 화면부터 다시
        case 'ended':
          widget.onEnded('이 자리가 끝났어요');
        case 'error':
          widget.onEnded(m['error'] as String? ?? '이 자리에 붙지 못했어요');
      }
    });
    // 첫 크기를 재고 붙는다 (크기가 처음과 같으면 onResize가 오지 않는다)
    WidgetsBinding.instance.addPostFrameCallback(
      (_) => Future.delayed(const Duration(milliseconds: 80), () {
        if (mounted && !_attached) _attach();
      }),
    );
  }

  void _attach() {
    _attached = true;
    link.attach(widget.id, terminal.viewHeight, terminal.viewWidth, dark: C.dark);
  }

  /// 터미널이 크기를 재는 도중(레이아웃 중)에 불린다. 그 자리에서 터미널에 쓰면 Flutter가 오류를 내고
  /// (붙기 요청도 못 가서 화면이 비었다), 붙기·크기 바꾸기는 그 화면을 다 그린 뒤에 한다. 자판이 올라오는 동안처럼 크기가
  /// 이어서 바뀌면 멎은 뒤에 한 번만 알린다 (알릴 때마다 에이전트가 화면을 다시 그린다).
  void _resized(int cols, int rows, int pw, int ph) {
    _size?.cancel();
    _size = Timer(const Duration(milliseconds: 90), () {
      if (!mounted) return;
      if (!_attached) {
        _attach();
      } else {
        link.resize(terminal.viewHeight, terminal.viewWidth);
      }
    });
  }

  /// 터미널이 내보내는 것 중 휠(위·아래로 넘기기)만 맥에 보낸다. 묻는 말의 답은 키퍼가 하고, 누르기는 보내지 않는다.
  static final _wheel = RegExp(r'^\x1b\[(<6[45];\d+;\d+[Mm]|M[`a])');

  void _scrolled(String data) {
    if (_wheel.hasMatch(data)) link.input(data);
  }

  @override
  void dispose() {
    _size?.cancel();
    _out?.cancel();
    _ev?.cancel();
    if (link.attached == widget.id) link.detach();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => TermCard(
    child: TerminalView(
      terminal,
      theme: termTheme,
      readOnly: true,
      autoResize: true,
      padding: const EdgeInsets.fromLTRB(10, 10, 10, 6),
      textStyle: const TerminalStyle(fontSize: 11.5, fontFamily: 'D2Coding'),
      cursorType: TerminalCursorType.verticalBar,
    ),
  );
}

/// 터미널이 놓이는 카드 (붙기 전에는 빈 카드)
class TermCard extends StatelessWidget {
  const TermCard({super.key, this.child});
  final Widget? child;

  @override
  Widget build(BuildContext context) => Container(
    margin: const EdgeInsets.all(8),
    clipBehavior: Clip.antiAlias,
    decoration: BoxDecoration(color: termTheme.background, borderRadius: BorderRadius.circular(20)),
    child: child ?? const SizedBox.expand(),
  );
}

/// 터미널에 보내는 키 (폰 자판에 없는 것)
class TermKeys extends StatelessWidget {
  const TermKeys({super.key, required this.onKey});
  final void Function(String)? onKey;

  @override
  Widget build(BuildContext context) {
    Widget key(String label, String data) => Expanded(
      child: Press(
        onTap: onKey == null ? null : () => onKey!(data),
        child: Container(
          height: 44,
          alignment: Alignment.center,
          decoration: BoxDecoration(color: C.surface, borderRadius: BorderRadius.circular(14)),
          child: Text(label, style: type(14.5, color: onKey == null ? C.muted : C.text2)),
        ),
      ),
    );
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 12),
      child: Row(
        spacing: 8,
        children: [key('Esc', '\x1b'), key('↑', '\x1b[A'), key('↓', '\x1b[B'), key('Enter', '\r')],
      ),
    );
  }
}

/// D2Coding에 없어서 안드로이드가 이모지(노란 동그라미)·빈 네모로 그리는 Claude 기호를 D2Coding에 있는 한 칸짜리 글자로 바꾼다.
/// ⏺ 답 앞 점, ⏵⏵ 권한 건너뛰기, ⏸ 계획 모드, ⎿ 도구 결과 가지, ⧉ 고른 줄
const _swaps = {'⏺': '●', '⏵': '▸', '⏸': '‖', '⎿': '└', '⧉': '□'};
final _swapRe = RegExp('[⏺⏵⏸⎿⧉]');

String swapSymbols(String s) => _swapRe.hasMatch(s) ? s.replaceAllMapped(_swapRe, (m) => _swaps[m[0]]!) : s;

/// 풀린 글을 터미널에 넣는다
class _Into implements Sink<String> {
  _Into(this.t);
  final Terminal t;
  @override
  void add(String s) => t.write(swapSymbols(s));
  @override
  void close() {}
}
