// 허락 · 고르는 창 (2026-12-21 새 모양, 시안 1-3): 맥이 에이전트 화면에서 읽은 창(`prompt.rs`의 Window)이 입력칸 자리에 올라온다.
// 허락이면 물음 + 무엇을 허락하는지(명령 전체 · 파일 · 주소) + 허락 · 그 창의 다른 보기 · 거절, 고르는 창(AskUserQuestion)이면
// 물음 + 보기들. 글을 직접 써서 답하는 보기는 맨 아래 입력칸(`reply`)이 맡는다.
import 'dart:math';

import 'package:flutter/material.dart';

import 'icons.dart';
import 'theme.dart';

/// 창의 보기 하나 (`prompt.rs`의 Choice)
class Choice {
  Choice.fromJson(Map<String, dynamic> j)
    : n = (j['n'] as num?)?.toInt() ?? 0,
      text = j['text'] as String? ?? '',
      note = j['note'] as String? ?? '';

  final int n;

  /// 보기 글 그대로 (고를 때 맥이 화면과 견준다)와 그 끝의 흐린 설명
  final String text, note;

  /// 설명을 뺀 보기 이름
  String get name {
    if (note.isEmpty || !text.endsWith(note)) return text;
    final s = text.substring(0, text.length - note.length).trim();
    return s.isEmpty ? text : s;
  }
}

/// 보기의 이름과 종류 (yes · always · no · other): 맥 채팅 보기의 `choiceLabel`과 같다. 모르는 보기는 그 글 그대로
(String, String) choiceLabel(Choice c) {
  final t = c.text;
  bool m(String re) => RegExp(re, caseSensitive: false).hasMatch(t);
  if (m(r'^yes(, proceed)?( \(y\))?$')) return ('허락', 'yes');
  if (m(r"^no( \(esc\))?$|^no, and tell (claude|codex)")) return ('거절', 'no');
  if (m(r'^yes, allow all edits|^yes, and switch to accept edits')) return ('이번 대화에서 고치기 모두 허락', 'always');
  if (m(r'^yes, and always allow access to')) return ('이 폴더는 늘 허락', 'always');
  if (m(r'^yes, allow reading from')) return ('이번 대화에서 이 폴더 읽기 허락', 'always');
  if (m(r"^yes, and don'?t ask again")) return (m('command') ? '이 명령은 다시 묻지 않기' : '다시 묻지 않기', 'always');
  if (m(r'^yes, and switch to auto mode')) return ('허락하고 자동 모드로', 'always');
  return (c.name, 'other');
}

/// 허락 · 고르는 창 하나
class Asking {
  const Asking({
    this.choices = const [],
    this.what = '',
    this.text = '',
    this.mono = false,
    this.free,
    this.multi = false,
  });

  /// 맥의 `choices` 답
  factory Asking.fromJson(Map<String, dynamic> j) {
    final choices = [for (final c in j['choices'] as List? ?? const []) Choice.fromJson(c as Map<String, dynamic>)];
    final free = choices.where((c) => c.n == j['free']).firstOrNull;
    final multi = j['multi'] as bool? ?? false;
    final asked = j['asked'], tool = j['tool'];
    if (asked is Map<String, dynamic>) {
      return Asking(
        choices: choices,
        what: asked['what'] as String? ?? '',
        text: asked['text'] as String? ?? '',
        mono: asked['mono'] as bool? ?? false,
        free: free,
        multi: multi,
      );
    }
    // 2026-12-21 전의 맥: 대화 기록에서 기다리는 도구만 온다
    if (tool is Map<String, dynamic>) {
      return Asking(
        choices: choices,
        what: tool['name'] as String? ?? '',
        text: tool['target'] as String? ?? '',
        mono: true,
      );
    }
    return Asking(choices: choices);
  }

  /// 비어 있으면 창을 읽지 못한 것 (예전 맥 · 모르는 창)
  final List<Choice> choices;

  /// 명령이 아닌 일의 이름 (「파일 고치기」)
  final String what;

  /// 허락할 명령 · 파일 · 주소, 고르는 창이면 물음
  final String text;
  final bool mono;

  /// 글을 직접 써서 답하는 보기
  final Choice? free;

  /// 여럿 고르는 창: 고른 뒤 번호 없는 「Submit」 줄로 가야 해서 터미널에서 고른다
  final bool multi;

  /// 고르는 창 (허락 창의 Yes · No와 갈라야 한다: 물음의 「No」는 거절(Esc)이 아니라 고르는 보기다)
  bool get question => !mono && text.isNotEmpty;

  /// 같은 창 (커서가 옮겨 간 것은 같은 창이다)
  bool same(Asking? o) =>
      o != null &&
      o.what == what &&
      o.text == text &&
      o.multi == multi &&
      o.choices.length == choices.length &&
      Iterable<int>.generate(choices.length).every((i) => o.choices[i].text == choices[i].text);
}

/// 맥이 붙인 일의 이름(`prompt.rs`의 WINDOWS) → 물음. 모르는 이름은 그대로 보인다
const _may = {
  '파일 고치기': '이 파일을 고쳐도 될까요?',
  '파일 만들기': '이 파일을 만들어도 될까요?',
  '파일 덮어쓰기': '이 파일을 덮어써도 될까요?',
  '노트북 고치기': '이 노트북을 고쳐도 될까요?',
  '파일 읽기': '이 파일을 읽어도 될까요?',
  '웹 열기': '이 주소를 열어도 될까요?',
  '웹 찾기': '웹에서 찾아도 될까요?',
  '도구 쓰기': '이 도구를 써도 될까요?',
};

/// 창을 읽는 동안의 빈 칸
class AskWaiting extends StatelessWidget {
  const AskWaiting({super.key});

  @override
  Widget build(BuildContext context) => _Sheet(
    child: SizedBox(
      height: 52,
      child: Center(child: Spin(color: C.muted)),
    ),
  );
}

/// 화면 맨 아래에 붙는 칸. 남은 높이가 모자라면 통째로 굴린다
class _Sheet extends StatelessWidget {
  const _Sheet({required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) => Container(
    decoration: BoxDecoration(
      color: C.surface,
      borderRadius: const BorderRadius.vertical(top: Radius.circular(28)),
    ),
    child: SingleChildScrollView(
      padding: EdgeInsets.fromLTRB(12, 14, 12, max(12, MediaQuery.paddingOf(context).bottom)),
      child: child,
    ),
  );
}

class AskPanel extends StatelessWidget {
  const AskPanel({
    super.key,
    required this.ask,
    required this.onPick,
    required this.onRefuse,
    this.onTerminal,
    this.onKeys,
    this.reply,
  });
  final Asking ask;
  final void Function(Choice c) onPick;

  /// 거절 (Esc)
  final VoidCallback onRefuse;

  /// 대화로 보는 중: 이 창만 터미널로 본다 (여기서 답할 수 없는 창은 거기서 답한다)
  final VoidCallback? onTerminal;

  /// 터미널로 보는 중인데 창을 읽지 못했다: Enter(true) · Esc(false)
  final void Function(bool yes)? onKeys;

  /// 직접 쓰는 답의 입력칸
  final Widget? reply;

  @override
  Widget build(BuildContext context) {
    final options = [
      for (final c in ask.choices)
        if (c != ask.free) (c, choiceLabel(c)),
    ];
    final yes = options.where((o) => o.$2.$2 == 'yes').firstOrNull?.$1;
    final List<Widget> answers;
    if (ask.choices.isEmpty || ask.multi) {
      answers = onTerminal != null
          ? [_Big(ask.multi ? '터미널에서 고르기' : '터미널에서 답하기', onTap: onTerminal!)]
          : [_Big('허락', main: true, onTap: () => onKeys?.call(true)), _Big('거절', onTap: () => onKeys?.call(false))];
    } else if (ask.question || yes == null) {
      answers = [for (final (c, _) in options) _Option(c, onTap: () => onPick(c))];
    } else {
      answers = [
        _Big('허락', main: true, onTap: () => onPick(yes)),
        for (final (c, (label, kind)) in options)
          if (kind != 'yes' && kind != 'no') _Big(label, onTap: () => onPick(c)),
        _Big('거절', onTap: onRefuse),
      ];
    }
    final title = ask.question
        ? ask.text
        : ask.text.isEmpty && ask.what.isEmpty
        ? '허락을 기다려요'
        : ask.what.isEmpty
        ? '이 명령을 실행해도 될까요?'
        : _may[ask.what] ?? ask.what;
    return Semantics(
      container: true,
      label: ask.question ? '물음' : '허락',
      child: _Sheet(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(
                  child: Container(
                    constraints: const BoxConstraints(minHeight: 44),
                    alignment: Alignment.centerLeft,
                    padding: const EdgeInsets.fromLTRB(8, 4, 8, 4),
                    child: Words(title, style: type(17, weight: FontWeight.w600, height: 1.4, track: -.02)),
                  ),
                ),
                if (onTerminal != null)
                  Press(
                    onTap: onTerminal,
                    label: '터미널에서 보기',
                    child: SizedBox.square(
                      dimension: 44,
                      child: Center(child: SkIcon(Ic.term, color: C.text2)),
                    ),
                  ),
              ],
            ),
            if (!ask.question && ask.text.isNotEmpty) _Asked(ask.text) else const SizedBox(height: 8),
            for (final (i, w) in answers.indexed)
              Padding(
                padding: EdgeInsets.only(top: i == 0 ? 0 : 8),
                child: w,
              ),
            if (reply case final r?) Padding(padding: const EdgeInsets.only(top: 8), child: r),
          ],
        ),
      ),
    );
  }
}

/// 허락할 명령 · 파일. 긴 명령은 이 안에서 굴리고, 더 있으면 막대가 늘 보인다 (못 본 줄이 있는데 허락하지 않게)
class _Asked extends StatefulWidget {
  const _Asked(this.text);
  final String text;

  @override
  State<_Asked> createState() => _AskedState();
}

class _AskedState extends State<_Asked> {
  final scroll = ScrollController();

  @override
  void dispose() {
    scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = widget.text;
    return Container(
      margin: const EdgeInsets.fromLTRB(0, 6, 0, 14),
      constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * .3),
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(color: C.bg, borderRadius: BorderRadius.circular(14)),
      child: RawScrollbar(
        controller: scroll,
        thumbVisibility: true,
        thumbColor: C.muted.withValues(alpha: .6),
        thickness: 3,
        radius: const Radius.circular(2),
        crossAxisMargin: 4,
        mainAxisMargin: 10,
        child: SingleChildScrollView(
          controller: scroll,
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 14),
          child: SizedBox(
            width: double.infinity,
            child: Text(t, style: mono(t.length > 60 || t.contains('\n') ? 13.5 : 15)),
          ),
        ),
      ),
    );
  }
}

class _Big extends StatelessWidget {
  const _Big(this.label, {required this.onTap, this.main = false});
  final String label;
  final VoidCallback onTap;
  final bool main;

  @override
  Widget build(BuildContext context) => Press(
    onTap: onTap,
    child: Container(
      constraints: const BoxConstraints(minHeight: 52),
      alignment: Alignment.center,
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
      decoration: BoxDecoration(color: main ? C.brand : C.plain, borderRadius: BorderRadius.circular(16)),
      child: Words(
        label,
        align: TextAlign.center,
        style: type(16, color: main ? C.onBrand : C.text, weight: main ? FontWeight.w600 : FontWeight.w500),
      ),
    ),
  );
}

/// 고르는 창의 보기 하나: 이름 + 설명
class _Option extends StatelessWidget {
  const _Option(this.choice, {required this.onTap});
  final Choice choice;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Press(
    onTap: onTap,
    child: Container(
      constraints: const BoxConstraints(minHeight: 52),
      alignment: Alignment.centerLeft,
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 11),
      decoration: BoxDecoration(color: C.plain, borderRadius: BorderRadius.circular(16)),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Words(choice.name, style: type(16, weight: FontWeight.w500, height: 1.35)),
          if (choice.note.isNotEmpty && choice.name != choice.text)
            Padding(
              padding: const EdgeInsets.only(top: 2),
              child: Words(choice.note, style: type(13.5, color: C.text2, height: 1.4)),
            ),
        ],
      ),
    ),
  );
}
