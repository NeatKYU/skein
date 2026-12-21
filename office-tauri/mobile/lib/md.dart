// 작은 마크다운 (대화의 답): 문단(줄바꿈 그대로) · 제목 · 목록 · 인용 · 코드 블록 · 표 · 가로줄,
// 글 안의 **굵게** · `코드` · [링크](주소) (누르면 주소 복사). 새 꾸러미 없이 손으로 읽는다.
import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';

import 'icons.dart';
import 'theme.dart';

/// 복사하고 아래에 잠깐 알린다 (입력칸은 가리지 않는다)
void copyText(BuildContext context, String text, [String said = '복사했어요']) {
  Clipboard.setData(ClipboardData(text: text));
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(
      SnackBar(
        behavior: SnackBarBehavior.floating,
        backgroundColor: C.surface2,
        elevation: 0,
        margin: const EdgeInsets.fromLTRB(96, 0, 96, 76),
        padding: const EdgeInsets.symmetric(vertical: 11, horizontal: 14),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(20)),
        content: Text(said, textAlign: TextAlign.center, style: type(14)),
        duration: const Duration(milliseconds: 1200),
      ),
    );
}

class Md extends StatelessWidget {
  const Md(this.text, {super.key, this.color, this.size = 16, this.code});
  final String text;
  final Color? color;
  final double size;

  /// 코드 · 표의 바탕 (처음은 말풍선 안의 `C.code`)
  final Color? code;

  @override
  Widget build(BuildContext context) {
    final color = this.color ?? C.text, code = this.code ?? C.code;
    final body = type(size, color: color, height: 1.5);
    final big = MediaQuery.textScalerOf(context).scale; // 큰 글씨 설정
    // 글 덩어리와 그 위 간격 (목록 줄끼리는 붙인다)
    final blocks = <(Widget, double)>[];
    var wasList = false;
    void put(Widget w, {bool list = false}) {
      blocks.add((w, blocks.isEmpty ? 0 : (list && wasList ? 3 : 9)));
      wasList = list;
    }

    final lines = text.replaceAll('\r\n', '\n').split('\n');
    final para = <String>[];
    void flush() {
      if (para.isEmpty) return;
      put(_Inline(para.join('\n'), body, code));
      para.clear();
    }

    for (var i = 0; i < lines.length; i++) {
      final l = lines[i];
      final t = l.trimLeft();
      final fence = RegExp(r'^(```+|~~~+)\s*([\w+#.-]*)').firstMatch(t);
      if (fence != null) {
        flush();
        final mark = fence[1]!;
        final block = <String>[];
        i++;
        while (i < lines.length && !lines[i].trimLeft().startsWith(mark.substring(0, 3))) {
          block.add(lines[i]);
          i++;
        }
        put(_Code(block.join('\n'), code, lang: fence[2] ?? ''));
        continue;
      }
      if (t.isEmpty) {
        flush();
        continue;
      }
      final h = RegExp(r'^(#{1,6})\s+(.*)$').firstMatch(t);
      if (h != null) {
        flush();
        final big = switch (h[1]!.length) {
          1 => size + 3,
          2 => size + 1.5,
          _ => size + .5,
        };
        put(_Inline(h[2]!, type(big, color: color, weight: FontWeight.w600, height: 1.4, track: -.02), code));
        continue;
      }
      if (RegExp(r'^([-*_])(\s*\1){2,}\s*$').hasMatch(t)) {
        flush();
        put(Divider(height: 12, thickness: 1, color: C.line));
        continue;
      }
      if (t.startsWith('|')) {
        flush();
        final rows = <List<String>>[];
        while (i < lines.length && lines[i].trimLeft().startsWith('|')) {
          rows.add(_cells(lines[i]));
          i++;
        }
        i--;
        put(_Table(rows, size, code));
        continue;
      }
      if (t.startsWith('>')) {
        flush();
        final quote = <String>[];
        while (i < lines.length && lines[i].trimLeft().startsWith('>')) {
          quote.add(lines[i].trimLeft().replaceFirst(RegExp(r'^>\s?'), ''));
          i++;
        }
        i--;
        put(
          Container(
            padding: const EdgeInsets.only(left: 12),
            decoration: BoxDecoration(
              border: Border(left: BorderSide(color: C.line2, width: 3)),
            ),
            child: _Inline(quote.join('\n'), body.copyWith(color: C.text2), code),
          ),
        );
        continue;
      }
      final li = RegExp(r'^(\s*)([-*+]|\d+[.)])\s+(.*)$').firstMatch(l);
      if (li != null) {
        flush();
        final depth = (li[1]!.replaceAll('\t', '  ').length ~/ 2).clamp(0, 4);
        final number = RegExp(r'^\d').hasMatch(li[2]!);
        var item = li[3]!;
        final check = RegExp(r'^\[( |x|X)\]\s+').firstMatch(item);
        if (check != null) item = item.substring(check.end);
        // 다음 줄이 들여 쓴 이어짐이면 같은 항목
        while (i + 1 < lines.length &&
            lines[i + 1].startsWith('  ') &&
            lines[i + 1].trim().isNotEmpty &&
            !RegExp(r'^\s*([-*+]|\d+[.)])\s+').hasMatch(lines[i + 1])) {
          item += '\n${lines[i + 1].trim()}';
          i++;
        }
        put(
          Padding(
            padding: EdgeInsets.only(left: depth * 16),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                if (check != null)
                  SizedBox(
                    height: big(size) * 1.5,
                    child: Center(
                      widthFactor: 1,
                      child: SkIcon(check[1] == ' ' ? Ic.box : Ic.boxed, size: big(18), color: C.muted),
                    ),
                  )
                else
                  Text(
                    number ? li[2]! : '•',
                    style: body.copyWith(color: C.muted, fontFeatures: const [FontFeature.tabularFigures()]),
                  ),
                const SizedBox(width: 9),
                Flexible(child: _Inline(item, body, code)),
              ],
            ),
          ),
          list: true,
        );
        continue;
      }
      para.add(l);
    }
    flush();
    if (blocks.isEmpty) return const SizedBox.shrink();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        for (final (w, gap) in blocks)
          gap > 0
              ? Padding(
                  padding: EdgeInsets.only(top: gap),
                  child: w,
                )
              : w,
      ],
    );
  }
}

/// 글 한 덩어리: **굵게** · `코드` · [링크](주소)
class _Inline extends StatefulWidget {
  const _Inline(this.text, this.style, this.code, {this.align = TextAlign.start});
  final String text;
  final TextStyle style;

  /// `코드`의 바탕
  final Color code;
  final TextAlign align;

  @override
  State<_Inline> createState() => _InlineState();
}

class _InlineState extends State<_Inline> {
  static final _marks = RegExp(r'`([^`\n]+)`|\*\*([^\n]+?)\*\*|__([^_\n]+?)__|\[([^\]\n]+)\]\(([^)\s]+)\)');

  final _taps = <TapGestureRecognizer>[];

  /// 코드 바탕을 깔 자리 (그리는 글에서)
  final _codes = <TextRange>[];
  late TextSpan _span;

  @override
  void initState() {
    super.initState();
    _read();
  }

  @override
  void didUpdateWidget(_Inline old) {
    super.didUpdateWidget(old);
    if (old.text != widget.text || old.style != widget.style) _read();
  }

  @override
  void dispose() {
    _drop();
    super.dispose();
  }

  void _drop() {
    for (final t in _taps) {
      t.dispose();
    }
    _taps.clear();
    _codes.clear();
  }

  void _read() {
    _drop();
    final spans = <InlineSpan>[];
    var at = 0;
    void add(String s, [TextStyle? style, GestureRecognizer? tap, String? read]) {
      if (s.isEmpty) return;
      spans.add(TextSpan(text: s, style: style, recognizer: tap, semanticsLabel: read));
      at += s.length;
    }

    void words(String s, TextStyle? style, [GestureRecognizer? tap]) => add(keepWords(s), style, tap, s);

    void walk(String s, TextStyle? style) {
      var from = 0;
      for (final m in _marks.allMatches(s)) {
        words(s.substring(from, m.start), style);
        from = m.end;
        if (m[1] != null) {
          // 바탕의 좌우 여백은 좁은 빈칸으로 (줄이 바뀌어도 코드에 붙어 있다)
          final start = at;
          final pad = mono(widget.style.fontSize! * .62);
          add('\u00a0', pad);
          add(m[1]!, mono(widget.style.fontSize! * .845, color: widget.style.color!));
          add('\u00a0', pad);
          _codes.add(TextRange(start: start, end: at));
        } else if (m[2] != null || m[3] != null) {
          walk(m[2] ?? m[3]!, (style ?? const TextStyle()).copyWith(fontWeight: FontWeight.w700));
        } else {
          final url = m[5]!;
          final tap = TapGestureRecognizer()..onTap = () => copyText(context, url, '주소를 복사했어요');
          _taps.add(tap);
          words(m[4]!, (style ?? const TextStyle()).copyWith(color: C.brandInk), tap);
        }
      }
      words(s.substring(from), style);
    }

    walk(widget.text, null);
    _span = TextSpan(style: keptStyle(widget.style), children: spans);
  }

  @override
  Widget build(BuildContext context) => _CodeText(
    text: _span,
    codes: List.of(_codes),
    fill: widget.code,
    textAlign: widget.align,
    textScaler: MediaQuery.textScalerOf(context),
  );
}

/// 글 속 코드에 둥근 바탕을 깔아서 그리는 글 (TextSpan의 배경색은 네모나고 여백이 없다)
class _CodeText extends RichText {
  _CodeText({required super.text, required this.codes, required this.fill, super.textAlign, super.textScaler});
  final List<TextRange> codes;
  final Color fill;

  @override
  RenderParagraph createRenderObject(BuildContext context) => _CodeParagraph(
    text,
    codes,
    fill,
    textAlign: textAlign,
    textDirection: textDirection ?? Directionality.of(context),
    textScaler: textScaler,
    locale: locale ?? Localizations.maybeLocaleOf(context),
  );

  @override
  void updateRenderObject(BuildContext context, covariant _CodeParagraph renderObject) {
    super.updateRenderObject(context, renderObject);
    renderObject
      ..codes = codes
      ..fill = fill;
  }
}

class _CodeParagraph extends RenderParagraph {
  _CodeParagraph(
    super.text,
    this._codes,
    this._fill, {
    super.textAlign,
    required super.textDirection,
    super.textScaler,
    super.locale,
  });

  List<TextRange> _codes;
  set codes(List<TextRange> v) {
    if (listEquals(v, _codes)) return;
    _codes = v;
    markNeedsPaint();
  }

  Color _fill;
  set fill(Color v) {
    if (v == _fill) return;
    _fill = v;
    markNeedsPaint();
  }

  @override
  void paint(PaintingContext context, Offset offset) {
    final fill = Paint()..color = _fill;
    for (final r in _codes) {
      // 줄마다 하나로 (여백 · 코드가 따로 온다): 가장 높은 조각의 가운데에 맞춘다
      Rect? row;
      void draw() {
        if (row case final b?) {
          final h = (b.height * .5 + 3).clamp(9.0, 40.0);
          final box = Rect.fromLTRB(b.left, b.center.dy - h, b.right, b.center.dy + h).shift(offset);
          context.canvas.drawRRect(RRect.fromRectAndRadius(box, const Radius.circular(5)), fill);
        }
      }

      for (final b in getBoxesForSelection(TextSelection(baseOffset: r.start, extentOffset: r.end))) {
        final x = b.toRect();
        final last = row;
        if (last != null && (last.center.dy - x.center.dy).abs() < last.height * .6) {
          final tall = x.height > last.height ? x : last;
          row = Rect.fromLTRB(
            x.left < last.left ? x.left : last.left,
            tall.top,
            x.right > last.right ? x.right : last.right,
            tall.bottom,
          );
        } else {
          draw();
          row = x;
        }
      }
      draw();
    }
    super.paint(context, offset);
  }
}

/// 표 한 줄 → 칸들 (`\|`는 글자)
List<String> _cells(String line) {
  var t = line.trim().substring(1);
  if (t.endsWith('|') && !t.endsWith(r'\|')) t = t.substring(0, t.length - 1);
  return [
    for (final c in t.split(RegExp(r'(?<!\\)\|')))
      c.trim().replaceAll(r'\|', '|').replaceAll(RegExp(r'<br\s*/?>'), '\n'),
  ];
}

/// 표: 칸 너비는 글에 맞추고 (긴 글은 240에서 줄을 바꾼다), 화면보다 넓으면 표만 가로로 민다
class _Table extends StatelessWidget {
  const _Table(this.rows, this.size, this.fill);
  final List<List<String>> rows;

  /// 옆 글의 크기 (표는 조금 작게)
  final double size;
  final Color fill;

  static final _rule = RegExp(r'^:?-+:?$');

  @override
  Widget build(BuildContext context) {
    // 둘째 줄이 `---`면 첫 줄이 머리
    final rule = rows.length > 1 && rows[1].every(_rule.hasMatch) ? rows[1] : null;
    final body = [
      for (final r in rows)
        if (r != rule) r,
    ];
    final cols = body.fold(1, (n, r) => r.length > n ? r.length : n);
    TextAlign align(int c) {
      final r = rule != null && c < rule.length ? rule[c] : '';
      return !r.endsWith(':') ? TextAlign.start : (r.startsWith(':') ? TextAlign.center : TextAlign.end);
    }

    Widget cell(List<String> r, int c) => Padding(
      padding: EdgeInsets.fromLTRB(c == 0 ? 14 : 9, 9, c == cols - 1 ? 14 : 9, 9),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 240),
        child: _Inline(
          c < r.length ? r[c] : '',
          type(size - 1.5, color: rule != null && r == body.first ? C.muted : C.text, height: 1.45),
          C.surface,
          align: align(c),
        ),
      ),
    );
    return Container(
      width: double.infinity,
      decoration: BoxDecoration(color: fill, borderRadius: BorderRadius.circular(12)),
      clipBehavior: Clip.antiAlias,
      child: LayoutBuilder(
        builder: (_, box) => SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: ConstrainedBox(
            constraints: BoxConstraints(minWidth: box.maxWidth),
            child: Table(
              defaultColumnWidth: const IntrinsicColumnWidth(),
              border: TableBorder(horizontalInside: BorderSide(color: C.line)),
              children: [
                for (final r in body) TableRow(children: [for (var c = 0; c < cols; c++) cell(r, c)]),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// 코드 블록: 고정폭, 가로로만 민다. 머리에 언어 · 복사
class _Code extends StatelessWidget {
  const _Code(this.code, this.fill, {this.lang = ''});
  final String code, lang;
  final Color fill;

  @override
  Widget build(BuildContext context) => Container(
    width: double.infinity,
    decoration: BoxDecoration(color: fill, borderRadius: BorderRadius.circular(12)),
    clipBehavior: Clip.antiAlias,
    child: Stack(
      children: [
        SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          padding: const EdgeInsets.fromLTRB(14, 36, 14, 12),
          child: Text(code, style: mono(13.5, color: C.text2, height: 1.5)),
        ),
        Positioned(
          left: 14,
          top: 0,
          right: 60,
          height: 36,
          child: Align(
            alignment: Alignment.centerLeft,
            child: Text(lang, maxLines: 1, style: type(12.5, color: C.muted)),
          ),
        ),
        Positioned(
          right: 0,
          top: 0,
          child: Press(
            onTap: () => copyText(context, code),
            child: Container(
              height: 40,
              constraints: const BoxConstraints(minWidth: 52),
              padding: const EdgeInsets.fromLTRB(12, 0, 14, 4),
              alignment: Alignment.center,
              child: Text('복사', style: type(12.5, color: C.muted)),
            ),
          ),
        ),
      ],
    ),
  );
}
