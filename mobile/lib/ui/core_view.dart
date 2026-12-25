import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';

import '../core/models.dart';
import 'core_math.dart';

const _rest = Duration(seconds: 10);
const _dot = 24;

ui.Image? _sprite;

ui.Image _softDot() => _sprite ??= () {
  final recorder = ui.PictureRecorder();
  final canvas = Canvas(recorder);
  const middle = Offset(_dot / 2, _dot / 2);
  final stops = [for (var i = 0; i <= 8; i++) i / 8];
  double fall(double at) {
    final t = ((at - 0.25) / 0.75).clamp(0.0, 1.0);
    return 1 - t * t * (3 - 2 * t);
  }

  canvas.drawCircle(
    middle,
    _dot / 2,
    Paint()..shader = ui.Gradient.radial(middle, _dot / 2, [for (final stop in stops) Color.fromRGBO(255, 255, 255, fall(stop))], stops),
  );
  return recorder.endRecording().toImageSync(_dot, _dot);
}();

class CoreView extends StatefulWidget {
  const CoreView({super.key, required this.size, required this.state, this.level, this.assemble = false, this.points});

  final double size;
  final CoreState state;
  final ValueNotifier<double?>? level;
  final bool assemble;
  final int? points;

  @override
  State<CoreView> createState() => _CoreViewState();
}

class _CoreViewState extends State<CoreView> with SingleTickerProviderStateMixin {
  late final _motion = CoreMotion(assemble: widget.assemble);
  final _clouds = <int, CorePoints>{};
  final _frame = ValueNotifier(0);
  late final Ticker _ticker = createTicker(_tick);
  Timer? _quiet;
  Duration _last = Duration.zero;
  bool _still = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _still = MediaQuery.disableAnimationsOf(context);
    _wake();
  }

  @override
  void didUpdateWidget(CoreView old) {
    super.didUpdateWidget(old);
    if (old.state != widget.state || old.size != widget.size) _wake();
  }

  void _wake() {
    _quiet?.cancel();
    if (_still) {
      _ticker.stop();
      _motion.grow = 1;
      _motion.advance(5, widget.state, 0.4);
      _frame.value++;
      return;
    }
    if (!_ticker.isActive) {
      _last = Duration.zero;
      unawaited(_ticker.start());
    }
    if (widget.state == CoreState.idle) _quiet = Timer(_rest, _ticker.stop);
  }

  void _tick(Duration at) {
    final gap = at - _last;
    final least = widget.state == CoreState.idle && _motion.grow >= 1 ? 30000 : 14000;
    if (gap.inMicroseconds < least) return;
    _last = at;
    _motion.advance(math.min(gap.inMicroseconds / 1e6, 0.05), widget.state, widget.level?.value);
    _frame.value++;
  }

  @override
  void dispose() {
    _quiet?.cancel();
    _ticker.dispose();
    _frame.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final count = widget.points ?? (widget.size < 100 ? 1500 : 4000);
    return ExcludeSemantics(
      child: RepaintBoundary(
        child: CustomPaint(
          size: Size.square(widget.size),
          painter: CorePainter(
            motion: _motion,
            points: _clouds[count] ??= CorePoints(count),
            density: math.sqrt(13000 / count) * 0.86,
            pixel: 1 / MediaQuery.devicePixelRatioOf(context),
            repaint: _frame,
          ),
        ),
      ),
    );
  }
}

class CorePainter extends CustomPainter {
  CorePainter({required this.motion, required this.points, required this.density, required this.pixel, super.repaint});

  final CoreMotion motion;
  final CorePoints points;
  final double density;
  final double pixel;

  static final _boxes = <int, Float32List>{};

  Float32List get _box => _boxes[points.count] ??= () {
    final boxes = Float32List(points.count * 4);
    for (var i = 0; i < points.count; i++) {
      boxes[i * 4 + 2] = _dot.toDouble();
      boxes[i * 4 + 3] = _dot.toDouble();
    }
    return boxes;
  }();

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) return;
    final middle = size.center(Offset.zero);
    final heard = motion.heard;
    void haze(double reach, Color color, double strength) => canvas.drawCircle(
      middle,
      size.width / 2 * reach,
      Paint()
        ..blendMode = BlendMode.plus
        ..shader = ui.Gradient.radial(
          middle,
          size.width / 2 * reach,
          [
            for (final part in const [1.0, 0.61, 0.24, 0.07, 0.0]) color.withValues(alpha: (part * strength * motion.grow).clamp(0.0, 1.0)),
          ],
          const [0, 0.25, 0.5, 0.75, 1],
        ),
    );
    haze(0.95, const Color(0xFF1447FF), 0.13 + heard * 0.12);
    haze(0.42, Color.lerp(const Color(0xFF8CDBFF), const Color(0xFFFFCC94), motion.heat * 0.55)!, 0.26 + heard * 0.42);
    points.lay(motion, size, density: density, pixel: pixel, dot: _dot.toDouble());
    canvas.drawRawAtlas(
      _softDot(),
      points.places,
      _box,
      points.inks,
      BlendMode.modulate,
      null,
      Paint()
        ..blendMode = BlendMode.plus
        ..filterQuality = FilterQuality.medium,
    );
  }

  @override
  bool shouldRepaint(CorePainter old) => true;
}
