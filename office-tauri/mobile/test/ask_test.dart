import 'package:flutter_test/flutter_test.dart';
import 'package:skein_mobile/ask.dart';
import 'package:skein_mobile/chat.dart';
import 'package:skein_mobile/link.dart';
import 'package:skein_mobile/theme.dart';

Map<String, dynamic> _choice(int n, String text, [String note = '']) => {
  'n': n,
  'text': text,
  'on': n == 1,
  if (note.isNotEmpty) 'note': note,
};

ChatTool _tool(String name, String group, {String target = '', String cmd = ''}) =>
    ChatTool.fromJson({'name': name, 'group': group, 'target': target, 'cmd': cmd});

Pane _pane(String id, String folder, {bool agent = true}) => Pane.fromJson({
  'id': id,
  'kind': agent ? 'claude' : 'shell',
  'name': id,
  'folder': folder,
  'status': 'idle',
  'agent': agent,
});

void main() {
  // 맥 chat.rs의 finds_the_gist_of_a_command와 같은 것
  test('명령의 알맹이만 남긴다', () {
    expect(gist('npm run build'), 'npm run build');
    expect(gist('cd /r/office-tauri && npx vite build'), 'npx vite build');
    expect(gist('cd ~/a; cd b && ls -la'), 'ls -la');
    expect(gist('\n# 시험\ncd /r/src\ncargo test && echo 끝'), 'cargo test && echo 끝');
    expect(gist('cd /r/src'), 'cd /r/src');
    expect(gist('  '), '');
  });

  test('지금 하는 일은 명령 · 파일 이름 · 대상 한 줄', () {
    expect(doing(_tool('Bash', 'shell', target: '빌드해 본다', cmd: 'cd /r && npm run build')), (
      text: 'npm run build',
      mono: true,
    ));
    expect(doing(_tool('Edit', 'write', target: '/r/lib/chat.dart')), (text: 'chat.dart', mono: true));
    expect(doing(_tool('WebSearch', 'web', target: 'flutter page view')), (text: 'flutter page view', mono: false));
    expect(doing(_tool('TodoWrite', 'other')), isNull);
  });

  // Claude Code 2.1.348 창에서 찍은 보기 글
  test('허락 창의 보기를 짧은 한국어로', () {
    String label(String text, [String note = '']) => choiceLabel(Choice.fromJson(_choice(1, text, note))).$1;
    expect(label('Yes'), '허락');
    expect(label('No'), '거절');
    expect(label('No, and tell Claude what to do differently'), '거절');
    expect(
      label("Yes, and don't ask again for mkdir -p out, and touch out/a.txt commands in /r/room"),
      '이 명령은 다시 묻지 않기',
    );
    expect(label("Yes, and don't ask again for example.com"), '다시 묻지 않기');
    expect(label('Yes, and always allow access to /r/room from this project'), '이 폴더는 늘 허락');
    expect(label('Yes, allow reading from /private/etc during this session'), '이번 대화에서 이 폴더 읽기 허락');
    expect(
      label(
        'Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)',
      ),
      '이번 대화에서 고치기 모두 허락',
    );
    expect(
      label(
        'Yes, and switch to auto mode · auto mode handles these prompts for you',
        '· auto mode handles these prompts for you',
      ),
      '허락하고 자동 모드로',
    );
    // 고르는 창의 보기는 설명을 뺀 이름 그대로
    expect(label('서버에 데이터를 서버에만 저장해요.', '데이터를 서버에만 저장해요.'), '서버에');
    expect(label('Type something else', 'Type something else'), 'Type something else');
  });

  test('맥이 읽은 창: 허락 · 고르는 창 · 예전 맥', () {
    final allow = Asking.fromJson({
      'choices': [_choice(1, 'Yes'), _choice(2, 'No')],
      'asked': {'text': 'npm run build', 'mono': true},
      'free': null,
      'multi': false,
    });
    expect(allow.question, isFalse);
    expect(allow.free, isNull);

    final pick = Asking.fromJson({
      'choices': [_choice(1, '이 맥에만'), _choice(2, '서버에'), _choice(3, 'Type something else')],
      'asked': {'text': '저장 위치를 어디로 할까요?', 'mono': false},
      'free': 3,
      'multi': false,
    });
    expect(pick.question, isTrue);
    expect(pick.free, same(pick.choices.last));
    expect(pick.same(allow), isFalse);
    expect(pick.same(Asking.fromJson({'choices': <dynamic>[]})), isFalse);

    final old = Asking.fromJson({
      'choices': [_choice(1, 'Yes'), _choice(2, 'No')],
      'tool': {'name': 'Bash', 'target': 'npm run build'},
    });
    expect((old.what, old.text, old.mono, old.question), ('Bash', 'npm run build', true, false));
  });

  test('목록은 프로젝트끼리 모으고 터미널은 맨 뒤', () {
    final got = inOrder([
      _pane('k1', 'a'),
      _pane('k2', 'b', agent: false),
      _pane('k3', 'b'),
      _pane('k4', 'a'),
      _pane('k5', 'b'),
    ]);
    expect(got.map((p) => p.id), ['k1', 'k4', 'k3', 'k5', 'k2']);
  });

  test('한글 낱말은 안에서 줄이 바뀌지 않게 잇고, 긴 낱말은 그대로 둔다', () {
    expect(keepWords('링을 넣어줘'), '링\u200d을 넣\u200d어\u200d줘');
    expect(keepWords('ggl IDE 앱'), 'ggl IDE 앱');
    expect(keepWords('가나다라마바', upTo: 5), '가나다라마바');
    // 붙여 쓴 숫자 · 영문도 한 낱말
    expect(keepWords('시즌3가 25일에'), '시\u200d즌\u200d3\u200d가 25\u200d일\u200d에');
    expect(keepWords('v1으로 2.24.0을'), 'v1\u200d으\u200d로 2.24.0\u200d을');
    // 영문이 붙어 길어진 낱말은 한글끼리만
    expect(keepWords('NSURLSessionTask에서'), 'NSURLSessionTask에\u200d서');
  });
}
