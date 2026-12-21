// 아이콘: 맥 Skein(icons.tsx)과 같은 선 그림 (24칸 그림판, 둥근 끝). 2026-12-21 폰 앱 새 모양에서 Material 아이콘 대신 쓴다
import 'dart:math';

import 'package:flutter/widgets.dart';

enum Ic { left, right, down, up, plus, close, check, stop, gear, term, chat, warn, box, boxed }

class SkIcon extends StatelessWidget {
  const SkIcon(this.ic, {super.key, required this.color, this.size = 22, this.stroke = 1.8});
  final Ic ic;
  final Color color;
  final double size;

  /// 선 굵기 (24칸 그림판에서)
  final double stroke;

  @override
  Widget build(BuildContext context) => CustomPaint(size: Size.square(size), painter: _IcPainter(ic, color, stroke));
}

class _IcPainter extends CustomPainter {
  const _IcPainter(this.ic, this.color, this.stroke);
  final Ic ic;
  final Color color;
  final double stroke;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 24);
    final line = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = stroke
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final fill = Paint()..color = color;
    // 점들을 잇는 꺾은선
    void path(List<double> p) {
      final d = Path()..moveTo(p[0], p[1]);
      for (var i = 2; i < p.length; i += 2) {
        d.lineTo(p[i], p[i + 1]);
      }
      canvas.drawPath(d, line);
    }

    RRect box(double x, double y, double w, double h, double r) =>
        RRect.fromRectAndRadius(Rect.fromLTWH(x, y, w, h), Radius.circular(r));

    switch (ic) {
      case Ic.left:
        path(const [15, 6, 9, 12, 15, 18]);
      case Ic.right:
        path(const [9, 6, 15, 12, 9, 18]);
      case Ic.down:
        path(const [6, 9, 12, 15, 18, 9]);
      case Ic.up:
        path(const [12, 19, 12, 5]);
        path(const [6, 11, 12, 5, 18, 11]);
      case Ic.plus:
        path(const [12, 5.5, 12, 18.5]);
        path(const [5.5, 12, 18.5, 12]);
      case Ic.close:
        path(const [6.5, 6.5, 17.5, 17.5]);
        path(const [17.5, 6.5, 6.5, 17.5]);
      case Ic.check:
        path(const [5, 12, 10, 17, 19, 7]);
      case Ic.stop:
        canvas.drawRRect(box(6.5, 6.5, 11, 11, 2.2), fill);
      // 톱니 하나와 옆 골을 그려 여섯 번 돌린다
      case Ic.gear:
        const r = Radius.circular(2);
        final tooth = Path()
          ..moveTo(12.22, 2)
          ..relativeLineTo(-.44, 0)
          ..relativeArcToPoint(const Offset(-2, 2), radius: r, clockwise: false)
          ..relativeLineTo(0, .18)
          ..relativeArcToPoint(const Offset(-1, 1.73), radius: r)
          ..relativeLineTo(-.43, .25)
          ..relativeArcToPoint(const Offset(-2, 0), radius: r)
          ..relativeLineTo(-.15, -.08)
          ..relativeArcToPoint(const Offset(-2.73, .73), radius: r, clockwise: false);
        for (var i = 0; i < 6; i++) {
          canvas
            ..drawPath(tooth, line)
            ..translate(12, 12)
            ..rotate(pi / 3)
            ..translate(-12, -12);
        }
        canvas.drawCircle(const Offset(12, 12), 3, line);
      case Ic.term:
        canvas.drawRRect(box(3, 4, 18, 16, 3), line);
        path(const [7, 9, 10, 12, 7, 15]);
        path(const [13, 15, 17, 15]);
      case Ic.chat:
        final d = Path()
          ..moveTo(7, 4.5)
          ..lineTo(17, 4.5)
          ..arcToPoint(const Offset(20.5, 8), radius: const Radius.circular(3.5))
          ..lineTo(20.5, 13)
          ..arcToPoint(const Offset(17, 16.5), radius: const Radius.circular(3.5))
          ..lineTo(11, 16.5)
          ..lineTo(7, 20)
          ..lineTo(7, 16.5)
          ..arcToPoint(const Offset(3.5, 13), radius: const Radius.circular(3.5))
          ..lineTo(3.5, 8)
          ..arcToPoint(const Offset(7, 4.5), radius: const Radius.circular(3.5))
          ..close();
        canvas.drawPath(d, line);
      // 할 일 목록의 빈 칸 · 한 칸
      case Ic.box:
        canvas.drawRRect(box(4, 4, 16, 16, 4), line);
      case Ic.boxed:
        canvas.drawRRect(box(4, 4, 16, 16, 4), line);
        path(const [8.2, 12.4, 11, 15, 15.8, 9.4]);
      case Ic.warn:
        canvas.drawCircle(const Offset(12, 12), 9, line);
        path(const [12, 7.5, 12, 12.5]);
        canvas.drawCircle(const Offset(12, 16.2), 1.1, fill);
    }
  }

  @override
  bool shouldRepaint(_IcPainter o) => o.ic != ic || o.color != color || o.stroke != stroke;
}
