// 화면을 가짜 맥으로: 목록 → 에이전트, 말풍선과 과정, 허락 칸, 봤다고 알리기, 쓰던 글, 입력칸 단추, 가로 · 자판, 설정의 밝게 (2026-12-21 새 모양)
import 'dart:math';

import 'package:cryptography/cryptography.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:skein_mobile/agents_page.dart';
import 'package:skein_mobile/ask.dart';
import 'package:skein_mobile/chat.dart';
import 'package:skein_mobile/icons.dart';
import 'package:skein_mobile/input.dart';
import 'package:skein_mobile/link.dart';
import 'package:skein_mobile/md.dart';
import 'package:skein_mobile/pair_page.dart';
import 'package:skein_mobile/term.dart';
import 'package:skein_mobile/theme.dart';

const mb = 1024 * 1024;

/// 맥 대신 답하는 줄. 물은 것을 `log`에 적는다
class FakeLink extends Link {
  FakeLink(SimpleKeyPair me)
    : super(
        mac: MacInfo(name: 'MacBook Pro', key: '0' * 64, addrs: const [], port: 1),
        me: me,
        phoneName: '시험 폰',
      ) {
    state = LinkState.online;
    can = {'chat', 'choices', 'put', 'lines', 'seen'};
    listed = true;
  }

  final log = <String>[];
  final status = {'k1': 'idle', 'k2': 'blocked', 'k3': 'done'};
  LinkError? refuseAll;

  /// 허락 대신 직접 답을 쓰는 물음 창
  bool question = false;

  /// 자리마다의 대화 (없으면 시킨 일 하나와 답 하나)
  final talks = <String, List<Map<String, dynamic>>>{};

  /// 자리마다의 앞 대화: 기록의 이 바이트 앞 조각 (그 조각의 처음, 줄들). 첫 번째가 처음 받은 줄의 바로 앞
  final past = <String, Map<int, (int, List<Map<String, dynamic>>)>>{};
  LinkError? noOlder;

  void push() {
    panes = [
      for (final e in status.entries)
        Pane.fromJson({
          'id': e.key,
          'kind': 'claude',
          'name': '에이전트 ${e.key}',
          'folder': 'skein',
          'status': e.value,
          'agent': true,
          'last': '${e.key}의 마지막 말',
        }),
    ];
    notifyListeners();
  }

  void set(String id, String s) {
    status[id] = s;
    push();
  }

  Future<void> _did(String what) async {
    log.add(what);
    if (refuseAll case final e?) throw e;
  }

  @override
  Future<ChatPage> chat(String id, {required int have, required int epoch}) async {
    log.add('chat $id');
    final all =
        talks[id] ??
        [
          {'kind': 'me', 'text': '$id에게 시킨 일', 'time': 1000},
          {'kind': 'ai', 'text': '$id의 답', 'time': 2000},
        ];
    final from = epoch == 1 ? have : 0;
    final start = past[id]?.keys.first ?? 0;
    return ChatPage.fromJson({'found': true, 'epoch': 1, 'from': from, 'start': start, 'items': all.sublist(from)});
  }

  @override
  Future<ChatPage> older(String id, int before) async {
    log.add('older $id ${before ~/ mb}');
    if (noOlder case final e?) throw e;
    final (start, items) = past[id]![before]!;
    return ChatPage.fromJson({'start': start, 'items': items});
  }

  @override
  Future<Asking> choices(String id) async {
    log.add('choices $id');
    if (question) {
      return Asking.fromJson({
        'choices': [
          {'n': 1, 'text': '이 맥에만', 'on': true, 'note': '설정 폴더에 남겨요.'},
          {'n': 2, 'text': '서버에', 'on': false, 'note': '계정으로 어디서나 같아요.'},
          {'n': 3, 'text': 'Type something else', 'on': false},
        ],
        'asked': {'text': '저장 위치를 어디로 할까요?', 'mono': false},
        'free': 3,
      });
    }
    return Asking.fromJson({
      'choices': [
        {'n': 1, 'text': 'Yes', 'on': true},
        {'n': 2, 'text': "Yes, and don't ask again for npm run build commands in /r", 'on': false},
        {'n': 3, 'text': 'No', 'on': false},
      ],
      'asked': {'text': 'npm run build', 'mono': true},
    });
  }

  @override
  Future<void> pick(String id, Choice c, {String? say}) => _did('pick $id ${c.n}');
  @override
  Future<void> refuse(String id) => _did('refuse $id');
  @override
  Future<void> seen(String id) => _did('seen $id');
  @override
  Future<void> say(String id, String text, {List<String> files = const []}) => _did('say $id $text');
  @override
  Future<void> readLines() => _did('lines');
}

void main() {
  late FakeLink link;

  /// `Words`로 그린 글 (한글 낱말 사이에 이음표가 든다)
  Finder words(String s) => find.text(keepWords(s));
  Finder icon(Ic ic) => find.byWidgetPredicate((w) => w is SkIcon && w.ic == ic);
  Finder box(Finder of) => find.ancestor(of: of, matching: find.byType(Container)).first;

  Future<void> open(WidgetTester t) async {
    SharedPreferences.setMockInitialValues({});
    t.view.physicalSize = const Size(402 * 3, 874 * 3);
    t.view.devicePixelRatio = 3;
    addTearDown(t.view.reset);
    link = FakeLink(await t.runAsync(X25519().newKeyPair) as SimpleKeyPair)..push();
    addTearDown(link.dispose);
    addTearDown(() => look.value = Look.dark);
    await t.pumpWidget(
      SkeinFrame(
        home: AgentsPage(link: link, onForget: () async => link.log.add('forget')),
      ),
    );
    await t.pump();
  }

  /// 도는 고리 때문에 pumpAndSettle은 끝나지 않는다
  Future<void> settle(WidgetTester t) async {
    for (var i = 0; i < 12; i++) {
      await t.pump(const Duration(milliseconds: 60));
    }
  }

  Future<void> close(WidgetTester t) async {
    await t.pumpWidget(const SizedBox());
    await t.pump(const Duration(seconds: 31));
  }

  testWidgets('목록에 둘째 줄이 보이고, 누르면 그 에이전트의 대화가 열린다', (t) async {
    await open(t);
    expect(find.text('k1의 마지막 말'), findsOneWidget);
    expect(find.text('1'), findsOneWidget); // 허락을 기다리는 수
    expect(link.log, contains('lines'));
    await t.tap(find.text('에이전트 k1'));
    await settle(t);
    expect(find.textContaining('시\u200d킨'), findsOneWidget);
    // 다른 자리는 묻지 않는다
    expect(link.log.where((l) => l.startsWith('chat')).toSet(), {'chat k1'});
    expect(link.log, isNot(contains('choices k2')));
    // 목록이 가려진 동안은 둘째 줄을 묻지 않는다
    link.log.clear();
    await t.pump(const Duration(seconds: 5));
    expect(link.log, isEmpty);
    await close(t);
  });

  testWidgets('허락 칸에서 허락하면 칸이 바로 사라진다', (t) async {
    await open(t);
    await t.tap(find.text('에이전트 k2'));
    await settle(t);
    expect(words('이 명령을 실행해도 될까요?'), findsOneWidget);
    expect(find.text('npm run build'), findsOneWidget);
    // 허락 · 그 창의 다른 보기 · 거절이 위에서부터, 화면 맨 아래까지 닿는다
    final tops = [
      for (final s in ['허락', '이 명령은 다시 묻지 않기', '거절']) t.getTopLeft(words(s)).dy,
    ];
    expect(tops, orderedEquals([...tops]..sort()));
    expect(
      t.getRect(find.byType(AskPanel)),
      within(distance: 1, from: Rect.fromLTRB(0, t.getTopLeft(find.byType(AskPanel)).dy, 402, 874)),
    );
    await t.tap(words('허락'));
    await t.pump();
    expect(link.log, contains('pick k2 1'));
    // 맥이 상태를 바꾸기 전에도 같은 창을 다시 띄우지 않는다
    await t.pump(const Duration(seconds: 2));
    expect(find.byType(AskPanel), findsNothing);
    link.set('k2', 'working');
    await settle(t);
    expect(find.byType(AskPanel), findsNothing);
    expect(find.bySemanticsLabel('멈추기'), findsOneWidget);
    await close(t);
  });

  testWidgets('맥이 못 받은 답은 칸을 다시 띄우고 까닭을 말한다', (t) async {
    await open(t);
    await t.tap(find.text('에이전트 k2'));
    await settle(t);
    link.refuseAll = const LinkError('화면이 바뀌었어요');
    await t.tap(words('거절'));
    await settle(t);
    expect(link.log, contains('refuse k2'));
    expect(words('거절'), findsOneWidget);
    expect(find.textContaining('바\u200d뀌\u200d었'), findsOneWidget);
    await close(t);
  });

  testWidgets('안 읽음은 연 자리만 봤다고 알린다', (t) async {
    await open(t);
    await t.tap(find.text('에이전트 k1'));
    await settle(t);
    expect(link.log.where((l) => l.startsWith('seen')), isEmpty);
    await t.tap(find.bySemanticsLabel('목록으로'));
    await settle(t);
    await t.tap(find.text('에이전트 k3'));
    await settle(t);
    expect(link.log, contains('seen k3'));
    expect(link.log, isNot(contains('choices k2')));
    await close(t);
  });

  testWidgets('터미널로 보기를 고르면 다음에 여는 자리도 터미널로', (t) async {
    await open(t);
    await t.tap(find.text('에이전트 k1'));
    await settle(t);
    expect(find.byType(TermView), findsNothing);
    await t.tap(find.bySemanticsLabel('터미널로 보기'));
    await settle(t);
    expect(find.byType(TermView), findsOneWidget);
    expect((await SharedPreferences.getInstance()).getString('agent_view'), 'term');
    await t.tap(find.bySemanticsLabel('목록으로'));
    await settle(t);
    await t.tap(find.text('에이전트 k3'));
    await settle(t);
    expect(find.byType(TermView), findsOneWidget);
    await t.tap(find.bySemanticsLabel('대화로 보기'));
    await settle(t);
    expect(find.byType(ChatFeed), findsOneWidget);
    await close(t);
  });

  for (final long in [false, true]) {
    testWidgets('${long ? '긴' : '짧은'} 대화: 내 말은 오른쪽, 답은 왼쪽 말풍선이고 과정 한 줄은 답 아래에서 제자리에 펴진다', (t) async {
      await open(t);
      final at = DateTime.now().subtract(const Duration(minutes: 30)).millisecondsSinceEpoch;
      Map<String, dynamic> tool(String name, String group, String target) => {
        'name': name,
        'group': group,
        'target': target,
        'done': true,
      };
      link.talks['k1'] = [
        if (long)
          for (var i = 0; i < 8; i++) ...[
            {'kind': 'me', 'text': '앞일 $i', 'time': at - 9000000 + i * 1000},
            {'kind': 'ai', 'text': '앞의 답 $i', 'time': at - 9000000 + i * 1000 + 500},
          ],
        {'kind': 'me', 'text': '고쳐줘', 'time': at},
        {'kind': 'ai', 'text': '먼저 볼게요.', 'time': at + 1000},
        {
          'kind': 'tools',
          'time': at + 2000,
          'tools': [tool('Read', 'read', 'a.dart'), tool('Edit', 'write', 'a.dart')],
        },
        {'kind': 'ai', 'text': '고쳤어요.', 'time': at + 120000},
        {'kind': 'me', 'text': '고마워', 'time': at + 180000},
        {'kind': 'ai', 'text': '네.', 'time': at + 181000},
        {'kind': 'me', 'text': '하나 더', 'time': at + 900000},
        {'kind': 'ai', 'text': '좋아요. ' * 20, 'time': at + 901000},
      ];
      await t.tap(find.text('에이전트 k1'));
      await settle(t);
      Finder said(String s) => find.textContaining(s, findRichText: true); // 답은 읽어 주기 글(원래 글)로 찾는다
      final list = t.getRect(find.byType(ListView));
      expect(list.right - t.getRect(box(words('고쳐줘'))).right, closeTo(14, .5));
      expect(t.getRect(box(said('고쳤어요.'))).left, closeTo(14, .5));
      // 맨 아래에 붙어 있다
      expect(list.bottom - t.getRect(box(said('좋아요. 좋아요.'))).bottom, closeTo(16, .5));
      // 짧은 답은 말풍선도 짧고, 긴 답은 화면의 8분의 7까지
      expect(t.getRect(box(said('고쳤어요.'))).width, lessThan(200));
      expect(t.getRect(box(said('좋아요. 좋아요.'))).width, closeTo((402 - 28) * .875, 1));
      // 시각은 처음과 5분이 지난 내 말 위에만
      final now = DateTime.now();
      expect(words(clock(at, now)), findsOneWidget);
      expect(words(clock(at + 180000, now)), findsNothing);
      expect(words(clock(at + 900000, now)), findsOneWidget);

      final line = find.text('도구 2번 · 파일 1개 고침 · 2분');
      double y() => t.getTopLeft(line).dy;
      final was = y();
      expect(was, greaterThan(t.getRect(box(said('고쳤어요.'))).bottom));
      expect(said('먼저 볼게요.'), findsNothing);
      await t.tap(line);
      await t.pump(); // 높이를 재는 그림: 아직 아무것도 움직이지 않는다
      expect(y(), closeTo(was, .5));
      expect(said('먼저 볼게요.'), findsNothing);
      await t.pump();
      expect(y(), closeTo(was, .5));
      expect(t.getTopLeft(said('먼저 볼게요.')).dy, greaterThan(was));
      await settle(t);
      // 짧은 대화는 다시 맨 아래에 붙고 (편 만큼 위로), 긴 대화는 그대로
      expect(y(), long ? closeTo(was, .5) : lessThan(was - 20));
      await t.tap(find.text('읽음 1 · 고침 1'));
      await settle(t);
      expect(find.text('a.dart'), findsNWidgets(2));
      final before = y();
      await t.tap(line);
      await t.pump();
      expect(said('먼저 볼게요.'), findsNothing);
      expect(y(), closeTo(before, .5));
      await settle(t);
      expect(y(), closeTo(was, .5));
      expect(t.takeException(), isNull);
      await close(t);
    });
  }

  test('시각은 오늘 · 어제 · 날짜로', () {
    final now = DateTime(2026, 12, 21, 9, 5);
    int ms(DateTime d) => d.millisecondsSinceEpoch;
    expect(clock(ms(DateTime(2026, 12, 21, 7, 3)), now), '07:03');
    expect(clock(ms(DateTime(2026, 12, 20, 23, 59)), now), '어제 23:59');
    expect(clock(ms(DateTime(2026, 12, 3, 17, 29)), now), '12월 3일 17:29');
  });

  // 글과 알약만 커지고 단추는 그대로라 아래로 치우쳐 보였다 (2026-12-21)
  for (final scale in [1.0, 1.118, 1.235, 1.353, 1.65, 3.1]) {
    testWidgets('글자 크기 $scale배: 입력칸 단추가 알약 한가운데 있고 +와 알약의 높이가 같다', (t) async {
      t.platformDispatcher.textScaleFactorTestValue = scale;
      addTearDown(t.platformDispatcher.clearTextScaleFactorTestValue);
      await open(t);
      await t.tap(find.text('에이전트 k1'));
      await settle(t);
      final pill = t.getRect(box(find.byType(TextField))), round = t.getRect(box(icon(Ic.up)));
      final gaps = [round.top - pill.top, pill.bottom - round.bottom, pill.right - round.right];
      for (final g in gaps) {
        expect(g, closeTo(6, .01), reason: '$gaps');
      }
      expect(round.width, round.height);
      expect(t.getRect(box(icon(Ic.plus))).height, pill.height);
      // 글도 가운데
      final text = t.getRect(find.byType(EditableText));
      expect(text.center.dy, closeTo(pill.center.dy, .6));
      if (scale == 1) expect(pill.height, 50);
      // 여러 줄이면 단추는 마지막 줄 옆에 같은 여백으로
      await t.enterText(find.byType(TextField), '가나다라 마바사 ' * 20);
      await settle(t);
      final tall = t.getRect(box(find.byType(TextField)));
      expect(tall.height, greaterThan(pill.height * 1.5));
      expect(tall.bottom - t.getRect(box(icon(Ic.up))).bottom, closeTo(6, .01));
      expect(t.takeException(), isNull);
      await close(t);
    });
  }

  testWidgets('설정에서 밝게를 고르면 바로 밝아지고 다음에 켜도 밝다', (t) async {
    await open(t);
    Color ground() => Theme.of(t.element(find.byType(Scaffold).last)).scaffoldBackgroundColor;
    await t.tap(find.text('에이전트 k1'));
    await settle(t);
    final dark = ground();
    await t.tap(find.bySemanticsLabel('목록으로'));
    await settle(t);
    await t.tap(find.bySemanticsLabel('설정'));
    await settle(t);
    await t.tap(words('밝게'));
    await settle(t);
    // 연 화면은 그대로 두고 색만 바뀐다
    expect(words('폰 설정 따라'), findsOneWidget);
    expect(ground(), const Color(0xffe2e3e6));
    expect(ground(), isNot(dark));
    expect(Theme.of(t.element(find.byType(Scaffold).last)).brightness, Brightness.light);
    expect((await SharedPreferences.getInstance()).getString('look'), 'light');
    look.value = Look.dark;
    await loadLook();
    expect(look.value, Look.light);
    await settle(t);
    // 목록 · 대화의 글도 다시 그려진다
    await t.tap(find.bySemanticsLabel('목록으로'));
    await settle(t);
    expect(t.widget<Text>(find.text('에이전트 k1')).style!.color, const Color(0xff25272c));
    await t.tap(find.text('에이전트 k1'));
    await settle(t);
    expect((t.widget<Container>(box(words('k1에게 시킨 일'))).decoration! as BoxDecoration).color, const Color(0xfff0dcd3));
    expect(t.widget<Pill>(find.byType(Pill)).fill, isNull);
    await close(t);
  });

  testWidgets('폰 설정 따라는 폰이 바뀔 때 같이 바뀐다', (t) async {
    t.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
    addTearDown(t.platformDispatcher.clearPlatformBrightnessTestValue);
    await open(t);
    pickLook(Look.phone);
    await settle(t);
    expect(C.dark, isTrue);
    t.platformDispatcher.platformBrightnessTestValue = Brightness.light;
    await settle(t);
    expect(C.dark, isFalse);
    expect(t.widget<Text>(find.text('에이전트 k1')).style!.color, const Color(0xff25272c));
    await close(t);
  });

  testWidgets('설정에서 맥을 지우면 한 번 묻고 첫 화면으로', (t) async {
    await open(t);
    await t.tap(find.bySemanticsLabel('설정'));
    await settle(t);
    expect(find.text('같은 Wi-Fi로 연결됨'), findsOneWidget);
    await t.tap(words('이 맥 지우기'));
    await settle(t);
    await t.tap(find.text('그대로 두기'));
    await settle(t);
    expect(link.log, isNot(contains('forget')));
    await t.tap(words('이 맥 지우기'));
    await settle(t);
    await t.tap(find.text('지우기'));
    await settle(t);
    expect(link.log, contains('forget'));
    expect(words('이 맥 지우기'), findsNothing);
    await close(t);
  });

  testWidgets('쓰던 글은 목록에 다녀와도 남고, 보내면 비워진다', (t) async {
    await open(t);
    await t.tap(find.text('에이전트 k3'));
    await settle(t);
    await t.enterText(find.byType(TextField), '커밋해줘');
    await t.tap(find.bySemanticsLabel('목록으로'));
    await settle(t);
    await t.tap(find.text('에이전트 k3'));
    await settle(t);
    expect(find.text('커밋해줘'), findsOneWidget);
    await t.tap(find.bySemanticsLabel('보내기'));
    await settle(t);
    expect(link.log, contains('say k3 커밋해줘'));
    expect(t.widget<TextField>(find.byType(TextField)).controller!.text, isEmpty);
    // 못 보내면 쓴 글이 돌아온다
    link.refuseAll = const LinkError('맥이 답하지 않아요');
    await t.enterText(find.byType(TextField), '푸시도 해줘');
    await t.pump();
    await t.tap(find.bySemanticsLabel('보내기'));
    await settle(t);
    expect(t.widget<TextField>(find.byType(TextField)).controller!.text, '푸시도 해줘');
    await close(t);
  });

  testWidgets('다른 자리가 끝나도 그대로, 보던 자리가 끝나면 목록으로', (t) async {
    await open(t);
    await t.tap(find.text('에이전트 k3'));
    await settle(t);
    link.status.remove('k1');
    link.push();
    await settle(t);
    expect(find.textContaining('k3의 답', findRichText: true), findsOneWidget);
    link.status.remove('k3');
    link.push();
    await settle(t);
    expect(find.text('목록으로'), findsOneWidget);
    expect(find.textContaining('k3의 답', findRichText: true), findsOneWidget);
    await t.tap(find.text('목록으로'));
    await settle(t);
    expect(find.text('에이전트 k3'), findsNothing);
    expect(find.text('에이전트 k2'), findsOneWidget);
    await close(t);
  });

  // 가로로 눕혀 자판을 올리면 200pt도 안 남는다: 머리를 접고 허락 칸과 입력칸이 줄어든다
  for (final (name, size, keys) in [
    ('아이폰 17 Pro 가로', const Size(874, 402), 209.0),
    ('아이폰 SE 가로', const Size(667, 375), 198.0),
    ('아이폰 SE 세로', const Size(375, 667), 260.0),
  ]) {
    testWidgets('$name: 자판을 올려도 물음에 답하는 칸과 긴 글이 화면 안에 있다', (t) async {
      await open(t);
      t.view.physicalSize = size * 3;
      link.question = true;
      final end = size.height - keys;
      for (final id in ['k2', 'k1']) {
        t.view.viewInsets = FakeViewPadding.zero;
        await t.pump();
        await t.tap(find.text('에이전트 $id'));
        await settle(t);
        final input = find.byType(TextField).last;
        await t.showKeyboard(input);
        t.view.viewInsets = FakeViewPadding(bottom: keys * 3);
        await settle(t);
        expect(t.getRect(input).bottom, lessThan(end));
        if (id == 'k2') expect(t.getRect(find.byType(AskPanel)).top, lessThan(end - 100));
        await t.enterText(input, '가나다라 마바사 ' * 60);
        await settle(t);
        expect(t.getRect(input).bottom, lessThan(end));
        expect(find.bySemanticsLabel('목록으로').evaluate().isEmpty, size.width > size.height); // 머리
        t.view.viewInsets = FakeViewPadding.zero;
        await settle(t);
        await t.tap(find.bySemanticsLabel('목록으로'));
        await settle(t);
      }
      expect(t.takeException(), isNull);
      await close(t);
    });
  }

  // 폰이 바쁠 때 iOS가 자판이 움직이는 도중의 여백을 한 장면쯤 엉뚱하게 준다 (2026-12-21 시뮬레이터에서 −8,476)
  group('오래 일하는 대화는', () {
    // 기록 끝에는 지금 돌리는 명령뿐이다
    const running = {
      'kind': 'tools',
      'time': 9000,
      'tools': [
        {'group': 'run', 'name': 'Bash', 'target': 'cargo test', 'done': false},
      ],
    };
    Map<String, dynamic> ai(String text) => {'kind': 'ai', 'text': text, 'time': 5000};
    Iterable<String> asked() => link.log.where((l) => l.startsWith('older'));
    Finder more() => find.text('앞 대화 더 보기');

    Future<void> enter(WidgetTester t, Map<int, (int, List<Map<String, dynamic>>)> past, {LinkError? no}) async {
      await open(t);
      link
        ..talks['k1'] = [running]
        ..past['k1'] = past
        ..noOlder = no
        ..set('k1', 'working');
      await t.pump();
      await t.tap(find.text('에이전트 k1'));
      for (var i = 0; i < 60; i++) {
        await t.pump(const Duration(milliseconds: 50));
      }
    }

    testWidgets('시킨 말이 나오고 화면이 찰 때까지 앞 대화를 저절로 읽는다', (t) async {
      await enter(t, {
        40 * mb: (38 * mb, [ai('하는 중에 한 말')]),
        // 그림만 든 조각은 비어 있다
        38 * mb: (36 * mb, []),
        36 * mb: (
          34 * mb,
          [
            {'kind': 'me', 'text': '한 시간 전에 시킨 일', 'time': 4000},
          ],
        ),
        34 * mb: (
          32 * mb,
          [
            for (var i = 0; i < 12; i++) ...[
              {'kind': 'me', 'text': '예전 일 $i', 'time': 1000},
              ai('예전 답 $i'),
            ],
          ],
        ),
        32 * mb: (30 * mb, [ai('여기까지는 안 읽는다')]),
      });
      expect(asked(), ['older k1 40', 'older k1 38', 'older k1 36', 'older k1 34']);
      expect(words('한 시간 전에 시킨 일'), findsOneWidget);
      expect(find.text('cargo test'), findsOneWidget);
      // 하는 중에 한 말은 과정 안에 접혀 있다
      expect(find.textContaining('하는 중에 한 말', findRichText: true), findsNothing);
    });

    testWidgets('못 읽으면 되풀이하지 않고 단추를 남긴다', (t) async {
      await enter(t, {40 * mb: (38 * mb, [])}, no: LinkError('끊겼어요'));
      expect(asked(), ['older k1 40']);
      expect(more(), findsOneWidget);
    });

    testWidgets('시킨 말이 너무 멀면 64MB에서 멈춘다', (t) async {
      await enter(t, {
        for (var m = 200; m > 100; m -= 2) m * mb: ((m - 2) * mb, [ai('말 $m')]),
      });
      expect(asked().length, 32);
      expect(more(), findsOneWidget);
    });
  });

  testWidgets('자판 여백이 한 장면 엉뚱해도 입력칸은 제자리에 있다', (t) async {
    await open(t);
    const top = 62.0, bar = 34.0;
    void keys(double at) {
      t.view.viewPadding = const FakeViewPadding(top: top * 3, bottom: bar * 3);
      t.view.padding = FakeViewPadding(top: top * 3, bottom: max(0, bar - at) * 3);
      t.view.viewInsets = FakeViewPadding(bottom: at * 3);
    }

    keys(0);
    await t.tap(find.text('에이전트 k1'));
    await settle(t);
    final at = t.getRect(find.byType(TextField));
    keys(-8476);
    await t.pump();
    expect(t.takeException(), isNull);
    expect(t.getRect(find.byType(TextField)), at);
    keys(9000);
    await t.pump();
    expect(t.takeException(), isNull);
    keys(335);
    await settle(t);
    expect(t.getRect(find.byType(TextField)).bottom, lessThan(874 - 335));
    expect(t.takeException(), isNull);
    await close(t);
  });

  testWidgets('등록 화면은 가로로 눕혀도 넘치지 않는다', (t) async {
    t.view.physicalSize = const Size(667, 375) * 3;
    t.view.devicePixelRatio = 3;
    addTearDown(t.view.reset);
    for (final (error, hint) in [(null, null), ('맥을 찾지 못했어요. 같은 Wi-Fi인지 봐 주세요.', null), (null, '허락을 기다려요.')]) {
      await t.pumpWidget(
        MaterialApp(
          theme: skeinTheme(),
          home: PairPage(busy: false, error: error, hint: hint, onText: (_) {}),
        ),
      );
      await t.pump(const Duration(seconds: 1));
      expect(t.takeException(), isNull);
    }
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('표는 칸으로 그리고, 머리 · 굵은 글 · 칸 안의 |와 줄바꿈을 읽는다', (t) async {
    await t.pumpWidget(
      MaterialApp(
        theme: skeinTheme(),
        home: const Scaffold(
          body: Md('앞 글\n\n| 달 | 칸 수 |\n|:--|--:|\n| **12월** | 31 |\n| a\\|b | 첫 줄<br>둘째 줄 |\n| 모자란 줄 |\n\n뒤 글'),
        ),
      ),
    );
    Finder text(String s) => find.text(s, findRichText: true);
    final table = t.widget<Table>(find.byType(Table));
    expect((table.children.length, table.children.first.children.length), (4, 2));
    for (final s in ['31', 'a|b']) {
      expect(text(s), findsOneWidget);
    }
    expect(text('칸 수'), findsOneWidget);
    expect(text('첫 줄\n둘째 줄'), findsOneWidget);
    expect(find.textContaining('--', findRichText: true), findsNothing);
    expect(t.takeException(), isNull);
  });
}
