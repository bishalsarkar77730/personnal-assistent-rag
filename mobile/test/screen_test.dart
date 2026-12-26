import 'dart:async';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/material.dart' show Color, Offset, Rect, Size;
import 'package:flutter_test/flutter_test.dart';
import 'package:nova/core/fingers.dart';
import 'package:nova/core/frames.dart';
import 'package:nova/core/json.dart';
import 'package:nova/core/picture.dart';
import 'package:nova/core/typing.dart';
import 'package:nova/core/view.dart';
import 'package:nova/state/remote.dart';

const red = Color(0xFFFF0000);
const blue = Color(0xFF0000FF);

Uint8List pictureBytes({
  int version = 1,
  bool cursorVisible = true,
  int number = 7,
  int width = 8,
  int height = 4,
  (int, int) cursor = (0, 0),
  List<(int, int, int, int, List<int>)> pieces = const [],
  int? claimed,
}) {
  final out = BytesBuilder();
  void short(int value) => out.add([value >> 8 & 0xff, value & 0xff]);
  void long(int value) {
    short(value >> 16 & 0xffff);
    short(value & 0xffff);
  }

  out.add([version, cursorVisible ? 1 : 0]);
  long(number);
  [width, height, cursor.$1, cursor.$2, pieces.length].forEach(short);
  for (final (x, y, w, h, data) in pieces) {
    [x, y, w, h].forEach(short);
    long(claimed ?? data.length);
    out.add(data);
  }
  return out.toBytes();
}

Future<Uint8List> filled(int width, int height, Color color) async {
  final recorder = ui.PictureRecorder();
  ui.Canvas(recorder).drawRect(Rect.fromLTWH(0, 0, width.toDouble(), height.toDouble()), ui.Paint()..color = color);
  final drawn = recorder.endRecording();
  final image = await drawn.toImage(width, height);
  final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
  image.dispose();
  drawn.dispose();
  return Uint8List.sublistView(bytes!);
}

Future<Color> colorAt(ui.Image image, int x, int y) async {
  final bytes = (await image.toByteData())!;
  final at = (y * image.width + x) * 4;
  return Color.fromARGB(bytes.getUint8(at + 3), bytes.getUint8(at), bytes.getUint8(at + 1), bytes.getUint8(at + 2));
}

Matcher near(Offset point) => within<Offset>(distance: 0.001, from: point);

class Recorded implements Pointing {
  final did = <Object>[];

  @override
  void nudge(Offset by, Duration took) => did.add(('nudge', by, took.inMilliseconds));
  @override
  void place(Offset at) => did.add(('place', at));
  @override
  void press(Finger finger) => did.add(('press', finger));
  @override
  void release(Finger finger) => did.add(('release', finger));
  @override
  void scroll(Offset by) => did.add(('scroll', by));
  @override
  void pinch(Offset from, Offset to, double factor) => did.add(('pinch', from, to, factor));
  @override
  void felt() => did.add('felt');
}

Duration ms(int value) => Duration(milliseconds: value);

const leftClick = [('press', Finger.left), ('release', Finger.left)];
const rightClick = [('press', Finger.right), ('release', Finger.right)];

void main() {
  group('a picture', () {
    test('is read with its pieces and a cursor outside the screen', () {
      final picture = Picture.read(
        pictureBytes(
          number: 0x01020304,
          width: 1920,
          height: 1080,
          cursor: (-5, -300),
          pieces: [
            (0, 16, 320, 200, [1, 2, 3]),
            (1600, 880, 40, 24, const []),
          ],
        ),
      )!;
      expect(picture.number, 0x01020304);
      expect((picture.width, picture.height), (1920, 1080));
      expect(picture.cursor, const Offset(-5, -300));
      expect(picture.pieces.map((piece) => piece.at), const [Rect.fromLTWH(0, 16, 320, 200), Rect.fromLTWH(1600, 880, 40, 24)]);
      expect(picture.pieces.map((piece) => piece.jpeg), [
        [1, 2, 3],
        isEmpty,
      ]);
    });

    test('without a visible cursor or any piece is still a picture', () {
      final picture = Picture.read(pictureBytes(cursorVisible: false, cursor: (3, 4)))!;
      expect(picture.cursor, isNull);
      expect(picture.pieces, isEmpty);
    });

    test('is refused when it is cut short, of another version, or claims too much', () {
      const piece = (0, 0, 8, 4, [1, 2, 3, 4]);
      final whole = pictureBytes(pieces: [piece, piece]);
      expect(Picture.read(whole), isNotNull);
      for (var length = 0; length < whole.length; length++) {
        expect(Picture.read(Uint8List.sublistView(whole, 0, length)), isNull, reason: '$length bytes');
      }
      expect(Picture.read(pictureBytes(version: 2, pieces: [piece])), isNull);
      expect(Picture.read(pictureBytes(pieces: [piece], claimed: 0xffffffff)), isNull);
      expect(Picture.read(pictureBytes(pieces: [piece], claimed: 5)), isNull);
    });
  });

  test('typing is told apart as erased and added characters', () {
    void check(String before, String after, int erased, String added) {
      final typed = typedBetween(before, after);
      expect((typed.erased, typed.added), (erased, added), reason: '"$before" to "$after"');
    }

    check(typingRoom, '${typingRoom}a', 0, 'a');
    check('${typingRoom}hello', '${typingRoom}hello world', 0, ' world');
    check('${typingRoom}hello', '${typingRoom}hello', 0, '');
    check('${typingRoom}hello', '${typingRoom}hel', 2, '');
    check(typingRoom, typingRoom.substring(1), 1, '');
    check('${typingRoom}ab', typingRoom.substring(3), 5, '');
    check('${typingRoom}ab', '', typingRoom.length + 2, '');
    check('${typingRoom}I saw teh', '${typingRoom}I saw the ', 2, 'he ');
    check('${typingRoom}helo', '${typingRoom}Hello', 4, 'Hello');
    check('ab', '${typingRoom}ab', 2, 'ab');
    check('$typingRoomनमस्', '$typingRoomनमस्ते', 0, 'ते');
    check('$typingRoomनमस्ते', '$typingRoomनमस्त', 1, '');
    check(typingRoom, '$typingRoom😀', 0, '😀');
    check('${typingRoom}ok😀', '${typingRoom}ok', 1, '');
    check('$typingRoom😀', '$typingRoom😁', 1, '😁');
  });

  group('the view of the screen', () {
    const screen = Size(1920, 1080);
    const wide = Size(960, 540);
    const tall = Size(400, 800);
    ScreenView viewIn(Size pane) => ScreenView()..resize(screen, pane);

    void expectFits(ScreenView view) {
      expect(view.zoom, 1);
      final first = view.toPane(Offset.zero);
      final last = view.toPane(Offset(view.screen.width, view.screen.height));
      expect(first.dx, greaterThanOrEqualTo(-0.001));
      expect(first.dy, greaterThanOrEqualTo(-0.001));
      expect(first + last, near(Offset(view.pane.width, view.pane.height)));
    }

    test('shows the whole screen in the middle at first', () {
      final view = viewIn(tall);
      expectFits(view);
      expect(view.toPane(Offset.zero), near(const Offset(0, 287.5)));
      expectFits(viewIn(wide));
      expectFits(viewIn(const Size(1200, 300)));
    });

    test('goes from screen to pane and back', () {
      final view = viewIn(wide)..pinch(const Offset(200, 100), const Offset(260, 90), 2.7);
      for (final point in const [Offset.zero, Offset(33, 71), Offset(1919, 1079), Offset(-50, 4000)]) {
        expect(view.toScreen(view.toPane(point)), near(point));
        expect(view.toPane(view.toScreen(point)), near(point));
      }
      expect(view.inside(const Offset(-50, 4000)), const Offset(0, 1079));
      expect(view.inside(const Offset(4000, -1)), const Offset(1919, 0));
    });

    test('a pinch keeps what is held under the fingers', () {
      final view = viewIn(wide);
      final (from, to) = (const Offset(300, 200), const Offset(320, 210));
      final held = view.toScreen(from);
      view.pinch(from, to, 2);
      expect(view.zoom, 2);
      expect(view.toPane(held), near(to));
      final next = view.toScreen(to);
      view.pinch(to, from, 1.5);
      expect(view.zoom, 3);
      expect(view.toPane(next), near(from));
    });

    test('a pinch stops at the whole screen, at the closest look, and at the edges', () {
      final view = viewIn(wide)..pinch(const Offset(480, 270), const Offset(480, 270), 100);
      expect(view.zoom, ScreenView.closest);
      view.pinch(Offset.zero, const Offset(90000, 90000), 1);
      expect(view.toScreen(Offset.zero), near(Offset.zero));
      view.pinch(Offset.zero, const Offset(-90000, -90000), 1);
      expect(view.toScreen(const Offset(960, 540)), near(const Offset(1920, 1080)));
      view.pinch(const Offset(100, 100), const Offset(700, 400), 0.001);
      expectFits(view);
    });

    test('follows a point only when it nears the edge', () {
      final view = viewIn(wide)..pinch(const Offset(480, 270), const Offset(480, 270), 4);
      final before = view.middle;
      view.follow(before + const Offset(20, -10));
      expect(view.middle, before);
      for (final point in const [Offset(1919, 1079), Offset.zero, Offset(1919, 0), Offset(700, 900)]) {
        view.follow(point);
        final at = view.toPane(point);
        expect(at.dx, inInclusiveRange(-0.001, 960.001), reason: '$point');
        expect(at.dy, inInclusiveRange(-0.001, 540.001), reason: '$point');
      }
      expect(view.zoom, 4);
    });

    test('keeps its size while the keyboard is open and fits again after it closes', () {
      final view = viewIn(wide);
      final scale = view.scale;
      view.resize(screen, const Size(960, 260));
      expect(view.scale, closeTo(scale, 0.0001));
      expect(view.zoom, greaterThan(1));
      view.follow(const Offset(900, 1079));
      expect(view.toPane(const Offset(900, 1079)).dy, lessThanOrEqualTo(260));
      view.resize(screen, wide);
      expect(view.scale, closeTo(scale, 0.0001));
      expect(view.zoom, closeTo(1, 0.0001));
      expect(view.middle, near(const Offset(960, 540)));
    });

    test('fits after the phone is turned', () {
      final view = viewIn(tall)..resize(screen, wide);
      expectFits(view);
      view.resize(screen, tall);
      expectFits(view);
    });

    test('fits after the phone is turned while zoomed in', () {
      final zoomed = viewIn(tall)..pinch(const Offset(200, 400), const Offset(200, 400), 3);
      zoomed.resize(screen, wide);
      expectFits(zoomed);
    });

    test('fits after the phone is turned while typing', () {
      final typing = viewIn(wide)
        ..resize(screen, const Size(960, 260))
        ..resize(screen, tall);
      expectFits(typing);
    });

    test('fits when another screen is shown', () {
      final view = viewIn(wide)..pinch(const Offset(100, 100), const Offset(100, 100), 3);
      view.resize(const Size(1080, 1920), wide);
      expectFits(view);
    });
  });

  group('fingers', () {
    late Recorded to;
    late Fingers fingers;
    setUp(() {
      to = Recorded();
      fingers = Fingers(to);
    });

    void tap(Offset at, int time) => fingers
      ..down(1, at, ms(time))
      ..up(1, ms(time + 50));

    testWidgets('a tap on the pad is a left click', (tester) async {
      tap(const Offset(50, 50), 0);
      expect(to.did, leftClick);
      await tester.pump(ms(600));
      expect(to.did, leftClick);
    });

    testWidgets('a tap that trembles is still a click', (tester) async {
      fingers
        ..down(1, const Offset(50, 50), ms(0))
        ..move(1, const Offset(53, 54), ms(16))
        ..up(1, ms(60));
      expect(to.did, leftClick);
    });

    testWidgets('a drag on the pad only moves the pointer', (tester) async {
      fingers
        ..down(1, const Offset(50, 50), ms(0))
        ..move(1, const Offset(60, 50), ms(10))
        ..move(1, const Offset(75, 45), ms(26));
      await tester.pump(ms(600));
      fingers.up(1, ms(700));
      expect(to.did, [('nudge', const Offset(10, 0), 10), ('nudge', const Offset(15, -5), 16)]);
    });

    testWidgets('a tap and then a drag holds the left button', (tester) async {
      tap(const Offset(50, 50), 0);
      to.did.clear();
      fingers
        ..down(1, const Offset(52, 50), ms(150))
        ..move(1, const Offset(62, 50), ms(160))
        ..move(1, const Offset(62, 70), ms(176))
        ..up(1, ms(200));
      expect(to.did, [('press', Finger.left), ('nudge', const Offset(10, 0), 10), ('nudge', const Offset(0, 20), 16), ('release', Finger.left)]);
    });

    testWidgets('a drag long after a tap, or far from it, holds nothing', (tester) async {
      for (final (at, time) in const [(Offset(50, 50), 900), (Offset(250, 50), 150)]) {
        tap(const Offset(50, 50), 0);
        to.did.clear();
        fingers
          ..down(1, at, ms(time))
          ..move(1, at + const Offset(0, 20), ms(time + 10))
          ..up(1, ms(time + 20));
        expect(to.did, [('nudge', const Offset(0, 20), 10)]);
      }
    });

    testWidgets('a long hold is one right click', (tester) async {
      fingers.down(1, const Offset(50, 50), ms(0));
      await tester.pump(ms(470));
      expect(to.did, isEmpty);
      await tester.pump(ms(20));
      expect(to.did, ['felt', ...rightClick]);
      fingers
        ..move(1, const Offset(90, 90), ms(600))
        ..up(1, ms(700));
      expect(to.did, hasLength(3));
    });

    testWidgets('a two-finger tap is a right click', (tester) async {
      fingers
        ..down(1, const Offset(50, 50), ms(0))
        ..down(2, const Offset(110, 50), ms(20))
        ..up(1, ms(80))
        ..up(2, ms(95));
      expect(to.did, rightClick);
      await tester.pump(ms(600));
      expect(to.did, rightClick);
    });

    testWidgets('sliding two fingers scrolls, and the one left over does nothing', (tester) async {
      fingers
        ..down(1, const Offset(50, 50), ms(0))
        ..down(2, const Offset(110, 50), ms(10));
      for (var step = 1; step <= 4; step++) {
        fingers
          ..move(1, Offset(50, 50 + step * 10), ms(10 + step * 16))
          ..move(2, Offset(110, 50 + step * 10), ms(10 + step * 16));
      }
      final slid = to.did.cast<(String, Offset)>();
      expect(slid.map((one) => one.$1).toSet(), {'scroll'});
      final far = slid.fold(Offset.zero, (sum, one) => sum + one.$2);
      expect(far.dx, 0);
      expect(far.dy, inInclusiveRange(30, 40));
      final count = to.did.length;
      fingers
        ..up(1, ms(100))
        ..move(2, const Offset(200, 200), ms(120));
      await tester.pump(ms(600));
      fingers.up(2, ms(800));
      expect(to.did, hasLength(count));
    });

    testWidgets('a finger that slides away after the other one lifted does not click', (tester) async {
      fingers
        ..down(1, const Offset(50, 50), ms(0))
        ..down(2, const Offset(110, 50), ms(20))
        ..up(1, ms(80))
        ..move(2, const Offset(180, 90), ms(120))
        ..up(2, ms(200));
      expect(to.did, isEmpty);
    });

    testWidgets('spreading two fingers pinches', (tester) async {
      fingers
        ..down(1, const Offset(100, 100), ms(0))
        ..down(2, const Offset(200, 100), ms(10))
        ..move(2, const Offset(250, 100), ms(20))
        ..move(1, const Offset(50, 100), ms(30))
        ..up(1, ms(40))
        ..up(2, ms(50));
      expect(to.did, [
        ('pinch', const Offset(150, 100), const Offset(175, 100), 1.5),
        ('pinch', const Offset(175, 100), const Offset(150, 100), 200 / 150),
      ]);
    });

    testWidgets('a direct tap places the pointer and clicks', (tester) async {
      fingers.mode = TouchMode.direct;
      tap(const Offset(70, 80), 0);
      expect(to.did, [('place', const Offset(70, 80)), ...leftClick]);
    });

    testWidgets('a direct long hold right-clicks where it is held', (tester) async {
      fingers
        ..mode = TouchMode.direct
        ..down(1, const Offset(70, 80), ms(0));
      await tester.pump(ms(500));
      fingers.up(1, ms(520));
      expect(to.did, ['felt', ('place', const Offset(70, 80)), ...rightClick]);
    });

    testWidgets('a direct drag presses where it began', (tester) async {
      fingers
        ..mode = TouchMode.direct
        ..down(1, const Offset(70, 80), ms(0))
        ..move(1, const Offset(90, 80), ms(16))
        ..move(1, const Offset(95, 99), ms(32))
        ..up(1, ms(48));
      expect(to.did, [
        ('place', const Offset(70, 80)),
        ('press', Finger.left),
        ('place', const Offset(90, 80)),
        ('place', const Offset(95, 99)),
        ('release', Finger.left),
      ]);
    });

    testWidgets('cancelling lets go of a held button and forgets the touch', (tester) async {
      fingers
        ..mode = TouchMode.direct
        ..down(1, const Offset(70, 80), ms(0))
        ..move(1, const Offset(90, 80), ms(16));
      to.did.clear();
      fingers.cancel();
      expect(to.did, [('release', Finger.left)]);
      fingers
        ..move(1, const Offset(150, 80), ms(32))
        ..up(1, ms(48))
        ..down(1, const Offset(10, 10), ms(1000))
        ..cancel();
      await tester.pump(ms(600));
      expect(to.did, [('release', Finger.left)]);
    });
  });

  group('the remote screen', () {
    late List<Json> sent;
    late RemoteScreen remote;
    setUp(() {
      sent = [];
      remote = RemoteScreen(
        send: (message) {
          sent.add(message);
          return true;
        },
      );
    });

    void goLive({int width = 8, int height = 4}) {
      remote
        ..open()
        ..shown(ScreenOn(width: width, height: height, monitor: 0, monitors: 1));
      sent.clear();
    }

    List<Object?> kinds() => [for (final message in sent) message['k'] ?? message['t']];

    test('opens, goes live, and closes', () {
      var told = 0;
      remote.addListener(() => told++);
      remote.shown(const ScreenOn(width: 8, height: 4, monitor: 0, monitors: 1));
      expect((remote.stage, told), (RemoteStage.resting, 0));
      remote.open(1);
      expect(sent, [
        {'t': 'screen_open', 'monitor': 1},
      ]);
      expect((remote.stage, told), (RemoteStage.opening, 1));
      remote.shown(const ScreenOn(width: 1920, height: 1080, monitor: 1, monitors: 2));
      expect(remote.live, isTrue);
      expect((remote.size, remote.monitor, remote.monitors, told), (const Size(1920, 1080), 1, 2, 2));
      remote.close();
      expect(sent.last, {'t': 'screen_close'});
      expect((remote.stage, remote.wanted), (RemoteStage.resting, false));
      remote
        ..close()
        ..connected()
        ..lost();
      expect(sent, hasLength(2));
      expect(remote.stage, RemoteStage.resting);
      remote.dispose();
    });

    test('puts pieces together and says each picture was seen', () async {
      goLive();
      remote.picture(pictureBytes(number: 1, cursor: (3, 2), pieces: [(0, 0, 4, 4, await filled(4, 4, red)), (4, 0, 4, 4, await filled(4, 4, red))]));
      await remote.settled;
      expect((remote.image!.width, remote.image!.height), (8, 4));
      expect(await colorAt(remote.image!, 1, 1), red);
      expect(await colorAt(remote.image!, 6, 3), red);
      expect(remote.pointer, const Offset(3, 2));
      remote
        ..picture(pictureBytes(number: 2, pieces: [(4, 0, 4, 4, await filled(4, 4, blue))]))
        ..picture(pictureBytes(number: 3, cursor: (5, 1)));
      await remote.settled;
      expect(await colorAt(remote.image!, 3, 1), red);
      expect(await colorAt(remote.image!, 4, 1), blue);
      expect(remote.pointer, const Offset(5, 1));
      expect(sent, [
        for (final number in [1, 2, 3]) {'t': 'screen_seen', 'n': number},
      ]);
      remote.dispose();
    });

    test('a damaged piece does not stop the pictures after it', () async {
      goLive();
      remote
        ..picture(Uint8List.fromList([1, 2, 3]))
        ..picture(
          pictureBytes(
            number: 1,
            pieces: [
              (0, 0, 8, 4, [9, 9, 9]),
            ],
          ),
        )
        ..picture(pictureBytes(number: 2, pieces: [(0, 0, 8, 4, await filled(8, 4, blue))]));
      await remote.settled;
      expect(sent.map((message) => message['n']), [1, 2]);
      expect(await colorAt(remote.image!, 1, 1), blue);
      remote.dispose();
    });

    test('ignores pictures from before the screen was opened again', () async {
      goLive();
      final old = pictureBytes(number: 1, pieces: [(0, 0, 8, 4, await filled(8, 4, red))]);
      remote
        ..picture(old)
        ..shown(const ScreenOn(width: 8, height: 4, monitor: 0, monitors: 1));
      await remote.settled;
      expect(remote.image, isNull);
      expect(sent, isEmpty);
      remote.picture(old);
      await pumpEventQueue(times: 1);
      remote.shown(const ScreenOn(width: 8, height: 4, monitor: 0, monitors: 1));
      await remote.settled;
      expect(remote.image, isNull);
      expect(sent, isEmpty);
      remote.dispose();
    });

    testWidgets('sends moves scaled and not too often', (tester) async {
      goLive(width: 1920, height: 1080);
      remote.point(Offset.zero);
      expect(sent, [
        {'t': 'hand', 'k': 'move', 'x': 0, 'y': 0},
      ]);
      remote
        ..point(const Offset(400, 400))
        ..point(const Offset(800, 700))
        ..point(const Offset(1919, 1079));
      expect(sent, hasLength(1));
      expect(remote.pointer, const Offset(1919, 1079));
      await tester.pump(ms(17));
      expect(sent.skip(1), [
        {'t': 'hand', 'k': 'move', 'x': 65535, 'y': 65535},
      ]);
      await tester.pump(ms(17));
      expect(sent, hasLength(2));
      remote.point(const Offset(959.5, 5000));
      expect(sent.last, {'t': 'hand', 'k': 'move', 'x': 32768, 'y': 65535});
      await tester.pump(ms(17));
      expect(sent, hasLength(3));
      remote.dispose();
    });

    testWidgets('adds up small scrolls', (tester) async {
      goLive();
      remote.scroll(const Offset(0, 0.6));
      expect(sent, isEmpty);
      remote.scroll(const Offset(0, 0.6));
      await tester.pump(ms(17));
      remote.scroll(const Offset(-3, 0.9));
      await tester.pump(ms(17));
      expect(sent, [
        {'t': 'hand', 'k': 'wheel', 'x': 0, 'y': 1},
        {'t': 'hand', 'k': 'wheel', 'x': -3, 'y': 1},
      ]);
      remote.dispose();
    });

    test('stops its clock when less than a whole step of scrolling is left', () async {
      goLive();
      var timers = 0;
      await runZoned(
        () async {
          remote.scroll(const Offset(0.8, 0.8));
          await Future<void>.delayed(ms(300));
        },
        zoneSpecification: ZoneSpecification(
          createTimer: (self, parent, zone, duration, run) {
            timers++;
            return parent.createTimer(zone, duration, run);
          },
        ),
      );
      expect(sent, isEmpty);
      expect(timers, lessThan(5));
      remote.dispose();
    });

    testWidgets('a press goes after the move that led to it', (tester) async {
      goLive(width: 1920, height: 1080);
      remote
        ..point(Offset.zero)
        ..point(const Offset(1919, 0))
        ..press(Finger.left)
        ..press(Finger.left)
        ..point(const Offset(1919, 1079))
        ..release(Finger.left)
        ..release(Finger.left);
      expect(sent, [
        {'t': 'hand', 'k': 'move', 'x': 0, 'y': 0},
        {'t': 'hand', 'k': 'move', 'x': 65535, 'y': 0},
        {'t': 'hand', 'k': 'down', 'b': 'left'},
        {'t': 'hand', 'k': 'move', 'x': 65535, 'y': 65535},
        {'t': 'hand', 'k': 'up', 'b': 'left'},
      ]);
      remote.dispose();
    });

    test('lets go of held buttons before it closes or pauses', () {
      for (final leave in [() => remote.close(), () => remote.pause()]) {
        goLive();
        remote
          ..press(Finger.left)
          ..press(Finger.right);
        leave();
        expect(kinds(), ['down', 'down', 'up', 'up', 'screen_close']);
        remote.release(Finger.left);
        expect(sent, hasLength(5));
      }
      remote.dispose();
    });

    test('does nothing with the hand while the screen is not live', () {
      remote.open();
      sent.clear();
      remote
        ..point(const Offset(1, 1))
        ..scroll(const Offset(0, 50))
        ..press(Finger.left)
        ..release(Finger.left)
        ..key('esc')
        ..typed(const Typed(1, 'a'));
      expect(sent, isEmpty);
      remote.dispose();
    });

    test('comes back after a pause', () {
      goLive();
      remote.pause();
      expect(remote.stage, RemoteStage.opening);
      remote
        ..lost()
        ..connected();
      expect(kinds(), ['screen_close']);
      remote.resume();
      expect(kinds(), ['screen_close', 'screen_open']);
      remote
        ..pause()
        ..awake()
        ..connected();
      expect(kinds(), ['screen_close', 'screen_open', 'screen_close', 'screen_open']);
      remote.dispose();
    });

    test('opens again when the connection comes back', () {
      remote
        ..open(1)
        ..shown(const ScreenOn(width: 8, height: 4, monitor: 1, monitors: 2));
      sent.clear();
      remote.lost();
      expect(remote.stage, RemoteStage.opening);
      expect(sent, isEmpty);
      remote.connected();
      expect(sent, [
        {'t': 'screen_open', 'monitor': 1},
      ]);
      remote.dispose();
    });

    test('stays away once it was stopped on the PC, until asked for', () {
      goLive();
      remote.hidden(ScreenAway.stopped);
      expect((remote.stage, remote.why), (RemoteStage.away, ScreenAway.stopped));
      remote
        ..lost()
        ..connected()
        ..allowed(true)
        ..pause()
        ..resume();
      expect(kinds(), isNot(contains('screen_open')));
      expect((remote.stage, remote.why), (RemoteStage.away, ScreenAway.stopped));
      remote.open();
      expect(kinds().last, 'screen_open');
      expect((remote.stage, remote.why), (RemoteStage.opening, null));
      remote.dispose();
    });

    test('opens as soon as the PC allows it', () {
      goLive();
      remote
        ..hidden(ScreenAway.notAllowed)
        ..allowed(false)
        ..allowed(null);
      expect(sent, isEmpty);
      remote.allowed(true);
      expect(kinds(), ['screen_open']);
      expect(remote.stage, RemoteStage.opening);
      remote.allowed(true);
      expect(sent, hasLength(1));
      remote.dispose();
    });

    test('an armed key joins the next character only', () {
      goLive();
      remote
        ..arm('ctrl')
        ..typed(const Typed(0, 'c'))
        ..typed(const Typed(0, 'c'))
        ..arm('ctrl')
        ..arm('shift')
        ..key('esc')
        ..arm('alt')
        ..arm('alt')
        ..key('tab')
        ..arm('ctrl')
        ..typed(const Typed(0, '+ok'));
      expect(sent.map((message) => (message['k'], message['s'])), [
        ('keys', 'ctrl+c'),
        ('text', 'c'),
        ('keys', 'ctrl+shift+esc'),
        ('keys', 'tab'),
        ('keys', 'ctrl+plus'),
        ('text', 'ok'),
      ]);
      expect(remote.modifiers, isEmpty);
      remote.dispose();
    });

    test('types text, new lines, and backspaces in order', () {
      goLive();
      remote
        ..typed(const Typed(0, '\n'))
        ..typed(const Typed(2, 'नमस्ते\n😀'))
        ..typed(const Typed(1, ''))
        ..typed(Typed(0, '😀' * 501));
      expect(sent.map((message) => (message['k'], message['s'])), [
        ('keys', 'enter'),
        ('keys', 'backspace'),
        ('keys', 'backspace'),
        ('text', 'नमस्ते'),
        ('keys', 'enter'),
        ('text', '😀'),
        ('keys', 'backspace'),
        ('text', '😀' * 500),
        ('text', '😀'),
      ]);
      remote.dispose();
    });
  });
}
