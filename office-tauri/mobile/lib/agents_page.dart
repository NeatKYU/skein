// 목록 (2026-12-21 새 모양, 시안 1-1): 메신저처럼 자리마다 한 줄 = 얼굴(회사 아이콘 + 상태 링) · 이름 · 프로젝트 · 지금 하는 일이나 마지막 말
// 한 줄. 맥 Skein처럼 프로젝트끼리 모여 있고(이름은 바뀌는 줄에만), 셸은 맨 아래. 상태는 글자 없이 링과 점으로만.
// 일하거나 허락을 기다리는 에이전트의 둘째 줄은 이 화면이 보이는 동안만 2초마다 새로 묻는다 (`Link.readLines`).
import 'dart:async';

import 'package:flutter/material.dart';

import 'agent_page.dart';
import 'draft.dart';
import 'icons.dart';
import 'link.dart';
import 'settings_page.dart';
import 'theme.dart';

class AgentsPage extends StatefulWidget {
  const AgentsPage({super.key, required this.link, required this.onForget});
  final Link link;
  final Future<void> Function() onForget;

  @override
  State<AgentsPage> createState() => _AgentsPageState();
}

class _AgentsPageState extends State<AgentsPage> {
  Timer? _lines;
  bool _front = true, _top = true;
  late final AppLifecycleListener _life;

  Link get link => widget.link;

  @override
  void initState() {
    super.initState();
    link.addListener(_changed);
    _life = AppLifecycleListener(
      onHide: () {
        _front = false;
        _follow();
      },
      onShow: () {
        _front = true;
        _follow();
      },
    );
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _top = ModalRoute.isCurrentOf(context) ?? true;
    _follow();
  }

  @override
  void didUpdateWidget(AgentsPage old) {
    super.didUpdateWidget(old);
    if (old.link == link) return;
    old.link.removeListener(_changed);
    link.addListener(_changed);
    _follow();
  }

  @override
  void dispose() {
    _lines?.cancel();
    _life.dispose();
    link.removeListener(_changed);
    super.dispose();
  }

  void _changed() {
    if (link.state == LinkState.online && link.listed) Draft.prune(link);
    _follow();
  }

  void _follow() {
    final want =
        _front &&
        _top &&
        link.state == LinkState.online &&
        link.can.contains('lines') &&
        link.panes.any((p) => p.status == 'working' || p.status == 'blocked');
    if (want == (_lines != null)) return;
    if (want) {
      _lines = Timer.periodic(const Duration(seconds: 2), (_) => link.readLines());
      link.readLines();
    } else {
      _lines?.cancel();
      _lines = null;
    }
  }

  void _open(String id) => Navigator.of(context).push(
    MaterialPageRoute(
      builder: (_) => AgentPage(link: link, id: id),
    ),
  );

  void _settings() => Navigator.of(context).push(
    MaterialPageRoute(
      builder: (_) => SettingsPage(link: link, onForget: widget.onForget),
    ),
  );

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: link,
    builder: (context, _) {
      final online = link.state == LinkState.online;
      final panes = link.panes;
      return Scaffold(
        body: SafeArea(
          bottom: false,
          child: Column(
            children: [
              _Head(link: link, onWaiting: _open, onSettings: _settings),
              Expanded(
                child: RefreshIndicator(
                  onRefresh: () async => link.wake(),
                  color: C.brand,
                  backgroundColor: C.surface,
                  child: ListView(
                    physics: const AlwaysScrollableScrollPhysics(),
                    padding: EdgeInsets.fromLTRB(8, 8, 8, 24 + MediaQuery.paddingOf(context).bottom),
                    children: [
                      if (link.state == LinkState.failed && link.error != null)
                        _Notice(link.error!, onTap: () => link.start()),
                      // 맥에서 목록을 받기 전
                      if (!link.listed && link.state != LinkState.failed)
                        Padding(
                          padding: const EdgeInsets.only(top: 140),
                          child: Center(child: Spin(size: 22, color: C.muted)),
                        ),
                      if (online && link.listed && panes.isEmpty)
                        Padding(
                          padding: const EdgeInsets.only(top: 140),
                          child: Text(
                            '맥에 떠 있는 에이전트가 없어요',
                            textAlign: TextAlign.center,
                            style: type(15, color: C.muted),
                          ),
                        ),
                      // 끊긴 동안은 맥이 마지막으로 알려 준 목록이라 옅게
                      AnimatedOpacity(
                        opacity: online ? 1 : .45,
                        duration: const Duration(milliseconds: 200),
                        child: Column(
                          spacing: 2,
                          children: [
                            for (final (i, p) in panes.indexed)
                              _Row(
                                key: ValueKey(p.id),
                                pane: p,
                                line: link.line(p),
                                folder: p.agent && (i == 0 || panes[i - 1].folder != p.folder) ? p.folder : null,
                                onTap: () => _open(p.id),
                              ),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ),
      );
    },
  );
}

/// 머리: 로고 · 맥 이름 · 연결 점 · 허락을 기다리는 수 · 설정
class _Head extends StatelessWidget {
  const _Head({required this.link, required this.onWaiting, required this.onSettings});
  final Link link;
  final void Function(String id) onWaiting;
  final VoidCallback onSettings;

  @override
  Widget build(BuildContext context) {
    final online = link.state == LinkState.online;
    final waiting = online ? link.panes.where((p) => p.agent && p.status == 'blocked').toList() : const <Pane>[];
    return Padding(
      padding: const EdgeInsets.fromLTRB(20, 0, 8, 0),
      child: SizedBox(
        height: 52,
        child: MediaQuery.withClampedTextScaling(
          maxScaleFactor: 1.25,
          child: Row(
            children: [
              ClipRRect(
                borderRadius: BorderRadius.circular(8),
                child: Image.asset(brand('logo'), width: 30, height: 30, filterQuality: FilterQuality.medium),
              ),
              const SizedBox(width: 11),
              Expanded(
                child: Row(
                  children: [
                    Flexible(
                      child: Text(
                        link.mac.name,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: type(18, weight: FontWeight.w600, track: -.02),
                      ),
                    ),
                    const SizedBox(width: 8),
                    // 연결하는 중은 회색 (노랑은 일하는 중과 같다)
                    Container(
                      width: 7,
                      height: 7,
                      decoration: BoxDecoration(color: online ? C.done : C.idle, shape: BoxShape.circle),
                    ),
                    if (!online) ...[
                      const SizedBox(width: 8),
                      Text(link.state == LinkState.connecting ? '연결하는 중…' : '연결 안 됨', style: type(13, color: C.muted)),
                    ],
                  ],
                ),
              ),
              if (waiting.isNotEmpty)
                Press(
                  onTap: () => onWaiting(waiting.first.id),
                  label: '허락을 기다리는 에이전트 ${waiting.length}개',
                  child: SizedBox(
                    width: 44,
                    height: 44,
                    child: Center(
                      child: Container(
                        constraints: const BoxConstraints(minWidth: 28),
                        height: 28,
                        padding: const EdgeInsets.symmetric(horizontal: 8),
                        decoration: BoxDecoration(color: C.askSoft, borderRadius: BorderRadius.circular(14)),
                        child: Center(
                          widthFactor: 1,
                          child: Text(
                            '${waiting.length}',
                            style: type(14, color: C.ask, weight: FontWeight.w700),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              Press(
                onTap: onSettings,
                label: '설정',
                child: SizedBox.square(
                  dimension: 44,
                  child: Center(child: SkIcon(Ic.gear, color: C.text2)),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// 자리 한 줄
class _Row extends StatelessWidget {
  const _Row({super.key, required this.pane, required this.line, required this.folder, required this.onTap});
  final Pane pane;
  final Line? line;

  /// 윗줄과 다른 프로젝트일 때만
  final String? folder;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = pane;
    final blocked = p.agent && p.status == 'blocked';
    final fresh = blocked || (p.agent && p.status == 'done');
    final color = switch (p.status) {
      'blocked' => C.ask,
      'done' => C.text,
      'working' => C.text2,
      _ => C.muted,
    };
    final l = p.agent ? line : null;
    return Material(
      color: blocked ? C.askRow : Colors.transparent,
      borderRadius: BorderRadius.circular(20),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        splashFactory: NoSplash.splashFactory,
        highlightColor: C.surface,
        child: Container(
          constraints: const BoxConstraints(minHeight: 72),
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 11),
          child: Row(
            children: [
              Face(kind: p.agent ? p.kind : 'shell', status: p.status, behind: p.bg > 0, on: blocked ? C.askRow : C.bg),
              const SizedBox(width: 13),
              Expanded(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      crossAxisAlignment: CrossAxisAlignment.baseline,
                      textBaseline: TextBaseline.alphabetic,
                      children: [
                        Expanded(
                          child: Text(
                            p.name,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: type(
                              16.5,
                              color: p.agent ? C.text : C.text2,
                              weight: fresh ? FontWeight.w600 : FontWeight.w500,
                            ),
                          ),
                        ),
                        if (folder != null && folder!.isNotEmpty) ...[
                          const SizedBox(width: 10),
                          ConstrainedBox(
                            constraints: BoxConstraints(maxWidth: MediaQuery.sizeOf(context).width * .38),
                            // 글자를 키우면 이름이 먼저 읽히게 프로젝트는 조금만 커진다
                            child: MediaQuery.withClampedTextScaling(
                              maxScaleFactor: 1.1,
                              child: Text(
                                folder!,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: type(12.5, color: C.muted),
                              ),
                            ),
                          ),
                        ],
                      ],
                    ),
                    if (l != null && l.text.isNotEmpty) ...[
                      const SizedBox(height: 3),
                      Text(
                        l.text,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: l.mono ? mono(13, color: color, height: 1.35) : type(14.5, color: color, height: 1.35),
                      ),
                    ],
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// 맥에 못 붙은 까닭 + 다시 연결
class _Notice extends StatelessWidget {
  const _Notice(this.text, {required this.onTap});
  final String text;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Container(
    margin: const EdgeInsets.fromLTRB(4, 0, 4, 10),
    padding: const EdgeInsets.fromLTRB(18, 16, 18, 4),
    decoration: BoxDecoration(color: C.surface, borderRadius: BorderRadius.circular(20)),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Words(text, style: type(14.5, color: C.text2, height: 1.5)),
        Press(
          onTap: onTap,
          child: Container(
            height: 46,
            alignment: Alignment.centerLeft,
            child: Text(
              '다시 연결',
              style: type(15, color: C.brandInk, weight: FontWeight.w600),
            ),
          ),
        ),
      ],
    ),
  );
}
