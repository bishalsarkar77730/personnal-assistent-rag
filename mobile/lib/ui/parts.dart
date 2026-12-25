import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'glyphs.dart';
import 'look.dart';
import 'stroke_path.dart';

class PrimaryButton extends StatelessWidget {
  const PrimaryButton(this.label, {super.key, required this.onPressed, this.glyph});

  final String label;
  final VoidCallback? onPressed;
  final Glyph? glyph;

  @override
  Widget build(BuildContext context) => _Labelled(
    label: label,
    glyph: glyph,
    onPressed: onPressed,
    color: onPressed == null ? Tone.textSoft : Tone.onButton,
    style: ButtonStyle(
      backgroundColor: WidgetStateProperty.resolveWith(
        (states) => onPressed == null ? Tone.fill : (states.contains(WidgetState.pressed) ? Tone.buttonPressed : Tone.button),
      ),
      shape: WidgetStateProperty.resolveWith(
        (states) => states.contains(WidgetState.focused)
            ? const RoundedRectangleBorder(
                borderRadius: Round.control,
                side: BorderSide(color: Tone.text, width: 2),
              )
            : focusable(states),
      ),
    ),
  );
}

class SecondaryButton extends StatelessWidget {
  const SecondaryButton(this.label, {super.key, required this.onPressed, this.glyph, this.semantics, this.danger = false});

  final String label;
  final VoidCallback? onPressed;
  final Glyph? glyph;
  final String? semantics;
  final bool danger;

  @override
  Widget build(BuildContext context) => _Labelled(
    label: label,
    glyph: glyph,
    semantics: semantics,
    onPressed: onPressed,
    color: onPressed == null ? Tone.textSoft : (danger ? Tone.danger : Tone.text),
    style: ButtonStyle(
      backgroundColor: const WidgetStatePropertyAll(Tone.fill),
      shape: WidgetStateProperty.resolveWith((states) => focusable(states, side: const BorderSide(color: Tone.lineStrong))),
    ),
  );
}

class _Labelled extends StatelessWidget {
  const _Labelled({required this.label, required this.onPressed, required this.color, required this.style, this.glyph, this.semantics});

  final String label;
  final VoidCallback? onPressed;
  final Color color;
  final ButtonStyle style;
  final Glyph? glyph;
  final String? semantics;

  @override
  Widget build(BuildContext context) {
    final icon = glyph;
    return TextButton(
      onPressed: onPressed,
      style: style.copyWith(
        padding: const WidgetStatePropertyAll(EdgeInsets.symmetric(horizontal: Gap.l, vertical: Gap.s)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          if (icon != null) ...[GlyphView(icon, color: color, size: 18), const SizedBox(width: Gap.s)],
          Flexible(
            child: Text(
              label,
              textAlign: TextAlign.center,
              semanticsLabel: semantics,
              style: Type.label.copyWith(color: color),
            ),
          ),
        ],
      ),
    );
  }
}

class TextAction extends StatelessWidget {
  const TextAction(this.label, {super.key, required this.onPressed, this.semantics, this.color = Tone.accent});

  final String label;
  final VoidCallback? onPressed;
  final String? semantics;
  final Color color;

  @override
  Widget build(BuildContext context) => TextButton(
    onPressed: onPressed,
    style: const ButtonStyle(padding: WidgetStatePropertyAll(EdgeInsets.symmetric(horizontal: Gap.s))),
    child: Text(
      label,
      semanticsLabel: semantics,
      style: Type.label.copyWith(color: color, fontSize: 14),
    ),
  );
}

class IconAction extends StatelessWidget {
  const IconAction(
    this.glyph, {
    super.key,
    required this.label,
    required this.onPressed,
    this.color,
    this.fill,
    this.border,
    this.extent = Extent.touch,
    this.glyphSize = 20,
    this.round = false,
  });

  final Glyph glyph;
  final String label;
  final VoidCallback? onPressed;
  final Color? color;
  final Color? fill;
  final Color? border;
  final double extent;
  final double glyphSize;
  final bool round;

  @override
  Widget build(BuildContext context) {
    final on = onPressed != null;
    final edge = border;
    final radius = round ? BorderRadius.all(Radius.circular(extent / 2)) : Round.card;
    return Semantics(
      label: label,
      button: true,
      enabled: on,
      excludeSemantics: true,
      onTap: onPressed,
      child: TextButton(
        onPressed: onPressed,
        style: ButtonStyle(
          minimumSize: WidgetStatePropertyAll(Size.square(extent)),
          maximumSize: WidgetStatePropertyAll(Size.square(extent)),
          padding: const WidgetStatePropertyAll(EdgeInsets.zero),
          backgroundColor: WidgetStatePropertyAll(fill),
          shape: WidgetStateProperty.resolveWith(
            (states) => focusable(
              states,
              radius: radius,
              side: edge == null ? BorderSide.none : BorderSide(color: edge),
            ),
          ),
        ),
        child: GlyphView(glyph, color: on ? color ?? Tone.textSoft : Tone.lineStrong, size: glyphSize),
      ),
    );
  }
}

class Raised extends StatelessWidget {
  const Raised({super.key, required this.child, this.padding = const EdgeInsets.all(Gap.l), this.strong = false, this.ticks = false});

  final Widget child;
  final EdgeInsets padding;
  final bool strong;
  final bool ticks;

  @override
  Widget build(BuildContext context) => CustomPaint(
    foregroundPainter: ticks ? const TickPainter() : null,
    child: Material(
      color: Tone.raised,
      shape: RoundedRectangleBorder(
        borderRadius: ticks ? BorderRadius.zero : Round.card,
        side: BorderSide(color: strong ? Tone.lineStrong : Tone.line),
      ),
      clipBehavior: Clip.antiAlias,
      child: Padding(padding: padding, child: child),
    ),
  );
}

class TickPainter extends CustomPainter {
  const TickPainter();

  @override
  void paint(Canvas canvas, Size size) {
    const reach = 8.0;
    final paint = Paint()
      ..color = Tone.accent.withValues(alpha: 0.8)
      ..strokeWidth = 1
      ..style = PaintingStyle.stroke;
    final (right, bottom) = (size.width - 0.5, size.height - 0.5);
    for (final (x, y, dx, dy) in [
      (0.5, 0.5, reach, reach),
      (right, 0.5, -reach, reach),
      (0.5, bottom, reach, -reach),
      (right, bottom, -reach, -reach),
    ]) {
      canvas.drawPath(
        Path()
          ..moveTo(x + dx, y)
          ..lineTo(x, y)
          ..lineTo(x, y + dy),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(TickPainter old) => false;
}

class DotGridPainter extends CustomPainter {
  const DotGridPainter();

  @override
  void paint(Canvas canvas, Size size) {
    const step = 20.0;
    final middle = size.center(Offset.zero);
    final paint = Paint();
    final reach = Offset(size.width / 2, size.height / 2);
    for (var x = middle.dx % step; x < size.width; x += step) {
      for (var y = middle.dy % step; y < size.height; y += step) {
        final away = Offset((x - middle.dx) / reach.dx, (y - middle.dy) / reach.dy).distance;
        final strength = (1 - away).clamp(0.0, 1.0);
        if (strength <= 0) continue;
        canvas.drawCircle(Offset(x, y), 0.8, paint..color = Tone.lineStrong.withValues(alpha: strength * 0.75));
      }
    }
  }

  @override
  bool shouldRepaint(DotGridPainter old) => false;
}

class NovaMark extends StatelessWidget {
  const NovaMark({super.key, required this.size});

  final double size;

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: CustomPaint(size: Size.square(size), painter: const _MarkPainter()),
  );
}

class _MarkPainter extends CustomPainter {
  const _MarkPainter();

  static final _letter = readStrokes('M17 47V23a6 6 0 0 1 10.6 -3.8L36 29.4V17h11v24a6 6 0 0 1 -10.6 3.8L28 34.6V47Z');

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 64);
    canvas
      ..drawRRect(RRect.fromLTRBR(0, 0, 64, 64, const Radius.circular(15)), Paint()..color = Tone.button)
      ..drawPath(_letter, Paint()..color = Tone.onButton);
  }

  @override
  bool shouldRepaint(_MarkPainter old) => false;
}

class LiveDot extends StatelessWidget {
  const LiveDot({super.key, required this.color, this.size = 7});

  final Color color;
  final double size;

  @override
  Widget build(BuildContext context) => DecoratedBox(
    decoration: BoxDecoration(color: color, shape: BoxShape.circle),
    child: SizedBox.square(dimension: size),
  );
}

class Hairline extends StatelessWidget {
  const Hairline({super.key, this.indent = 0});

  final double indent;

  @override
  Widget build(BuildContext context) => Padding(
    padding: EdgeInsets.only(left: indent),
    child: const ColoredBox(
      color: Tone.line,
      child: SizedBox(height: 1, width: double.infinity),
    ),
  );
}

class Arrive extends StatefulWidget {
  const Arrive({super.key, required this.animate, required this.child, this.rise = 6});

  final bool animate;
  final double rise;
  final Widget child;

  @override
  State<Arrive> createState() => _ArriveState();
}

class _ArriveState extends State<Arrive> with SingleTickerProviderStateMixin {
  late final _rise = AnimationController(vsync: this, duration: Pace.arrive, value: widget.animate ? 0 : 1);
  late final _eased = CurvedAnimation(parent: _rise, curve: Curves.easeOut);

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_rise.value == 1) return;
    if (MediaQuery.disableAnimationsOf(context)) {
      _rise.value = 1;
    } else {
      _rise.forward();
    }
  }

  @override
  void dispose() {
    _eased.dispose();
    _rise.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => FadeTransition(
    opacity: _eased,
    child: AnimatedBuilder(
      animation: _eased,
      builder: (context, child) => Transform.translate(offset: Offset(0, widget.rise * (1 - _eased.value)), child: child),
      child: widget.child,
    ),
  );
}

class Sweep extends StatefulWidget {
  const Sweep({super.key, required this.active});

  final bool active;

  @override
  State<Sweep> createState() => _SweepState();
}

class _SweepState extends State<Sweep> with SingleTickerProviderStateMixin {
  late final _run = AnimationController(vsync: this, duration: const Duration(milliseconds: 1500));

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _update();
  }

  @override
  void didUpdateWidget(Sweep old) {
    super.didUpdateWidget(old);
    _update();
  }

  void _update() {
    final moving = widget.active && !MediaQuery.disableAnimationsOf(context);
    if (moving == _run.isAnimating) return;
    moving ? _run.repeat() : _run.reset();
  }

  @override
  void dispose() {
    _run.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.active
      ? CustomPaint(painter: _SweepPainter(_run), size: const Size(double.infinity, 2))
      : const SizedBox(height: 2, width: double.infinity);
}

class _SweepPainter extends CustomPainter {
  _SweepPainter(this.run) : super(repaint: run);

  final Animation<double> run;

  @override
  void paint(Canvas canvas, Size size) {
    final width = size.width * 0.34;
    final left = run.isAnimating ? -width + (size.width + width) * Curves.easeInOut.transform(run.value) : 0.0;
    final span = Rect.fromLTRB(math.max(0, left), 0, math.min(size.width, run.isAnimating ? left + width : size.width), size.height);
    if (span.width > 0) canvas.drawRect(span, Paint()..color = Tone.live.withValues(alpha: 0.85));
  }

  @override
  bool shouldRepaint(_SweepPainter old) => false;
}
