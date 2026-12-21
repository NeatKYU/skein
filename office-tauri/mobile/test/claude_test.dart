// 진짜 Claude에게 폰처럼 시켜 보는 시험 (맥에서만): 허락 창을 읽고 허락하기 · 거절하기, 묻는 창에 직접 써서 답하기, 봤다고 알리기.
//   SKEIN_BIN=$PWD/../src-tauri/target/debug/skein SKEIN_CLAUDE_CWD=<Claude가 이미 믿는 시험 폴더> flutter test test/claude_test.dart
// 따로 둔 키퍼에 가장 싼 모델로 띄운다 (짧은 일 세 번). 시험 대화는 ~/.claude/projects 에 그 폴더 이름으로 남는다.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:cryptography/cryptography.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:skein_mobile/ask.dart';
import 'package:skein_mobile/link.dart';

void main() {
  final bin = Platform.environment['SKEIN_BIN'];
  final cwd = Platform.environment['SKEIN_CLAUDE_CWD'];

  test(
    '진짜 Claude의 허락 창 · 묻는 창에 폰에서 답한다',
    () async {
      final tmp = await Directory.systemTemp.createTemp('skein-claude-');
      final bridge = await Process.start(
        bin!,
        ['bridge-test', '${tmp.path}/mobile'],
        environment: {'GGL_KEEP_DIR': '${tmp.path}/keep', 'GGL_KEEP_BIN': bin},
      );
      bridge.stderr.transform(utf8.decoder).listen((e) => stderr.write('[브리지] $e'));
      final w = Stopwatch()..start();
      void say(String s) => stdout.writeln('${(w.elapsedMilliseconds / 1000).toStringAsFixed(1)}초 $s');

      /// 시험 키퍼에 한 줄 부탁
      Future<Map<String, dynamic>> keep(Map<String, dynamic> req) async {
        final s = await Socket.connect(
          InternetAddress('${tmp.path}/keep/keep.sock', type: InternetAddressType.unix),
          0,
        );
        s.write('${jsonEncode(req)}\n');
        final r = await s.cast<List<int>>().transform(utf8.decoder).transform(const LineSplitter()).first;
        s.destroy();
        return jsonDecode(r) as Map<String, dynamic>;
      }

      String? id;
      try {
        final info = jsonDecode(
          await bridge.stdout
              .transform(utf8.decoder)
              .transform(const LineSplitter())
              .first
              .timeout(const Duration(seconds: 20)),
        );
        final (mac, code) = MacInfo.parseQr(info['qr'] as String)!;
        mac.addrs = ['127.0.0.1'];
        mac.relay = '';
        final link = Link(mac: mac, me: await X25519().newKeyPair(), phoneName: '시험 폰');
        expect(await link.start(code: code), isNull);

        final args = ['--model', 'haiku', '--permission-mode', 'default'];
        final slot = (await keep({'op': 'spawn', 'kind': 'claude', 'cwd': cwd, 'args': args}))['id'] as String;
        id = slot;
        String? status() => link.pane(slot)?.status;
        final log = <String>[];
        link.addListener(() {
          if (status() != log.lastOrNull && status() != null) log.add(status()!);
        });

        /// 입력칸이 뜬 뒤에 보낸다. 맥은 Claude가 켜지는 중(빈 화면)이어도 보내는데, 그러면 글만 입력칸에 들어가고 Enter가 묻힌다
        /// (2026-12-21 맥이 바쁠 때 본 것, `prompt.rs`의 `send`)
        Future<void> tell(String text) async {
          for (var i = 0; ; i++) {
            final t = (await keep({'op': 'screen', 'id': slot}))['text'] as String? ?? '';
            if (t.split('\n').any((l) => l.startsWith('❯'))) return await link.say(slot, text);
            if (i > 80) throw StateError('입력칸이 안 떴다');
            await Future<void>.delayed(const Duration(milliseconds: 500));
          }
        }

        /// 허락 창의 보기가 읽힐 때까지
        Future<Asking> window() async {
          await _until(() => status() == 'blocked', '허락 기다림', log);
          for (var i = 0; i < 20; i++) {
            final a = await link.choices(slot);
            if (a.choices.isNotEmpty) return a;
            await Future<void>.delayed(const Duration(milliseconds: 250));
          }
          throw StateError('보기를 못 읽었다');
        }

        final yes = File('$cwd/phone-yes.txt'), no = File('$cwd/phone-no.txt');
        for (final f in [yes, no]) {
          if (f.existsSync()) f.deleteSync();
        }

        // 1. 명령을 허락한다
        await tell('Bash 도구로 이 명령을 그대로 실행하고 "끝" 한 마디만 답해: touch phone-yes.txt');
        say('시켰다');
        var ask = await window();
        say('허락 창: ${ask.text} / ${ask.choices.map((c) => c.text).join(' | ')}');
        expect((ask.text, ask.mono, ask.question), ('touch phone-yes.txt', true, false));
        await link.readLines();
        expect(link.line(link.pane(slot)!)?.text, contains('phone-yes.txt'));
        await link.pick(slot, ask.choices.firstWhere((c) => choiceLabel(c).$2 == 'yes'));
        // 2. 끝나면 안 읽음, 봤다고 알리면 쉼
        await _until(() => status() == 'done', '안 읽음', log);
        expect(yes.existsSync(), isTrue);
        say('허락한 명령이 돌았고 안 읽음이 됐다');
        await link.seen(slot);
        await _until(() => status() == 'idle', '쉼', log);
        say('봤다고 알리니 쉼');

        // 3. 묻는 창에 직접 써서 답한다
        await tell('AskUserQuestion 도구로 물어봐. 질문은 "무슨 색으로 할까요?", 보기는 빨강과 파랑 둘. 답을 받으면 그 색 이름만 한 마디로 말해.');
        ask = await window();
        say('묻는 창: ${ask.text} / ${ask.choices.map((c) => c.name).join(' | ')}');
        expect((ask.question, ask.multi), (true, false));
        expect(ask.text, contains('무슨 색'));
        expect(ask.free, isNotNull);
        await link.pick(slot, ask.free!, say: '보라색으로\n해줘');
        await _until(() => status() == 'done', '안 읽음', log);
        final talk = await link.chat(slot, have: 0, epoch: 0);
        expect(talk.items.last.text, contains('보라'));
        say('직접 쓴 답이 갔다: ${talk.items.last.text}');

        // 4. 거절하면 돌지 않고 멈춘다
        await tell('Bash 도구로 이 명령을 그대로 실행해: touch phone-no.txt');
        ask = await window();
        await link.refuse(slot);
        await _until(() => status() == 'idle' || status() == 'done', '멈춤', log);
        expect(no.existsSync(), isFalse);
        say('거절하니 멈췄다 (상태 차례: ${log.join(' → ')})');
        link.dispose();
      } finally {
        if (id != null) await keep({'op': 'kill', 'id': id});
        await bridge.stdin.close();
        await bridge.exitCode.timeout(
          const Duration(seconds: 10),
          onTimeout: () {
            bridge.kill();
            return -1;
          },
        );
        await tmp.delete(recursive: true).catchError((_) => tmp);
      }
    },
    skip: bin == null || cwd == null ? 'SKEIN_BIN과 SKEIN_CLAUDE_CWD(Claude가 믿는 시험 폴더)를 주면 돈다' : null,
    timeout: const Timeout(Duration(minutes: 3)),
  );
}

Future<void> _until(bool Function() ok, String what, List<String> log) async {
  final end = DateTime.now().add(const Duration(seconds: 50));
  while (!ok()) {
    if (DateTime.now().isAfter(end)) throw TimeoutException('$what: ${log.join(' → ')}');
    await Future<void>.delayed(const Duration(milliseconds: 40));
  }
}
