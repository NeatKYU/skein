// 대화 보기 (2026-12-21 새 모양, 시안 1-2. 처음은 2026-12-17 폰 점검 MP1). 대화 기록은 맥의 chat.rs가 읽어 브리지(`chat` · `older`)로
// 보낸다. 내 말은 오른쪽, 답은 왼쪽 말풍선. 시킨 일마다 답 하나: 끝난 일은 답 말풍선 아래에 「도구 N번 · 파일 N개 고침 · 걸린 시간」
// 한 줄(누르면 그 아래에 과정을 편다), 하는 중인 마지막 일은 도는 고리 + 지금 하는 명령 · 파일이 든 말풍선(누르면 그 위에 과정),
// 허락을 기다리는 일은 마지막 말까지 보이고 허락 칸은 화면 아래에 올라온다(ask.dart). 시각은 앞의 시각에서 5분이 지난 내 말 위에만.
// 일하거나 허락을 기다리는 동안, 보고 있을 때만 1초마다 새 줄을 받는다.
import 'dart:async';
import 'dart:math';

import 'package:flutter/material.dart';

import 'icons.dart';
import 'link.dart';
import 'md.dart';
import 'theme.dart';

/// 도구 사용 하나 (`chat.rs`의 Tool)
class ChatTool {
  ChatTool.fromJson(Map<String, dynamic> j)
    : name = j['name'] as String? ?? '',
      group = j['group'] as String? ?? 'other',
      target = j['target'] as String? ?? '',
      cmd = j['cmd'] as String? ?? '',
      add = (j['add'] as num?)?.toInt() ?? 0,
      del = (j['del'] as num?)?.toInt() ?? 0,
      done = j['done'] as bool? ?? false,
      failed = j['failed'] as bool? ?? false;

  final String name, group, target;

  /// 도는 중인 명령 그대로 (끝나면 빈 글, `target`은 Claude가 붙인 설명일 때가 많다)
  final String cmd;
  final int add, del;
  final bool done, failed;
}

/// 대화의 한 줄: me(시킨 일) · ai(답, 마크다운) · tools(답 사이의 도구 묶음) · note(멈춤 · 자동 압축)
class ChatItem {
  ChatItem.fromJson(Map<String, dynamic> j)
    : kind = j['kind'] as String? ?? 'note',
      text = j['text'] as String? ?? '',
      time = (j['time'] as num?)?.toInt() ?? 0,
      tools = (j['tools'] as List? ?? const []).map((t) => ChatTool.fromJson(t as Map<String, dynamic>)).toList(),
      _sig = j.toString();

  final String kind, text;

  /// 밀리초 (0 = 모름)
  final int time;
  final List<ChatTool> tools;

  /// 같은 줄인지 견줄 때 (같으면 예전 것을 그대로 둬서 다시 그리지 않는다)
  final String _sig;

  bool same(ChatItem o) => _sig == o._sig;
}

/// 맥이 보낸 줄: 화면이 가진 줄(`have`) 뒤, 바뀐 줄이 있으면 그 줄부터 (`from`)
class ChatPage {
  ChatPage.fromJson(Map<String, dynamic> j)
    : found = j['found'] as bool? ?? false,
      epoch = (j['epoch'] as num?)?.toInt() ?? 0,
      from = (j['from'] as num?)?.toInt() ?? 0,
      start = (j['start'] as num?)?.toInt() ?? 0,
      items = (j['items'] as List? ?? const []).map((i) => ChatItem.fromJson(i as Map<String, dynamic>)).toList();

  final bool found;
  final int epoch, from, start;
  final List<ChatItem> items;
}

const _word = {'read': '읽음', 'write': '고침', 'shell': '명령', 'web': '웹', 'agent': '팀원', 'mcp': 'MCP', 'other': '기타'};
const _fileTools = {'Read', 'Edit', 'MultiEdit', 'Write', 'NotebookEdit', 'NotebookRead'};

/// 명령을 한 줄로 볼 때의 알맹이 (맥 `chat.rs`의 gist와 같다): 빈 줄 · 주석 줄과 앞의 `cd <폴더> &&`를 뺀 첫 줄
String gist(String cmd) {
  final lines = [
    for (final l in cmd.split('\n'))
      if (l.trim().isNotEmpty && !l.trim().startsWith('#')) l.trim(),
  ];
  for (final (i, line) in lines.indexed) {
    var l = line;
    while (l.startsWith('cd ')) {
      final rest = l.substring(3);
      final and = rest.indexOf('&& '), semi = rest.indexOf('; ');
      if (and < 0 && semi < 0) {
        if (i + 1 < lines.length) l = '';
        break;
      }
      l = rest.substring(and >= 0 ? and + 3 : semi + 2).trimLeft();
    }
    if (l.isNotEmpty) return l;
  }
  return cmd.trim();
}

/// 지금 하는 일 한 줄 (목록 둘째 줄을 만드는 맥 `chat.rs`의 tool_line과 같다): 명령 그대로, 파일은 이름만, 나머지는 대상
Line? doing(ChatTool t) {
  if (t.cmd.isNotEmpty) return (text: gist(t.cmd), mono: true);
  final file = _fileTools.contains(t.name);
  final text = file ? t.target.split('/').last : t.target;
  return text.isEmpty ? null : (text: text, mono: file || t.group == 'read');
}

/// 내 말 위의 시각: 17:29 · 어제 17:29 · 12월 3일 17:29
String clock(int ms, DateTime now) {
  final t = DateTime.fromMillisecondsSinceEpoch(ms);
  final at = '${'${t.hour}'.padLeft(2, '0')}:${'${t.minute}'.padLeft(2, '0')}';
  final days = DateTime.utc(now.year, now.month, now.day).difference(DateTime.utc(t.year, t.month, t.day)).inDays;
  return switch (days) {
    0 => at,
    1 => '어제 $at',
    _ => '${t.month}월 ${t.day}일 $at',
  };
}

String _span(int ms) {
  final s = (ms / 1000).round();
  if (s < 60) return '$s초';
  if (s < 3600) return '${(s / 60).round()}분';
  return '${s ~/ 3600}시간 ${((s % 3600) / 60).round()}분';
}

/// 방금 보낸 말 (대화 기록에 오기 전까지 내 말풍선으로 먼저 보인다)
class Sent {
  Sent(this.text, this.photos) : at = DateTime.now().millisecondsSinceEpoch;
  final String text;
  final int photos;
  final int at;
}

/// 대화 보기. 열 때, 상태(`pane.status`)가 바뀔 때, 맥에 다시 붙었을 때, 다시 보게 됐을 때 한 번 읽고,
/// 일하거나 허락을 기다리는 동안은 보고 있을 때만 1초마다 새 줄을 받는다
class ChatFeed extends StatefulWidget {
  const ChatFeed({
    super.key,
    required this.link,
    required this.pane,
    required this.sent,
    this.active = true,
    this.answered = false,
    this.closed = false,
  });
  final Link link;
  final Pane pane;
  final ValueNotifier<Sent?> sent;

  /// 보고 있다 (앱이 뒤로 가면 따라 읽지 않는다)
  final bool active;

  /// 허락 창에 막 답했다: 맥이 상태를 바꾸기 전이라도 일하는 중으로 보인다
  final bool answered;

  /// 자리가 끝났다: 더 묻지 않고 받아 둔 대화만 보인다 (끝난 자리는 맥이 「대화 없음」으로 답해서 물으면 다 지워진다)
  final bool closed;

  @override
  State<ChatFeed> createState() => _ChatFeedState();
}

class _ChatFeedState extends State<ChatFeed> {
  /// 화면이 가진 줄: `items[0]`의 번호(`base`)와 받은 따라 읽기(`epoch`). 「앞 대화」(`older`)는 따로
  int epoch = 0, base = 0, start = 0;
  List<ChatItem> items = [], older = [];
  bool? found;

  /// 펼친 과정 · 도구 묶음
  final open = <String>{};
  Timer? _poll, _sentOff;
  bool _loading = false, _more = false;
  final _scroll = ScrollController();

  /// 저절로 이어 읽는 앞 대화는 기록에서 여기까지
  static const _fillMost = 64 * 1024 * 1024;

  Link get link => widget.link;
  String get status => widget.pane.status;

  /// 맥과 붙어 있었다 (끊겼다 다시 붙으면 한 번 새로 읽는다: 쉬는 에이전트는 1초마다 읽지 않는다)
  bool _online = false;

  @override
  void initState() {
    super.initState();
    widget.sent.addListener(_onSent);
    link.addListener(_linkChanged);
    _online = link.state == LinkState.online;
    _load();
    _follow();
  }

  @override
  void didUpdateWidget(ChatFeed old) {
    super.didUpdateWidget(old);
    final back = widget.active && !old.active;
    if (old.pane.status != status || old.closed != widget.closed || back) _load();
    _follow();
  }

  @override
  void dispose() {
    _poll?.cancel();
    _sentOff?.cancel();
    widget.sent.removeListener(_onSent);
    link.removeListener(_linkChanged);
    _scroll.dispose();
    super.dispose();
  }

  void _linkChanged() {
    final now = link.state == LinkState.online;
    if (now && !_online) _load();
    _online = now;
  }

  void _follow() {
    final want = widget.active && !widget.closed && (status == 'working' || status == 'blocked');
    if (want) {
      _poll ??= Timer.periodic(const Duration(seconds: 1), (_) => _load());
    } else {
      _poll?.cancel();
      _poll = null;
    }
  }

  void _onSent() {
    _sentOff?.cancel();
    if (widget.sent.value != null) {
      _sentOff = Timer(const Duration(seconds: 30), () => widget.sent.value = null);
      Future.delayed(const Duration(milliseconds: 500), _load);
      Future.delayed(const Duration(milliseconds: 1600), _load);
    }
    if (mounted) setState(() {});
  }

  Future<void> _load() async {
    if (_loading || !mounted || widget.closed || link.state != LinkState.online) return;
    _loading = true;
    try {
      final r = await link.chat(widget.pane.id, have: base + items.length, epoch: epoch);
      if (!mounted) return;
      if (r.epoch != epoch) {
        setState(() {
          epoch = r.epoch;
          base = r.from;
          items = r.items;
          older = [];
          start = r.start;
          found = r.found;
        });
        _fill();
      } else {
        // 받은 꼬리로 갈아 끼운다. 같은 줄은 예전 것을 그대로 둬서 다시 그리지 않는다
        final at = (r.from - base).clamp(0, items.length);
        final tail = items.sublist(at);
        var same = r.items.length == tail.length;
        final next = <ChatItem>[];
        for (var i = 0; i < r.items.length; i++) {
          final keep = i < tail.length && tail[i].same(r.items[i]);
          next.add(keep ? tail[i] : r.items[i]);
          if (!keep) same = false;
        }
        if (!same || found != r.found) {
          setState(() {
            items = [...items.sublist(0, at), ...next];
            found = r.found;
          });
        }
      }
      _dropSent();
    } on LinkError {
      // 끊겼으면 입력칸이 알린다. 다시 붙으면 다음 차례에
    } finally {
      _loading = false;
    }
  }

  /// 보낸 말이 대화 기록에 오면 먼저 보인 말풍선을 내린다
  void _dropSent() {
    final s = widget.sent.value;
    if (s == null) return;
    if (items.any((it) => it.kind == 'me' && it.time >= s.at - 3000)) widget.sent.value = null;
  }

  /// 처음 받은 줄에 시킨 말이 없거나 화면이 덜 차면 앞 대화를 저절로 이어 읽는다. 오래 일하는 중이면 기록 끝에는 도구뿐이라
  /// 「하는 중」 말풍선 하나만 떠 있었다 (2026-12-21: 이 맥의 요즘 대화 19개 가운데 10개가 시킨 말까지 2~49MB였다)
  Future<void> _fill() async {
    await WidgetsBinding.instance.endOfFrame;
    if (mounted && _short) await _loadOlder(fill: true);
  }

  bool get _short =>
      !older.followedBy(items).any((it) => it.kind == 'me') ||
      (_scroll.hasClients && _scroll.position.maxScrollExtent <= 0);

  /// 「앞 대화 더 보기」는 한 조각, `fill`이면 다 찰 때까지
  Future<void> _loadOlder({bool fill = false}) async {
    if (_more || start <= 0) return;
    setState(() => _more = true);
    final stop = start - _fillMost;
    try {
      while (await _older() && fill && start > max(0, stop)) {
        await WidgetsBinding.instance.endOfFrame;
        if (!mounted || !_short) break;
      }
    } on LinkError {
      // 다시 누르면 된다
    } finally {
      if (mounted) setState(() => _more = false);
    }
  }

  /// 앞 대화 한 조각(기록 2MB)을 붙인다. 말풍선이 없는 조각(큰 그림뿐인 곳)은 넷까지 건너뛴다. 더 붙일 수 없으면 false
  Future<bool> _older() async {
    final of = epoch;
    var before = start;
    var got = const <ChatItem>[];
    for (var tries = 0; tries < 4 && before > 0 && got.isEmpty; tries++) {
      final o = await link.older(widget.pane.id, before);
      before = o.start;
      got = o.items;
    }
    // 그사이 대화를 처음부터 다시 받았으면 이 조각은 버린다
    if (!mounted || epoch != of || before >= start) return false;
    setState(() {
      older = [...got, ...older];
      start = before;
    });
    return true;
  }

  void _toggle(String k) => setState(() => open.contains(k) ? open.remove(k) : open.add(k));

  @override
  Widget build(BuildContext context) {
    final all = [...older, ...items];
    // 앞 대화를 더 붙여도 이미 있던 줄의 이름이 그대로게 뒤에서부터 센다
    String keyOf(int i) => i < older.length ? 'o${older.length - i}' : 'l${base + i - older.length}';
    final asking = status == 'blocked' && !widget.answered;
    final working = (status == 'working' || (status == 'blocked' && widget.answered)) && !widget.closed;
    final sent = widget.sent.value;

    // 시킨 일마다 (첫 시킨 일 앞에 잘린 것은 me가 없다)
    final turns = <({int? me, List<int> body})>[];
    for (var i = 0; i < all.length; i++) {
      if (all[i].kind == 'me') {
        turns.add((me: i, body: <int>[]));
      } else {
        if (turns.isEmpty) turns.add((me: null, body: <int>[]));
        turns.last.body.add(i);
      }
    }

    final rows = <Widget>[
      if (start > 0) _More(key: const ValueKey('more'), busy: _more, onTap: _loadOlder),
      if (found == false && !widget.closed && all.isEmpty && sent == null)
        Padding(
          key: const ValueKey('none'),
          padding: const EdgeInsets.only(bottom: 8),
          child: Text(
            '아직 대화가 없어요',
            textAlign: TextAlign.center,
            style: type(15, color: C.muted),
          ),
        ),
      if (found == null && !widget.closed)
        Padding(
          key: const ValueKey('wait'),
          padding: const EdgeInsets.only(bottom: 12),
          child: Center(child: Spin(color: C.muted)),
        ),
    ];
    final top = rows.length;
    var wide = false;
    // 줄 사이는 12. 과정 한 줄(`fold`)은 누르는 칸(44)이 글보다 위아래로 10씩 넓어서 그만큼 뺀다
    void add(String key, Widget w, {bool fold = false}) {
      final gap = rows.length == top ? 0.0 : 12.0 - (fold ? 10 : 0) - (wide ? 10 : 0);
      rows.add(
        Padding(
          key: ValueKey(key),
          padding: EdgeInsets.only(top: max(0, gap)),
          child: w,
        ),
      );
      wide = fold;
    }

    // 내 말 위의 시각: 처음, 날이 바뀌었을 때, 앞의 시각에서 5분이 지났을 때
    final now = DateTime.now();
    var shown = 0;
    void when(int ms) {
      if (ms <= 0) return;
      final day = DateTime.fromMillisecondsSinceEpoch(ms).day;
      if (shown > 0 && ms - shown < 5 * 60000 && day == DateTime.fromMillisecondsSinceEpoch(shown).day) return;
      shown = ms;
      add('w$ms', _Note(clock(ms, now), size: 12));
    }

    void put(int i) {
      final it = all[i];
      add(keyOf(i), it.kind == 'note' ? _Note(it.text) : _Ai(it.text));
    }

    List<int> live = const [];
    String liveKey = '';
    for (final (n, t) in turns.indexed) {
      if (t.me case final i?) {
        when(all[i].time);
        add(keyOf(i), _Me(all[i].text));
      }
      final head = t.me ?? t.body.firstOrNull;
      if (head == null) continue;
      final key = 't${keyOf(head)}';
      final last = n == turns.length - 1 && sent == null;
      if (last && working) {
        live = t.body;
        liveKey = key;
        if (live.isNotEmpty && open.contains(key)) add('${key}s', _steps(all, live, keyOf));
        continue;
      }
      // 과정과 답을 가르는 자리: 마지막 도구 묶음 뒤부터 답. 허락을 기다리는 중이면 (마지막 도구가 허락할 일) 마지막 말부터
      final cut = last && asking
          ? t.body.lastIndexWhere((i) => all[i].kind == 'ai')
          : t.body.lastIndexWhere((i) => all[i].kind == 'tools') + 1;
      final proc = [
        ...t.body.sublist(0, cut < 0 ? t.body.length : cut),
        if (last && asking && cut >= 0) ...t.body.sublist(cut + 1).where((i) => all[i].kind == 'tools'),
      ];
      final tools = [for (final i in proc) ...all[i].tools.where((x) => !(last && asking) || x.done)];
      final said = [
        for (final i in t.body)
          if (all[i].kind != 'tools' && (tools.isEmpty || !proc.contains(i))) i,
      ];
      void process() {
        if (tools.isEmpty) return;
        final files = {
          for (final x in tools)
            if (x.group == 'write' && x.target.isNotEmpty) x.target,
        }.length;
        final from = t.me == null ? 0 : all[t.me!].time, to = all[t.body.last].time;
        final text = [
          '도구 ${tools.length}번',
          if (files > 0) '파일 $files개 고침',
          if (from > 0 && to > from) _span(to - from),
        ].join(' · ');
        add(
          key,
          _Fold(text, open: open.contains(key), onToggle: () => _toggle(key), body: () => _steps(all, proc, keyOf)),
          fold: true,
        );
      }

      // 과정 한 줄은 답 말풍선 바로 아래에. 답이 없으면(하다가 멈춤) 알림 위에
      final answer = said.lastIndexWhere((i) => all[i].kind == 'ai');
      if (answer < 0) process();
      for (final (k, i) in said.indexed) {
        put(i);
        if (k == answer) process();
      }
    }

    if (sent != null) {
      when(sent.at);
      add('sent', _Me(_sentText(sent)));
    }
    if (working || sent != null) {
      final running = [for (final i in live) ...all[i].tools.where((t) => !t.done)];
      final helpers = running.where((t) => t.group == 'agent').length;
      final Line? does = helpers > 1
          ? (text: '팀원 $helpers명이 일하고 있어요', mono: false)
          : (running.isEmpty ? null : doing(running.last));
      add('live', _Working(does, onToggle: live.isEmpty ? null : () => _toggle(liveKey)));
    }

    // 아래부터 쌓는다: 맨 아래를 보고 있으면 새 줄이 와도 맨 아래, 앞 대화를 붙여도 보던 자리 그대로
    final places = {for (final (i, w) in rows.indexed) w.key!: rows.length - 1 - i};
    return Stack(
      children: [
        ListView.builder(
          controller: _scroll,
          reverse: true,
          padding: const EdgeInsets.fromLTRB(14, 18, 14, 16),
          keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
          itemCount: rows.length,
          // 줄이 늘어 번호가 밀려도 그리던 줄을 그대로 쓴다 (옆으로 밀어 둔 코드 · 표가 제자리로 돌아가지 않게)
          findChildIndexCallback: (key) => places[key],
          itemBuilder: (_, i) => rows[rows.length - 1 - i],
        ),
        _edge(Alignment.topCenter),
        _edge(Alignment.bottomCenter),
      ],
    );
  }

  /// 머리와 입력칸 밑으로 들어가는 글은 끊기지 않고 사라지게 (맨 아래를 볼 때는 목록의 여백 안이라 아무것도 안 가린다)
  Widget _edge(Alignment side) => Align(
    alignment: side,
    child: IgnorePointer(
      child: Container(
        height: 14,
        decoration: BoxDecoration(
          gradient: LinearGradient(begin: side, end: -side, colors: [C.bg, C.bg.withValues(alpha: 0)]),
        ),
      ),
    ),
  );

  /// 펼친 과정: 중간 말(흐리게)과 도구 묶음
  Widget _steps(List<ChatItem> all, List<int> body, String Function(int) keyOf) {
    final out = <Widget>[];
    String? prev;
    for (final i in body) {
      final it = all[i], k = keyOf(i);
      final tools = it.kind == 'tools';
      // 도구 묶음 한 줄은 누르는 칸(44)이 넓어서 사이를 두지 않는다
      final gap = prev == null || (tools && prev == 'tools') ? 0.0 : (tools || prev == 'tools' ? 2.0 : 10.0);
      prev = it.kind;
      out.add(
        Padding(
          key: ValueKey(k),
          // 도구 묶음 한 줄은 누르는 칸이 4씩 넓다: 글과 왼쪽 끝을 맞춘다
          padding: EdgeInsets.only(left: tools ? 0 : 4, top: gap),
          child: tools
              ? _Fold(
                  _counts(it.tools),
                  open: open.contains(k),
                  onToggle: () => _toggle(k),
                  body: () => _ToolList(it.tools),
                )
              : GestureDetector(
                  onLongPress: () => copyText(context, it.text),
                  child: Md(it.text, color: C.text2, size: 15, code: C.surface),
                ),
        ),
      );
    }
    return Padding(
      padding: const EdgeInsets.fromLTRB(0, 0, 4, 6),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: out),
    );
  }

  String _sentText(Sent s) {
    if (s.photos == 0) return s.text;
    final p = '사진 ${s.photos}장';
    return s.text.isEmpty ? p : '$p\n${s.text}';
  }
}

/// 앞 대화 더 보기
class _More extends StatelessWidget {
  const _More({super.key, required this.busy, required this.onTap});
  final bool busy;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Center(
    child: Press(
      onTap: busy ? null : onTap,
      child: Container(
        height: 44,
        padding: const EdgeInsets.symmetric(horizontal: 20),
        alignment: Alignment.center,
        child: busy ? Spin(size: 16, color: C.muted) : Text('앞 대화 더 보기', style: type(13.5, color: C.muted)),
      ),
    ),
  );
}

/// 말풍선: 내 말은 오른쪽, 답은 왼쪽. 너비는 글에 맞추고, 길면 화면 너비의 이만큼까지 (가로로 눕히면 너무 길어지지 않게)
class _Bubble extends StatelessWidget {
  const _Bubble({
    required this.child,
    this.mine = false,
    this.round = 20,
    this.padding = const EdgeInsets.fromLTRB(15, 11, 15, 12),
  });
  final Widget child;
  final bool mine;
  final double round;
  final EdgeInsets padding;

  @override
  Widget build(BuildContext context) {
    final r = Radius.circular(round);
    const tail = Radius.circular(6);
    return LayoutBuilder(
      builder: (_, box) => Align(
        alignment: mine ? Alignment.centerRight : Alignment.centerLeft,
        child: Container(
          constraints: BoxConstraints(maxWidth: mine ? min(480, box.maxWidth * .765) : min(560, box.maxWidth * .875)),
          padding: padding,
          decoration: BoxDecoration(
            color: mine ? C.soft : C.surface,
            borderRadius: BorderRadius.only(
              topLeft: r,
              topRight: r,
              bottomLeft: mine ? r : tail,
              bottomRight: mine ? tail : r,
            ),
          ),
          child: child,
        ),
      ),
    );
  }
}

/// 내 말. 길게 누르면 복사
class _Me extends StatelessWidget {
  const _Me(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => GestureDetector(
    onLongPress: () => copyText(context, text),
    child: _Bubble(
      mine: true,
      padding: const EdgeInsets.symmetric(horizontal: 15, vertical: 10),
      child: Words(text, style: type(16, height: 1.5)),
    ),
  );
}

/// 답. 길게 누르면 복사
class _Ai extends StatelessWidget {
  const _Ai(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => GestureDetector(
    onLongPress: () => copyText(context, text),
    child: _Bubble(child: Md(text)),
  );
}

/// 가운데의 흐린 글: 시각 · 멈췄어요 · 대화를 줄였어요
class _Note extends StatelessWidget {
  const _Note(this.text, {this.size = 13});
  final String text;
  final double size;

  @override
  Widget build(BuildContext context) => Words(
    text,
    align: TextAlign.center,
    style: type(size, color: C.muted),
  );
}

/// 접어 둔 것 한 줄 (끝난 일의 과정 · 과정 안의 도구 묶음). 누르면 바로 아래에 편다.
/// 목록이 아래부터 쌓여서 그냥 펴면 누른 줄이 편 만큼 위로 튄다: 먼저 안 보이게 그려 높이를 재고, 펴고 접는 그림에서 목록도 그만큼
/// 옮긴다 (화면이 다 안 차는 짧은 대화면 목록이 미끄러져 다시 아래에 붙는다)
class _Fold extends StatefulWidget {
  const _Fold(this.text, {required this.open, required this.onToggle, required this.body});
  final String text;
  final bool open;
  final VoidCallback onToggle;
  final Widget Function() body;

  @override
  State<_Fold> createState() => _FoldState();
}

class _FoldState extends State<_Fold> {
  final _body = GlobalKey();
  bool _measuring = false;

  double get _tall => (_body.currentContext!.findRenderObject()! as RenderBox).size.height;

  void _tap() {
    if (_measuring) return;
    final list = Scrollable.of(context);
    if (widget.open) {
      final tall = _tall;
      widget.onToggle();
      list.position.jumpTo(list.position.pixels - tall);
      return;
    }
    setState(() => _measuring = true);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _measuring = false;
      final line = context.findRenderObject()! as RenderBox, view = list.context.findRenderObject()! as RenderBox;
      final at = line.localToGlobal(Offset.zero, ancestor: view).dy, tall = _tall;
      widget.onToggle();
      list.position.jumpTo(list.position.pixels + tall);
      // 화면 아래로 넘친 만큼 올려 보인다 (누른 줄은 남는 데까지)
      final up = min(at + line.size.height + tall + 16 - view.size.height, at - 8);
      if (up > 0) {
        list.position.animateTo(
          list.position.pixels - up,
          duration: const Duration(milliseconds: 240),
          curve: Curves.easeOutCubic,
        );
      }
    });
  }

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Press(
        onTap: _tap,
        label: '${widget.text}, 과정 ${widget.open ? '접기' : '보기'}',
        child: Container(
          height: 44,
          padding: const EdgeInsets.symmetric(horizontal: 4),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Flexible(
                child: Text(
                  widget.text,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: type(13, color: C.muted),
                ),
              ),
              const SizedBox(width: 4),
              SkIcon(widget.open ? Ic.down : Ic.right, size: 14, stroke: 2, color: C.muted),
            ],
          ),
        ),
      ),
      if (widget.open || _measuring)
        Offstage(
          offstage: !widget.open,
          child: KeyedSubtree(key: _body, child: widget.body()),
        ),
    ],
  );
}

/// 도구 묶음 한 줄 요약: 읽음 3 · 고침 1
String _counts(List<ChatTool> tools) {
  final n = <String, int>{};
  for (final t in tools) {
    n[t.group] = (n[t.group] ?? 0) + 1;
  }
  return n.entries.map((e) => '${_word[e.key] ?? '기타'} ${e.value}').join(' · ');
}

/// 펼친 도구 묶음: 도구마다 한 줄 (명령 · 파일, 고친 줄 수나 실패)
class _ToolList extends StatelessWidget {
  const _ToolList(this.tools);
  final List<ChatTool> tools;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.fromLTRB(16, 0, 0, 6),
    child: Column(
      children: [
        for (final t in tools)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 3),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    t.cmd.isNotEmpty ? gist(t.cmd) : (t.target.isEmpty ? t.name : t.target),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: mono(13, color: C.text2),
                  ),
                ),
                const SizedBox(width: 10),
                _result(t),
              ],
            ),
          ),
      ],
    ),
  );

  Widget _result(ChatTool t) {
    if (t.failed) return Text('실패', style: type(13, color: C.ask));
    if (!t.done) return const Spin(size: 13);
    if (t.add == 0 && t.del == 0) return const SizedBox.shrink();
    return Text.rich(
      TextSpan(
        children: [
          if (t.add > 0)
            TextSpan(
              text: '+${t.add}',
              style: mono(13, color: C.add),
            ),
          if (t.add > 0 && t.del > 0) const TextSpan(text: ' '),
          if (t.del > 0)
            TextSpan(
              text: '−${t.del}',
              style: mono(13, color: C.ask),
            ),
        ],
      ),
    );
  }
}

/// 하는 중인 일: 도는 고리 + 지금 하는 명령 · 파일 (생각하는 중이면 고리만). 누르면 그동안의 과정을 위에 편다
class _Working extends StatelessWidget {
  const _Working(this.now, {required this.onToggle});
  final Line? now;
  final VoidCallback? onToggle;

  @override
  Widget build(BuildContext context) => Press(
    onTap: onToggle,
    child: _Bubble(
      round: 22,
      padding: const EdgeInsets.fromLTRB(14, 0, 16, 0),
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: 44),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Spin(),
            if (now case final n?) ...[
              const SizedBox(width: 11),
              Flexible(
                child: Text(
                  n.text,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: n.mono ? mono(13.5, color: C.text2) : type(14.5, color: C.text2),
                ),
              ),
            ],
          ],
        ),
      ),
    ),
  );
}
