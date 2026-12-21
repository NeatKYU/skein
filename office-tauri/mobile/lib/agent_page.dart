// 에이전트 화면 (2026-12-21 새 모양): 머리(‹ · 얼굴 · 이름 · 프로젝트 · 터미널로 보기) · 대화(chat.dart)나 터미널(term.dart)은 시안 1,
// 맨 아래 입력칸(input.dart)만 시안 2. 허락을 기다리면 입력칸 자리에 그 창의 칸(ask.dart)이 올라온다.
// Claude · Codex는 대화로 보고 머리의 단추로 터미널과 오간다 (고른 보기는 기억한다). 다른 에이전트 · 셸 · `chat`을 모르는 예전 맥은 터미널만.
// 맥에 묻는 일(새 대화 줄 · 허락 창 · 봤다고 알리기 · 터미널 붙기)은 앱이 앞에 있을 때만 한다.
import 'dart:async';
import 'dart:math';

import 'package:flutter/material.dart';
import 'package:image_picker/image_picker.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'ask.dart';
import 'chat.dart';
import 'draft.dart';
import 'icons.dart';
import 'input.dart';
import 'link.dart';
import 'term.dart';
import 'theme.dart';

/// 에이전트를 대화로 볼지 터미널로 볼지 (shared_preferences, 'chat' | 'term')
const _viewKey = 'agent_view';

/// 답한 창을 맥이 치울 때까지 다시 띄우지 않고 기다리는 시간
const _settling = Duration(seconds: 5);

/// 머리의 높이
const _headTall = 56.0;

class AgentPage extends StatefulWidget {
  const AgentPage({super.key, required this.link, required this.id});
  final Link link;
  final String id;

  @override
  State<AgentPage> createState() => _AgentPageState();
}

class _AgentPageState extends State<AgentPage> {
  /// 한 번 읽으면 앱이 켜져 있는 동안 들고 있는다 (열 때마다 빈 화면이 번쩍이지 않게)
  static bool? _kept;
  bool? _asChat = _kept;

  late final draft = Draft.of(widget.link, widget.id);
  final sent = ValueNotifier<Sent?>(null);
  final focus = FocusNode(), replyFocus = FocusNode();

  /// 고르는 창에 직접 쓰는 답 (에이전트에게 쓰던 글과 섞이지 않게 따로)
  final reply = TextEditingController();

  /// 마지막으로 본 자리 (끝나서 목록에서 빠져도 그린다)
  Pane? _pane;
  String _status = '';

  /// 앱이 앞에 있다
  bool _front = true;
  late final AppLifecycleListener _life;

  /// 터미널이 알린 끝남 · 오류
  String? _ended;
  String? _error;
  bool _sending = false;

  /// 이 창만 터미널로 보는 중 (창이 풀리면 대화로 돌아온다)
  bool _here = false;

  /// 허락 창: 지금 읽은 것(`_read` 전엔 아직 안 읽음), 막 답한 것
  Asking? _ask, _done;
  DateTime? _doneAt;
  bool _read = false, _reading = false, _refused = false, _seeing = false;
  Timer? _askTimer;

  Link get link => widget.link;

  /// 대화 기록을 읽을 수 있는 에이전트 (맥이 `chat`을 알고, 지금 Claude · Codex가 떠 있다)
  bool get _chatty => (_pane?.chatty ?? false) && link.can.contains('chat');
  bool get _chat => _chatty && !_here && (_asChat ?? true);

  /// 자리가 끝났다: 터미널이 알렸거나, 목록에서 빠졌다
  bool get _gone => _ended != null || (link.state == LinkState.online && link.listed && link.pane(widget.id) == null);

  @override
  void initState() {
    super.initState();
    if (_asChat == null) {
      SharedPreferences.getInstance().then((p) {
        _kept = p.getString(_viewKey) != 'term';
        if (mounted) setState(() => _asChat = _kept);
      });
    }
    _life = AppLifecycleListener(onHide: () => _shown(false), onShow: () => _shown(true));
    link.addListener(_changed);
    _changed();
  }

  @override
  void dispose() {
    link.removeListener(_changed);
    _life.dispose();
    _askTimer?.cancel();
    focus.dispose();
    replyFocus.dispose();
    reply.dispose();
    sent.dispose();
    super.dispose();
  }

  void _shown(bool front) {
    setState(() => _front = front);
    _follow();
  }

  void _changed() {
    final p = link.pane(widget.id);
    if (p != null) _pane = p;
    final s = p?.status ?? '';
    if (s != _status) {
      final was = _status;
      _status = s;
      _askTimer?.cancel();
      _askTimer = null;
      _ask = _done = null;
      _read = false;
      reply.clear();
      if (was == 'blocked') {
        _here = false;
        // 「거절」 뒤에는 할 말이 있다: 입력칸으로
        if (_refused && _front && p != null) focus.requestFocus();
        _refused = false;
      }
    }
    _follow();
  }

  /// 보고 있는 동안: 허락 창을 1.5초마다 읽고, 안 읽음이면 봤다고 맥에 알린다
  void _follow() {
    final here = _front && link.state == LinkState.online;
    if (here && _status == 'blocked' && (_pane?.agent ?? false) && link.can.contains('choices')) {
      if (_askTimer == null) {
        _askTimer = Timer.periodic(const Duration(milliseconds: 1500), (_) => _readAsk());
        _readAsk();
      }
    } else {
      _askTimer?.cancel();
      _askTimer = null;
    }
    if (here && _status == 'done' && !_seeing && link.can.contains('seen')) {
      _seeing = true;
      link.seen(widget.id).catchError((_) {}).whenComplete(() => _seeing = false);
    }
  }

  Future<void> _readAsk() async {
    if (_reading) return;
    _reading = true;
    try {
      final a = await link.choices(widget.id);
      if (!mounted || _status != 'blocked') return;
      final done = _done;
      if (done != null) {
        // 막 답한 창이 아직 남아 있거나, 창은 사라졌는데 상태가 아직 안 바뀌었다
        final same = a.choices.isEmpty || a.same(done);
        if (same && DateTime.now().difference(_doneAt!) < _settling) return;
      } else if (_read && a.same(_ask)) {
        return;
      }
      setState(() {
        _ask = a;
        _read = true;
        _done = null;
      });
    } on LinkError {
      if (mounted && !_read) setState(() => _read = true);
    } finally {
      _reading = false;
    }
  }

  /// 창에 답한다: 칸을 바로 치우고, 맥이 못 받았으면 까닭과 함께 다시 띄운다
  Future<void> _answer(Future<void> Function() go, {bool refuse = false}) async {
    setState(() {
      _done = _ask ?? const Asking();
      _doneAt = DateTime.now();
      _error = null;
      _refused = refuse;
    });
    try {
      await go();
      reply.clear();
      // 바로 다음 창이 뜨는 일이 많다: 맥 화면이 바뀔 틈만 주고 다시 읽는다
      await Future<void>.delayed(const Duration(milliseconds: 600));
      if (mounted && _askTimer != null) _readAsk();
    } on LinkError catch (e) {
      if (!mounted) return;
      setState(() {
        _done = null;
        _refused = false;
        _error = e.message;
      });
      if (_askTimer != null) _readAsk();
    }
  }

  Future<void> _send() async {
    if (_sending || draft.empty || draft.busy || _status == 'blocked' || link.state != LinkState.online) return;
    if (!_chatty) {
      link.sendText(draft.take().$1.trim());
      return;
    }
    final out = draft.take();
    final text = out.$1.trim();
    final files = [for (final p in out.$2) ?p.path];
    setState(() {
      _sending = true;
      _error = null;
    });
    if (_chat) sent.value = Sent(text, files.length);
    try {
      await link.say(widget.id, text, files: files);
    } on LinkError catch (e) {
      draft.putBack(out);
      if (!mounted) return;
      sent.value = null;
      setState(() => _error = e.message);
    } finally {
      if (mounted) setState(() => _sending = false);
    }
  }

  void _reply(Choice free) {
    final text = reply.text.trim();
    if (text.isEmpty) return;
    replyFocus.unfocus();
    _answer(() => link.pick(widget.id, free, say: text));
  }

  Future<void> _stop() async {
    try {
      await link.interrupt(widget.id);
    } on LinkError catch (e) {
      if (mounted) setState(() => _error = e.message);
    }
  }

  Future<void> _photo() async {
    final room = maxPhotos - draft.photos.length;
    if (room <= 0) return;
    final picker = ImagePicker();
    final List<XFile> got;
    try {
      // 2000px 안으로 줄여 JPEG(HEIC는 JPEG로 바뀐다) · PNG(스크린숏)로 받는다
      if (room == 1) {
        final one = await picker.pickImage(
          source: ImageSource.gallery,
          maxWidth: 2000,
          maxHeight: 2000,
          imageQuality: 85,
          requestFullMetadata: false,
        );
        got = [?one];
      } else {
        got = await picker.pickMultiImage(
          maxWidth: 2000,
          maxHeight: 2000,
          imageQuality: 85,
          limit: room,
          requestFullMetadata: false,
        );
      }
    } catch (_) {
      if (mounted) setState(() => _error = '사진을 고르지 못했어요');
      return;
    }
    for (final x in got.take(room)) {
      draft.add(link, x);
    }
  }

  void _view(bool chat) {
    setState(() {
      _here = false;
      _asChat = _kept = chat;
    });
    SharedPreferences.getInstance().then((p) => p.setString(_viewKey, chat ? 'chat' : 'term'));
  }

  void _back() => Navigator.of(context).maybePop();

  @override
  Widget build(BuildContext context) => Scaffold(
    body: SafeArea(
      bottom: false,
      child: ListenableBuilder(
        listenable: link,
        builder: (context, _) => LayoutBuilder(builder: (context, box) => _layout(context, box.maxHeight)),
      ),
    ),
  );

  Widget _layout(BuildContext context, double height) {
    final p = link.pane(widget.id) ?? _pane;
    if (p == null || _asChat == null) return const SizedBox.expand();
    final online = link.state == LinkState.online;
    final gone = _gone, chat = _chat;
    final blocked = !gone && p.status == 'blocked' && p.agent;
    final answered = blocked && _done != null;
    final asking = blocked && !answered;
    // 가로로 눕혀 자판을 올리면 남는 높이가 200도 안 된다: 그동안 머리를 접어 대화와 입력칸에 준다
    final head = height < 300 ? 0.0 : _headTall;

    final Widget foot;
    if (gone) {
      foot = _Leave(text: _ended ?? '이 자리가 끝났어요', onTap: _back);
    } else if (asking) {
      foot = _asking(chat);
    } else {
      foot = _composer(p, online: online, chat: chat, waiting: blocked);
    }
    final below = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (_error != null) _Problem(_error!, onClose: () => setState(() => _error = null)),
        if (!chat && !gone)
          Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: TermKeys(onKey: online ? link.input : null),
          ),
        Flexible(child: foot),
        // 홈 막대 위로 조금 띄운다 (자판이 올라오면 자판 바로 위). 허락 칸은 화면 끝까지 닿는다
        if (!asking) SizedBox(height: max(10, MediaQuery.paddingOf(context).bottom + 2)),
      ],
    );
    return Column(
      children: [
        if (head > 0)
          _Head(pane: p, gone: gone, onBack: _back, chat: chat, onView: _chatty && !gone ? () => _view(!chat) : null),
        Expanded(
          child: AnimatedOpacity(
            opacity: online ? 1 : .5,
            duration: const Duration(milliseconds: 200),
            child: chat
                ? ChatFeed(
                    link: link,
                    pane: p,
                    sent: sent,
                    active: _front,
                    answered: answered && !_refused,
                    closed: gone,
                  )
                // 터미널에 붙으면 그 자리가 폰 크기로 바뀐다: 앱이 뒤에 있는 동안은 떨어진다
                : _front
                ? TermView(
                    link: link,
                    id: widget.id,
                    onEnded: (why) {
                      if (mounted && why != _ended) setState(() => _ended = why);
                    },
                  )
                : const TermCard(),
          ),
        ),
        // 보기가 많거나 자판이 올라와 자리가 모자라면 허락 칸 안에서 밀고, 긴 글은 입력칸 안에서 굴린다
        ConstrainedBox(
          constraints: BoxConstraints(maxHeight: max(0, height - head - 24)),
          // 허락 칸 ↔ 입력칸이 바뀔 때 대화가 튀지 않게. 터미널은 크기가 바뀔 때마다 에이전트가 다시 그려서 한 번에 바꾼다
          child: chat
              ? AnimatedSize(
                  duration: const Duration(milliseconds: 200),
                  curve: Curves.easeOutCubic,
                  alignment: Alignment.topCenter,
                  child: below,
                )
              : below,
        ),
      ],
    );
  }

  /// 허락 · 고르는 창
  Widget _asking(bool chat) {
    final can = link.can.contains('choices');
    if (can && !_read) return const AskWaiting();
    final ask = _ask ?? const Asking();
    // 여럿 고르는 창은 터미널의 키로 고른다
    if (!chat && ask.multi) return SizedBox(height: MediaQuery.paddingOf(context).bottom);
    final free = ask.multi ? null : ask.free;
    return AskPanel(
      ask: ask,
      onPick: (c) => _answer(() => link.pick(widget.id, c)),
      onRefuse: () => _answer(() => link.refuse(widget.id), refuse: true),
      onTerminal: chat ? () => setState(() => _here = true) : null,
      onKeys: chat ? null : (yes) => _answer(() async => link.answer(yes), refuse: !yes),
      reply: free == null
          ? null
          : Pill(
              text: reply,
              focus: replyFocus,
              hint: '직접 답하기',
              maxLines: 3,
              fill: C.bg,
              onSubmit: () => _reply(free),
              end: ListenableBuilder(
                listenable: reply,
                builder: (_, _) =>
                    EndButton(Ic.up, label: '답하기', on: reply.text.trim().isNotEmpty, onTap: () => _reply(free)),
              ),
            ),
    );
  }

  /// 입력칸. `waiting` = 막 답해서 맥이 상태를 바꾸기를 기다린다 (지금 보내면 다음 창의 보기를 고를 수 있다)
  Widget _composer(Pane p, {required bool online, required bool chat, required bool waiting}) {
    final who = p.kind == 'codex' ? 'Codex' : 'Claude';
    final hint = !online ? '맥과 연결하는 중…' : (_chatty ? '$who에게 보내기' : (p.agent ? '에이전트에게 보내기' : '보낼 명령'));
    final working = p.status == 'working' || (waiting && !_refused);
    return ListenableBuilder(
      listenable: Listenable.merge([draft, draft.text]),
      builder: (context, _) {
        final ready = !draft.empty && !draft.busy;
        return Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (draft.photos.isNotEmpty)
              SizedBox(
                height: 74,
                child: ListView.separated(
                  scrollDirection: Axis.horizontal,
                  padding: const EdgeInsets.fromLTRB(12, 0, 12, 10),
                  itemCount: draft.photos.length,
                  separatorBuilder: (_, _) => const SizedBox(width: 8),
                  itemBuilder: (_, i) => PhotoChip(
                    key: ObjectKey(draft.photos[i]),
                    photo: draft.photos[i],
                    onRemove: () => draft.remove(draft.photos[i]),
                  ),
                ),
              ),
            Flexible(
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 12),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.end,
                  children: [
                    if (_chatty && link.can.contains('put')) ...[
                      SideButton(Ic.plus, label: '사진 넣기', onTap: draft.photos.length < maxPhotos ? _photo : null),
                      const SizedBox(width: 8),
                    ],
                    Expanded(
                      child: Pill(
                        text: draft.text,
                        focus: focus,
                        hint: hint,
                        onSubmit: _send,
                        // 일하는 중에 쓴 글은 보내면 다음 차례에 읽는다. 쓴 게 없으면 그 자리는 멈추기
                        end: chat && working && draft.empty && !draft.busy
                            ? EndButton(Ic.stop, label: '멈추기', on: online && !waiting, onTap: _stop, quiet: true)
                            : EndButton(
                                Ic.up,
                                label: '보내기',
                                on: online && ready && !waiting && !_sending,
                                onTap: _send,
                                busy: _sending || draft.busy,
                              ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ],
        );
      },
    );
  }
}

/// 머리: ‹ · 얼굴(상태 링) · 이름 · 프로젝트 · 터미널 ↔ 대화
class _Head extends StatelessWidget {
  const _Head({required this.pane, required this.gone, required this.onBack, required this.chat, required this.onView});
  final Pane pane;
  final bool gone, chat;
  final VoidCallback onBack;

  /// 보기를 바꿀 수 있을 때만 (Claude · Codex)
  final VoidCallback? onView;

  @override
  Widget build(BuildContext context) {
    final p = pane, status = gone ? 'unknown' : pane.status;
    return Container(
      height: _headTall,
      padding: const EdgeInsets.fromLTRB(6, 0, 8, 0),
      child: MediaQuery.withClampedTextScaling(
        maxScaleFactor: 1.25,
        child: Row(
          children: [
            BackPress(onTap: onBack),
            const SizedBox(width: 2),
            Face(kind: p.agent ? p.kind : 'shell', status: status, size: 36, behind: p.bg > 0 && !gone),
            const SizedBox(width: 11),
            Expanded(
              child: Semantics(
                header: true,
                label: p.agent && !gone ? '${p.name}, ${p.folder}, ${statusText(status)}' : '${p.name}, ${p.folder}',
                excludeSemantics: true,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      p.name,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: type(16.5, weight: FontWeight.w600),
                    ),
                    if (p.folder.isNotEmpty) ...[
                      const SizedBox(height: 1),
                      Text(
                        p.folder,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: type(12.5, color: C.muted),
                      ),
                    ],
                  ],
                ),
              ),
            ),
            if (onView != null)
              Press(
                onTap: onView,
                label: chat ? '터미널로 보기' : '대화로 보기',
                child: SizedBox.square(
                  dimension: 44,
                  child: Center(child: SkIcon(chat ? Ic.term : Ic.chat, color: C.text2)),
                ),
              ),
          ],
        ),
      ),
    );
  }
}

/// 맥이 거절했거나 못 보낸 까닭 한 줄
class _Problem extends StatelessWidget {
  const _Problem(this.text, {required this.onClose});
  final String text;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) => Container(
    margin: const EdgeInsets.fromLTRB(12, 0, 12, 8),
    padding: const EdgeInsets.only(left: 16),
    decoration: BoxDecoration(color: C.surface, borderRadius: BorderRadius.circular(18)),
    child: Row(
      children: [
        Expanded(
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 11),
            child: Words(text, style: type(14, color: C.ask, height: 1.4)),
          ),
        ),
        Press(
          onTap: onClose,
          label: '닫기',
          child: SizedBox.square(
            dimension: 46,
            child: Center(child: SkIcon(Ic.close, size: 18, color: C.muted)),
          ),
        ),
      ],
    ),
  );
}

/// 끝난 자리: 입력칸 대신 목록으로
class _Leave extends StatelessWidget {
  const _Leave({required this.text, required this.onTap});
  final String text;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: 12),
    child: Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 4, 12, 12),
          child: Words(
            text,
            align: TextAlign.center,
            style: type(14, color: C.muted, height: 1.4),
          ),
        ),
        Press(
          onTap: onTap,
          child: Container(
            constraints: const BoxConstraints(minHeight: 50),
            alignment: Alignment.center,
            decoration: BoxDecoration(color: C.surface, borderRadius: BorderRadius.circular(25)),
            child: Text('목록으로', style: type(16, weight: FontWeight.w500)),
          ),
        ),
      ],
    ),
  );
}
