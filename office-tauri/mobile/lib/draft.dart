// 자리마다 쓰던 글과 보낼 사진. 앱이 켜져 있는 동안 남는다: 목록이나 다른 자리에 다녀와도 그대로 있다.
// 사진은 고르면 바로 맥에 올린다 (맥은 한 번에 하나씩 받아서 차례로).
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:image_picker/image_picker.dart';

import 'icons.dart';
import 'link.dart';
import 'theme.dart';

/// 한 번에 보낼 수 있는 사진
const maxPhotos = 4;

/// 보낼 사진 하나: 맥에 올리는 중 · 올림(맥에 둔 경로) · 못 올림
class Photo {
  Photo(this.name);
  final String name;
  Uint8List? bytes;
  double progress = 0;
  String? path, error;
}

class Draft extends ChangeNotifier {
  static final _all = Expando<Map<String, Draft>>();

  static Draft of(Link link, String id) => (_all[link] ??= {})[id] ??= Draft();

  /// 끝난 자리의 것은 버린다 (번호를 새 자리가 다시 쓸 수 있다)
  static void prune(Link link) => _all[link]?.removeWhere((id, _) => link.pane(id) == null);

  final text = TextEditingController();
  final photos = <Photo>[];
  Future<void> _uploads = Future.value();

  /// 아직 올리는 사진이 있다
  bool get busy => photos.any((p) => p.path == null && p.error == null);

  bool get empty => text.text.trim().isEmpty && !photos.any((p) => p.path != null);

  void remove(Photo p) {
    photos.remove(p);
    notifyListeners();
  }

  /// 보내려고 비운다. 못 보내면 `putBack`으로 되돌린다
  (String, List<Photo>) take() {
    final out = (text.text, List.of(photos));
    text.clear();
    photos.clear();
    notifyListeners();
    return out;
  }

  void putBack((String, List<Photo>) out) {
    text.text = text.text.isEmpty ? out.$1 : '${out.$1}\n${text.text}';
    photos.insertAll(0, out.$2);
    notifyListeners();
  }

  void add(Link link, XFile x) {
    final p = Photo(x.name);
    photos.add(p);
    notifyListeners();
    _uploads = _uploads.then((_) => _upload(link, p, x));
  }

  Future<void> _upload(Link link, Photo p, XFile x) async {
    if (!photos.contains(p)) return;
    try {
      p.bytes = await x.readAsBytes();
      notifyListeners();
      p.path = await link.put(
        x.name,
        p.bytes!,
        progress: (d) {
          p.progress = d;
          notifyListeners();
        },
      );
    } on LinkError catch (e) {
      p.error = e.message;
    } catch (_) {
      p.error = '사진을 읽지 못했어요';
    }
    notifyListeners();
  }
}

/// 입력칸 위의 사진 하나
class PhotoChip extends StatelessWidget {
  const PhotoChip({super.key, required this.photo, required this.onRemove});
  final Photo photo;
  final VoidCallback onRemove;

  @override
  Widget build(BuildContext context) {
    final b = photo.bytes;
    return Semantics(
      label: photo.error ?? '보낼 사진',
      child: SizedBox.square(
        dimension: 64,
        child: Stack(
          fit: StackFit.expand,
          children: [
            Container(
              decoration: BoxDecoration(
                color: C.surface,
                borderRadius: BorderRadius.circular(16),
                border: photo.error == null ? null : Border.all(color: C.ask, width: 1.5),
              ),
              clipBehavior: Clip.antiAlias,
              child: b == null ? null : Image.memory(b, fit: BoxFit.cover, cacheWidth: 192, gaplessPlayback: true),
            ),
            if (photo.error != null)
              Center(child: SkIcon(Ic.warn, size: 24, color: C.ask))
            else if (photo.path == null)
              Center(
                child: SizedBox.square(
                  dimension: 24,
                  child: CircularProgressIndicator(
                    value: photo.progress > 0 ? photo.progress : null,
                    strokeWidth: 2.6,
                    strokeCap: StrokeCap.round,
                    color: Colors.white,
                    backgroundColor: Colors.black38,
                  ),
                ),
              ),
            // 누르는 칸은 사진의 오른쪽 위 4분의 1 (작은 동그라미만 누르게 하면 자꾸 빗나간다)
            Positioned(
              right: 0,
              top: 0,
              child: Press(
                onTap: onRemove,
                label: '사진 빼기',
                child: Container(
                  width: 38,
                  height: 38,
                  alignment: Alignment.topRight,
                  padding: const EdgeInsets.all(5),
                  child: Container(
                    width: 22,
                    height: 22,
                    alignment: Alignment.center,
                    decoration: const BoxDecoration(color: Color(0xb3141517), shape: BoxShape.circle),
                    child: const SkIcon(Ic.close, size: 14, stroke: 2.4, color: Colors.white),
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
