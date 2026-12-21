// 입력칸 (2026-12-21 새 모양, 시안 2): 왼쪽 동그란 +(사진) · 알약 · 알약 안 오른쪽 끝의 보내기 · 멈추기.
// 단추는 아이폰의 글자 크기 설정을 따라 글과 같이 커진다: 글과 알약만 커지고 단추는 그대로일 때는 아래로 치우쳐 보였다.
import 'dart:math';

import 'package:flutter/material.dart';

import 'icons.dart';
import 'theme.dart';

const _size = 16.0, _line = 1.4;

/// 여기까지만 커진다 (더 크면 알약에 글 쓸 자리가 안 남는다)
const _most = 1.65;

/// 한 줄일 때의 높이 = 단추의 높이
double _tall(BuildContext context) =>
    max(50, (MediaQuery.textScalerOf(context).scale(_size) * _line + 26).ceilToDouble());

/// 알약 입력칸 (`maxLines`줄까지 자란다). 끝 단추는 늘 마지막 줄 옆에 있고, 위 · 아래 · 오른쪽 여백이 같다
class Pill extends StatelessWidget {
  const Pill({
    super.key,
    required this.text,
    required this.focus,
    required this.hint,
    required this.onSubmit,
    required this.end,
    this.maxLines = 5,
    this.fill,
  });
  final TextEditingController text;
  final FocusNode focus;
  final String hint;
  final VoidCallback onSubmit;
  final Widget end;
  final int maxLines;

  /// 알약의 바탕 (처음은 `C.surface`)
  final Color? fill;

  @override
  Widget build(BuildContext context) => MediaQuery.withClampedTextScaling(
    maxScaleFactor: _most,
    child: Builder(
      builder: (context) {
        final tall = _tall(context), inner = tall - 2; // 위아래 테두리 1씩
        // 엔진이 한 줄의 높이를 반올림해서 그린다: 여백은 넉넉한 쪽으로 재고 남는 것은 가운데에 맞춘다
        final gap = (inner - (MediaQuery.textScalerOf(context).scale(_size) * _line).ceil()) / 2;
        return Container(
          constraints: BoxConstraints(minHeight: tall),
          decoration: BoxDecoration(
            color: fill ?? C.surface,
            borderRadius: BorderRadius.circular(tall / 2),
            border: Border.all(color: C.line),
          ),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              Expanded(
                child: ConstrainedBox(
                  constraints: BoxConstraints(minHeight: inner),
                  child: Align(
                    heightFactor: 1,
                    child: TextField(
                      controller: text,
                      focusNode: focus,
                      minLines: 1,
                      maxLines: maxLines,
                      textInputAction: TextInputAction.send,
                      onSubmitted: (_) => onSubmit(),
                      cursorColor: C.brand,
                      style: type(_size, height: _line),
                      decoration: InputDecoration(
                        isCollapsed: true,
                        filled: false,
                        border: InputBorder.none,
                        enabledBorder: InputBorder.none,
                        focusedBorder: InputBorder.none,
                        contentPadding: EdgeInsets.fromLTRB(18, gap, 4, gap),
                        hintText: hint,
                        hintStyle: type(_size, color: C.muted, height: _line),
                        hintMaxLines: 1,
                      ),
                    ),
                  ),
                ),
              ),
              end,
            ],
          ),
        );
      },
    ),
  );
}

/// 알약 끝의 동그란 단추 (알약 안에 6씩 띄워 꽉 차게, 누르는 칸은 알약 높이 그대로)
class EndButton extends StatelessWidget {
  const EndButton(
    this.icon, {
    super.key,
    required this.label,
    required this.on,
    required this.onTap,
    this.busy = false,
    this.quiet = false,
  });
  final Ic icon;
  final String label;
  final bool on, busy;

  /// 멈추기: 브랜드 색 대신 회색
  final bool quiet;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final cell = _tall(context) - 2, round = cell - 10;
    return Press(
      onTap: on ? onTap : null,
      label: label,
      child: SizedBox.square(
        dimension: cell,
        child: Center(
          child: Container(
            width: round,
            height: round,
            alignment: Alignment.center,
            decoration: BoxDecoration(color: quiet ? C.line2 : (on ? C.brand : C.line), shape: BoxShape.circle),
            child: busy
                ? Spin(size: round * .5, color: C.text2)
                : SkIcon(icon, size: round * .56, stroke: 2.2, color: quiet ? C.text : (on ? C.onBrand : C.muted)),
          ),
        ),
      ),
    );
  }
}

/// 알약 왼쪽의 동그란 단추 (알약 한 줄과 같은 크기)
class SideButton extends StatelessWidget {
  const SideButton(this.icon, {super.key, required this.label, required this.onTap});
  final Ic icon;
  final String label;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => MediaQuery.withClampedTextScaling(
    maxScaleFactor: _most,
    child: Builder(
      builder: (context) {
        final tall = _tall(context);
        return Press(
          onTap: onTap,
          label: label,
          child: Container(
            width: tall,
            height: tall,
            alignment: Alignment.center,
            decoration: BoxDecoration(color: C.surface, shape: BoxShape.circle),
            child: SkIcon(icon, size: tall * .46, color: onTap == null ? C.muted : C.text2),
          ),
        );
      },
    ),
  );
}
