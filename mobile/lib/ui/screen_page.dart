import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core/fingers.dart';
import '../core/frames.dart';
import '../core/typing.dart';
import '../core/view.dart';
import '../link/link.dart';
import '../state/nova.dart';
import '../state/remote.dart';
import '../state/words.dart';
import 'glyphs.dart';
import 'look.dart';
import 'parts.dart';
import 'screen_keys.dart';

Future<void> openScreen(BuildContext context, Nova nova, {VoidCallback? before}) {
  FocusManager.instance.primaryFocus?.unfocus();
  final pages = Navigator.of(context, rootNavigator: true);
  before?.call();
  return pages.push(MaterialPageRoute<void>(fullscreenDialog: true, builder: (_) => ScreenPage(nova: nova)));
}

class ScreenPage extends StatefulWidget {
  const ScreenPage({super.key, required this.nova});

  final Nova nova;

  @override
  State<ScreenPage> createState() => _ScreenPageState();
}

class _ScreenPageState extends State<ScreenPage> implements Pointing {
  static const _filler = TextEditingValue(
    text: typingRoom,
    selection: TextSelection.collapsed(offset: typingRoom.length),
  );

  final _view = ScreenView();
  late final _fingers = Fingers(this);
  final _entry = TextEditingController.fromValue(_filler);
  final _focus = FocusNode();
  String _before = typingRoom;
  bool _hint = true;
  Timer? _hintOver;
  RemoteStage _stage = RemoteStage.resting;

  RemoteScreen get _remote => widget.nova.remote;

  @override
  void initState() {
    super.initState();
    unawaited(SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky));
    unawaited(widget.nova.phone.stayLit(true).catchError((Object _) {}));
    _remote.addListener(_changed);
    scheduleMicrotask(_remote.open);
    _entry.addListener(_typed);
  }

  @override
  void dispose() {
    _hintOver?.cancel();
    _fingers.cancel();
    _remote.removeListener(_changed);
    scheduleMicrotask(_remote.close);
    _entry.dispose();
    _focus.dispose();
    unawaited(widget.nova.phone.stayLit(false).catchError((Object _) {}));
    unawaited(SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge));
    super.dispose();
  }

  void _changed() {
    if (_remote.stage != _stage) {
      _stage = _remote.stage;
      _fingers.cancel();
      if (_remote.live) {
        _showHint();
      } else {
        _focus.unfocus();
      }
    }
    if (mounted) setState(() {});
  }

  void _showHint() {
    _hint = true;
    _hintOver?.cancel();
    _hintOver = Timer(const Duration(seconds: 5), () {
      if (mounted) setState(() => _hint = false);
    });
  }

  void _typed() {
    final now = _entry.value;
    if (now.text != _before) {
      final typed = typedBetween(_before, now.text);
      _before = now.text;
      _remote.typed(typed);
    }
    final composing = now.composing.isValid && !now.composing.isCollapsed;
    if (!composing && (now.text.length > 200 || !now.text.startsWith(typingRoom) || !now.selection.isCollapsed)) {
      _before = typingRoom;
      _entry.value = _filler;
    }
  }

  void _keyboard() {
    if (keyboardOpen(context)) return _focus.unfocus();
    if (_focus.hasFocus) {
      unawaited(SystemChannels.textInput.invokeMethod<void>('TextInput.show'));
    } else {
      _focus.requestFocus();
    }
  }

  void _switchMode() => setState(() {
    _fingers
      ..cancel()
      ..mode = _fingers.mode == TouchMode.pad ? TouchMode.direct : TouchMode.pad;
    _showHint();
  });

  void _nextScreen() => _remote.open((_remote.monitor + 1) % _remote.monitors);

  Offset get _pointer => _remote.pointer ?? _view.middle;

  @override
  void nudge(Offset by, Duration took) {
    final speed = by.distance / math.max(1, took.inMicroseconds / 1000);
    final slow = math.min(1 / _view.scale, 1.5);
    final fast = math.max(1.3 / _view.scale, slow * 2.5);
    final at = _view.inside(_pointer + by * (slow + (fast - slow) * ((speed - 0.1) / 0.9).clamp(0.0, 1.0)));
    _view.follow(at);
    _remote.point(at);
  }

  @override
  void place(Offset at) => _remote.point(_view.inside(_view.toScreen(at)));

  @override
  void press(Finger finger) => _remote.press(finger);

  @override
  void release(Finger finger) => _remote.release(finger);

  @override
  void scroll(Offset by) => _remote.scroll(Offset(-by.dx, by.dy) * 3);

  @override
  void pinch(Offset from, Offset to, double factor) {
    _view.pinch(from, to, factor);
    _remote.painted.value++;
  }

  @override
  void felt() => unawaited(HapticFeedback.mediumImpact());

  @override
  Widget build(BuildContext context) => AnnotatedRegion<SystemUiOverlayStyle>(
    value: SystemUiOverlayStyle.light,
    child: Scaffold(
      backgroundColor: Colors.black,
      body: DefaultTextStyle(
        style: Type.body,
        child: SafeArea(
          child: LayoutBuilder(
            builder: (context, size) {
              final typing = keyboardOpen(context);
              final sideways = size.maxWidth > size.maxHeight && !typing;
              final tools = _Tools(
                sideways: sideways,
                live: _remote.live,
                direct: _fingers.mode == TouchMode.direct,
                monitor: _remote.monitor,
                monitors: _remote.monitors,
                typing: typing,
                onClose: () => Navigator.maybePop(context),
                onMode: _switchMode,
                onMonitor: _nextScreen,
                onKeyboard: _keyboard,
              );
              return Flex(
                direction: sideways ? Axis.horizontal : Axis.vertical,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Expanded(child: _remote.live ? _picture() : _Away(nova: widget.nova)),
                  _field(),
                  if (_remote.live && typing) ScreenKeys(remote: _remote),
                  tools,
                ],
              );
            },
          ),
        ),
      ),
    ),
  );

  Widget _field() => SizedBox(
    width: 1,
    height: 1,
    child: ExcludeSemantics(
      child: Opacity(
        opacity: 0,
        child: TextField(
          controller: _entry,
          focusNode: _focus,
          autocorrect: false,
          enableSuggestions: false,
          enableInteractiveSelection: false,
          showCursor: false,
          maxLines: null,
          keyboardType: TextInputType.multiline,
          textInputAction: TextInputAction.newline,
          decoration: null,
        ),
      ),
    ),
  );

  Widget _picture() => LayoutBuilder(
    builder: (context, size) {
      _view.resize(_remote.size, size.biggest);
      return Semantics(
        label: 'Screen ${_remote.monitor + 1} of the PC',
        image: true,
        child: Listener(
          behavior: HitTestBehavior.opaque,
          onPointerDown: (event) => _fingers.down(event.pointer, event.localPosition, event.timeStamp),
          onPointerMove: (event) => _fingers.move(event.pointer, event.localPosition, event.timeStamp),
          onPointerUp: (event) => _fingers.up(event.pointer, event.timeStamp),
          onPointerCancel: (_) => _fingers.cancel(),
          child: ClipRect(
            child: Stack(
              fit: StackFit.expand,
              children: [
                CustomPaint(painter: _ScreenPainter(_remote, _view)),
                Positioned(
                  left: Gap.l,
                  right: Gap.l,
                  bottom: Gap.m,
                  child: IgnorePointer(
                    child: AnimatedOpacity(
                      opacity: _hint ? 1 : 0,
                      duration: Pace.stage,
                      child: Center(child: _Hint(direct: _fingers.mode == TouchMode.direct)),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      );
    },
  );
}

class _ScreenPainter extends CustomPainter {
  _ScreenPainter(this.remote, this.view) : super(repaint: remote.painted);

  final RemoteScreen remote;
  final ScreenView view;

  static final _arrow = Path()
    ..addPolygon(const [Offset.zero, Offset(0, 17), Offset(4, 13.2), Offset(6.8, 19.4), Offset(9.4, 18.2), Offset(6.7, 12.2), Offset(12, 12)], true);

  @override
  void paint(Canvas canvas, Size size) {
    final image = remote.image;
    if (image == null) return;
    final corner = view.toPane(Offset.zero);
    canvas.drawImageRect(
      image,
      Offset.zero & Size(image.width.toDouble(), image.height.toDouble()),
      corner & view.screen * view.scale,
      Paint()..filterQuality = view.scale < 0.6 ? FilterQuality.medium : FilterQuality.low,
    );
    final pointer = remote.pointer;
    if (pointer == null) return;
    final at = view.toPane(pointer);
    canvas
      ..save()
      ..translate(at.dx, at.dy)
      ..drawPath(_arrow, Paint()..color = Colors.white)
      ..drawPath(
        _arrow,
        Paint()
          ..color = Colors.black
          ..style = PaintingStyle.stroke
          ..strokeJoin = StrokeJoin.round
          ..strokeWidth = 1.2,
      )
      ..restore();
  }

  @override
  bool shouldRepaint(_ScreenPainter old) => true;
}

class _Hint extends StatelessWidget {
  const _Hint({required this.direct});

  final bool direct;

  @override
  Widget build(BuildContext context) => DecoratedBox(
    decoration: BoxDecoration(
      color: Tone.raised.withValues(alpha: 0.92),
      borderRadius: Round.card,
      border: Border.all(color: Tone.lineStrong),
    ),
    child: Padding(
      padding: const EdgeInsets.symmetric(horizontal: Gap.m, vertical: Gap.s),
      child: Text(
        direct
            ? 'Tap where you want to click. Hold for a right click. Two fingers scroll or zoom.'
            : 'Slide to move the pointer, tap to click, hold for a right click. Two fingers scroll or zoom.',
        textAlign: TextAlign.center,
        style: Type.meta.copyWith(color: Tone.text),
      ),
    ),
  );
}

class _Tools extends StatelessWidget {
  const _Tools({
    required this.sideways,
    required this.live,
    required this.direct,
    required this.monitor,
    required this.monitors,
    required this.typing,
    required this.onClose,
    required this.onMode,
    required this.onMonitor,
    required this.onKeyboard,
  });

  final bool sideways;
  final bool live;
  final bool direct;
  final int monitor;
  final int monitors;
  final bool typing;
  final VoidCallback onClose;
  final VoidCallback onMode;
  final VoidCallback onMonitor;
  final VoidCallback onKeyboard;

  @override
  Widget build(BuildContext context) {
    final tools = [
      IconAction(Glyph.close, label: 'Close the screen', color: Tone.text, onPressed: onClose),
      if (live) ...[
        if (monitors > 1)
          _Numbered(
            number: monitor + 1,
            child: IconAction(Glyph.desktop, label: 'Next screen, now ${monitor + 1} of $monitors', color: Tone.text, onPressed: onMonitor),
          ),
        IconAction(
          direct ? Glyph.touch : Glyph.trackpad,
          label: direct ? 'Touch mode, switch to trackpad' : 'Trackpad mode, switch to touch',
          color: Tone.text,
          onPressed: onMode,
        ),
        IconAction(
          Glyph.keyboard,
          label: typing ? 'Hide the keyboard' : 'Show the keyboard',
          color: typing ? Tone.accent : Tone.text,
          onPressed: onKeyboard,
        ),
      ],
    ];
    return ColoredBox(
      color: Tone.side,
      child: Flex(direction: sideways ? Axis.vertical : Axis.horizontal, mainAxisAlignment: MainAxisAlignment.spaceEvenly, children: tools),
    );
  }
}

class _Numbered extends StatelessWidget {
  const _Numbered({required this.number, required this.child});

  final int number;
  final Widget child;

  @override
  Widget build(BuildContext context) => Stack(
    alignment: Alignment.center,
    children: [
      child,
      Positioned(
        top: 13.5,
        child: IgnorePointer(
          child: ExcludeSemantics(
            child: Text(
              '$number',
              textScaler: TextScaler.noScaling,
              style: Type.meta.copyWith(color: Tone.text, fontSize: 10, height: 1.3, letterSpacing: 0),
            ),
          ),
        ),
      ),
    ],
  );
}

class _Away extends StatelessWidget {
  const _Away({required this.nova});

  final Nova nova;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: nova,
    builder: (context, _) {
      final remote = nova.remote;
      final name = nova.pc?.name ?? 'Your PC';
      final (title, body, again) = switch (remote.why) {
        _ when !nova.online => (
          nova.status == LinkStatus.connecting || nova.status == LinkStatus.resting ? 'Connecting to $name' : '$name is not connected',
          nova.status == LinkStatus.connecting ? '' : '${statusWords(nova.status)}. The screen comes back by itself.',
          false,
        ),
        _ when nova.screenView == null => ('Update Nova on the PC', 'The version on $name cannot show its screen yet.', false),
        ScreenAway.notAllowed => (
          '$name does not share its screen',
          'In Nova on the PC, open Settings, Phone, and turn on “Show my screen on my phone”. This page then opens the screen by itself.',
          false,
        ),
        ScreenAway.stopped => ('Stopped on the PC', 'Someone at $name pressed Stop.', true),
        ScreenAway.hidden => (
          'Windows hides this screen',
          'The PC is locked or asks for administrator permission. Nova cannot show or control that. The screen comes back when it is over.',
          false,
        ),
        ScreenAway.closed => ('The screen closed', '', true),
        null => ('Opening the screen', '', false),
      };
      return Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(Gap.xl),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: Extent.entry),
            child: Semantics(
              liveRegion: true,
              child: Column(
                children: [
                  const GlyphView(Glyph.desktop, size: 32, color: Tone.textSoft),
                  const SizedBox(height: Gap.l),
                  Text(title, textAlign: TextAlign.center, style: Type.title),
                  if (body.isNotEmpty) ...[const SizedBox(height: Gap.s), Text(body, textAlign: TextAlign.center, style: Type.soft)],
                  if (again) ...[const SizedBox(height: Gap.xl), PrimaryButton('Open it again', onPressed: remote.open)],
                ],
              ),
            ),
          ),
        ),
      );
    },
  );
}
