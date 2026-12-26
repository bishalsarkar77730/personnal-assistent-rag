import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';

import '../core/fingers.dart';
import '../core/frames.dart';
import '../core/json.dart';
import '../core/picture.dart';
import '../core/typing.dart';

enum RemoteStage { resting, opening, live, away }

const _between = Duration(milliseconds: 16);
const _ownHand = Duration(milliseconds: 400);

class RemoteScreen extends ChangeNotifier {
  RemoteScreen({required this.send});

  final bool Function(Json message) send;

  RemoteStage stage = RemoteStage.resting;
  ScreenAway? why;
  int monitor = 0;
  int monitors = 1;
  ui.Size size = ui.Size.zero;
  ui.Image? image;
  ui.Offset? pointer;
  final painted = ValueNotifier<int>(0);
  final modifiers = <String>{};

  bool _wanted = false;
  bool _paused = false;
  bool _disposed = false;
  int _turn = 0;
  Future<void> _drawing = Future.value();
  DateTime _moved = DateTime.fromMillisecondsSinceEpoch(0);
  ui.Offset? _place;
  ui.Offset _scroll = ui.Offset.zero;
  Timer? _rhythm;
  final _held = <Finger>{};

  bool get wanted => _wanted;
  bool get live => stage == RemoteStage.live;

  void open([int? next]) {
    _wanted = true;
    _paused = false;
    monitor = next ?? monitor;
    why = null;
    _begin();
    send(Outgoing.screenOpen(monitor));
  }

  void close() {
    if (!_wanted) return;
    _letGo();
    _wanted = false;
    _forget();
    stage = RemoteStage.resting;
    send(Outgoing.screenClose);
    _tell();
  }

  void pause() {
    if (!_wanted || _paused) return;
    _letGo();
    _paused = true;
    send(Outgoing.screenClose);
    if (why != ScreenAway.stopped) _begin();
  }

  void resume() {
    if (!_wanted || !_paused) return;
    _paused = false;
    if (why != ScreenAway.stopped) open();
  }

  void awake() => _paused = false;

  void connected() {
    if (_wanted && !_paused && why != ScreenAway.stopped) open();
  }

  void lost() {
    if (_wanted && why != ScreenAway.stopped) _begin();
  }

  void allowed(bool? now) {
    if (now == true && _wanted && !_paused && why == ScreenAway.notAllowed) open();
  }

  void _begin() {
    _forget();
    stage = RemoteStage.opening;
    _tell();
  }

  void _forget() {
    _turn++;
    _rhythm?.cancel();
    _rhythm = null;
    _place = null;
    _scroll = ui.Offset.zero;
    _held.clear();
    modifiers.clear();
    image?.dispose();
    image = null;
    pointer = null;
    painted.value++;
  }

  void shown(ScreenOn on) {
    if (!_wanted) return;
    _forget();
    size = ui.Size(on.width.toDouble(), on.height.toDouble());
    monitor = on.monitor;
    monitors = on.monitors;
    why = null;
    stage = RemoteStage.live;
    _tell();
  }

  void hidden(ScreenAway reason) {
    if (!_wanted) return;
    _forget();
    why = reason;
    stage = RemoteStage.away;
    _tell();
  }

  void picture(Uint8List bytes) {
    final picture = Picture.read(bytes);
    if (picture == null) return;
    final turn = _turn;
    _drawing = _drawing.then((_) => _draw(picture, turn)).catchError((Object _) {});
  }

  @visibleForTesting
  Future<void> get settled => _drawing;

  Future<void> _draw(Picture picture, int turn) async {
    bool current() => !_disposed && turn == _turn && live;
    if (!current()) return;
    final pieces = <(ui.Offset, ui.Image)>[];
    try {
      await Future.wait([
        for (final piece in picture.pieces)
          () async {
            final codec = await ui.instantiateImageCodec(piece.jpeg);
            pieces.add((piece.at.topLeft, (await codec.getNextFrame()).image));
            codec.dispose();
          }(),
      ]);
      if (!current()) return;
      if (pieces.isNotEmpty) await _compose(picture, pieces, current);
      if (!current()) return;
      final cursor = picture.cursor;
      if (cursor != null && DateTime.now().difference(_moved) > _ownHand) pointer = cursor;
      painted.value++;
    } finally {
      for (final (_, piece) in pieces) {
        piece.dispose();
      }
      if (turn == _turn) send(Outgoing.screenSeen(picture.number));
    }
  }

  Future<void> _compose(Picture picture, List<(ui.Offset, ui.Image)> pieces, bool Function() current) async {
    final recorder = ui.PictureRecorder();
    final canvas = ui.Canvas(recorder);
    final paint = ui.Paint()..blendMode = ui.BlendMode.src;
    final before = image;
    if (before != null) canvas.drawImage(before, ui.Offset.zero, paint);
    for (final (at, piece) in pieces) {
      canvas.drawImage(piece, at, paint);
    }
    final drawn = recorder.endRecording();
    final next = await drawn.toImage(picture.width, picture.height);
    drawn.dispose();
    if (!current()) return next.dispose();
    before?.dispose();
    image = next;
  }

  void point(ui.Offset at) {
    if (!live) return;
    pointer = at;
    _moved = DateTime.now();
    _place = at;
    painted.value++;
    _soon();
  }

  void scroll(ui.Offset by) {
    if (!live) return;
    _scroll += by;
    _soon();
  }

  void _soon() {
    if (_rhythm != null) return;
    _flush();
    _rhythm = Timer(_between, () {
      _rhythm = null;
      if (_place != null || _scroll.dx.abs() >= 1 || _scroll.dy.abs() >= 1) _soon();
    });
  }

  void _flush() {
    final place = _place;
    if (place != null && !size.isEmpty) {
      _place = null;
      int share(double at, double size) => size <= 1 ? 0 : (at / (size - 1) * 65535).round().clamp(0, 65535);
      send(Outgoing.handMove(share(place.dx, size.width), share(place.dy, size.height)));
    }
    final x = _scroll.dx.truncate().clamp(-2400, 2400);
    final y = _scroll.dy.truncate().clamp(-2400, 2400);
    if (x != 0 || y != 0) {
      _scroll -= ui.Offset(x.toDouble(), y.toDouble());
      send(Outgoing.handWheel(x, y));
    }
  }

  void press(Finger finger) {
    if (!live || !_held.add(finger)) return;
    _flush();
    _moved = DateTime.now();
    send(Outgoing.handPress(finger, down: true));
  }

  void release(Finger finger) {
    if (!_held.remove(finger)) return;
    _flush();
    send(Outgoing.handPress(finger, down: false));
  }

  void _letGo() {
    for (final finger in [..._held]) {
      release(finger);
    }
  }

  void arm(String modifier) {
    if (!modifiers.remove(modifier)) modifiers.add(modifier);
    _tell();
  }

  void key(String name) {
    if (!live) return;
    send(Outgoing.handKeys([...modifiers, name].join('+')));
    if (modifiers.isEmpty) return;
    modifiers.clear();
    _tell();
  }

  void typed(Typed typed) {
    if (!live) return;
    for (var i = 0; i < typed.erased; i++) {
      send(Outgoing.handKeys('backspace'));
    }
    var text = typed.added;
    if (text.isEmpty) return;
    if (modifiers.isNotEmpty) {
      final first = String.fromCharCode(text.runes.first);
      key(keyFor(first));
      text = text.substring(first.length);
    }
    for (final (at, line) in text.split('\n').indexed) {
      if (at > 0) send(Outgoing.handKeys('enter'));
      final runes = line.runes.toList();
      for (var from = 0; from < runes.length; from += 500) {
        send(Outgoing.handText(String.fromCharCodes(runes.skip(from).take(500))));
      }
    }
  }

  void _tell() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _forget();
    painted.dispose();
    super.dispose();
  }
}
