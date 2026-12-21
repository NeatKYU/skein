// 설정 (2026-12-21, 목록 머리의 톱니): 화면 모드(어둡게 · 밝게 · 폰 설정 따라)와 연결한 맥(어떻게 붙어 있는지 · 지우기).
import 'package:flutter/material.dart';

import 'icons.dart';
import 'link.dart';
import 'theme.dart';

class SettingsPage extends StatelessWidget {
  const SettingsPage({super.key, required this.link, required this.onForget});
  final Link link;
  final Future<void> Function() onForget;

  Future<void> _forget(BuildContext context) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (c) => AlertDialog(
        backgroundColor: C.surface,
        titleTextStyle: type(18, weight: FontWeight.w600, track: -.02),
        title: const Text('이 맥을 지울까요?'),
        content: Words(
          '맥(${link.mac.name})과의 연결을 이 폰에서 지워요. 다시 쓰려면 QR을 새로 찍어야 해요.',
          style: type(15, color: C.text2, height: 1.5),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(c, false),
            child: Text('그대로 두기', style: type(15, color: C.text2)),
          ),
          TextButton(
            onPressed: () => Navigator.pop(c, true),
            child: Text(
              '지우기',
              style: type(15, color: C.ask, weight: FontWeight.w600),
            ),
          ),
        ],
      ),
    );
    if (ok != true || !context.mounted) return;
    // 맥이 없으면 첫 화면이 등록 화면이 된다
    Navigator.of(context).popUntil((r) => r.isFirst);
    await onForget();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    body: SafeArea(
      bottom: false,
      child: Column(
        children: [
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 6),
            child: SizedBox(
              height: 56,
              child: Row(
                children: [
                  BackPress(onTap: () => Navigator.of(context).maybePop()),
                  const SizedBox(width: 2),
                  Expanded(
                    child: Semantics(
                      header: true,
                      child: Text('설정', style: type(17, weight: FontWeight.w600, track: -.02)),
                    ),
                  ),
                ],
              ),
            ),
          ),
          Expanded(
            child: ListView(
              padding: EdgeInsets.fromLTRB(14, 4, 14, 24 + MediaQuery.paddingOf(context).bottom),
              children: [
                const _Name('화면'),
                ListenableBuilder(
                  listenable: look,
                  builder: (_, _) => _Card([
                    for (final (v, name) in const [(Look.dark, '어둡게'), (Look.light, '밝게'), (Look.phone, '폰 설정 따라')])
                      _Line(name, picked: look.value == v, onTap: () => pickLook(v)),
                  ]),
                ),
                const _Name('연결한 맥'),
                ListenableBuilder(
                  listenable: link,
                  builder: (_, _) => _Card([
                    _Line(link.mac.name, side: _how(link)),
                    _Line('이 맥 지우기', color: C.ask, onTap: () => _forget(context)),
                  ]),
                ),
              ],
            ),
          ),
        ],
      ),
    ),
  );
}

String _how(Link link) => switch (link.state) {
  LinkState.online => link.relayed ? '중계로 연결됨' : '같은 Wi-Fi로 연결됨',
  LinkState.connecting => '연결하는 중…',
  _ => '연결 안 됨',
};

/// 묶음 이름
class _Name extends StatelessWidget {
  const _Name(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.fromLTRB(16, 14, 16, 8),
    child: Text(text, style: type(13, color: C.muted)),
  );
}

class _Card extends StatelessWidget {
  const _Card(this.lines);
  final List<Widget> lines;

  @override
  Widget build(BuildContext context) => Container(
    clipBehavior: Clip.antiAlias,
    decoration: BoxDecoration(color: C.surface, borderRadius: BorderRadius.circular(20)),
    child: Column(
      children: [
        for (final (i, l) in lines.indexed) ...[
          if (i > 0) Divider(height: 1, thickness: 1, indent: 16, color: C.line),
          l,
        ],
      ],
    ),
  );
}

/// 카드 안의 한 줄. `picked`가 있으면 여럿 가운데 하나를 고르는 줄 (고른 줄 끝에 체크)
class _Line extends StatelessWidget {
  const _Line(this.name, {this.side, this.picked, this.color, this.onTap});
  final String name;
  final String? side;
  final bool? picked;
  final Color? color;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final line = Container(
      constraints: const BoxConstraints(minHeight: 52),
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
      child: Row(
        children: [
          Expanded(
            child: Words(name, style: type(16, color: color)),
          ),
          if (side case final s?) ...[const SizedBox(width: 12), Text(s, style: type(14, color: C.muted))],
          if (picked == true) SkIcon(Ic.check, size: 20, stroke: 2.2, color: C.brand),
        ],
      ),
    );
    if (onTap == null) return MergeSemantics(child: line);
    return MergeSemantics(
      child: Semantics(
        selected: picked,
        child: Press(onTap: onTap, child: line),
      ),
    );
  }
}
