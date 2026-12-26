import 'package:flutter/material.dart';

import 'look.dart';
import 'stroke_path.dart';

enum Glyph {
  mic(
    'M10 2h0a2.75 2.75 0 0 1 2.75 2.75v4a2.75 2.75 0 0 1 -2.75 2.75h-0a2.75 2.75 0 0 1 -2.75 -2.75v-4a2.75 2.75 0 0 1 2.75 -2.75ZM4.25 9.25a5.75 5.75 0 0 0 11.5 0M10 15v3',
  ),
  send('M10 16V4M5 9l5-5 5 5'),
  stop('M6.500 4.500h7a2 2 0 0 1 2 2v7a2 2 0 0 1 -2 2h-7a2 2 0 0 1 -2 -2v-7a2 2 0 0 1 2 -2Z'),
  close('M5 5l10 10M15 5L5 15'),
  down('M10 4v12M5 11l5 5 5-5'),
  back('M16 10H4M9 5l-5 5 5 5'),
  forward('M7.5 4.5L13 10l-5.5 5.5'),
  unfold('M5.5 8l4.5 4.5L14.5 8'),
  done('M4 10.5l4 4 8-9'),
  alert('M10 3l7.75 13.5H2.25ZM10 8.25v3.5M10 14.2v.1'),
  info('M2.5 10a7.5 7.5 0 1 0 15 0a7.5 7.5 0 1 0 -15 0M10 9.25v4.25M10 6.5v.1'),
  plus('M10 4.5v11M4.5 10h11'),
  minus('M4.5 10h11'),
  volume('M3 7.75h2.4L9.5 4.5v11L5.4 12.25H3ZM12.5 7.5a3.5 3.5 0 0 1 0 5M14.9 5.1a7 7 0 0 1 0 9.8'),
  mute('M3 7.75h2.4L9.5 4.5v11L5.4 12.25H3ZM13 8l4 4M17 8l-4 4'),
  brightness(
    'M6.8 10a3.2 3.2 0 1 0 6.4 0a3.2 3.2 0 1 0 -6.4 0M15.6 10L17.6 10M13.96 13.96L15.37 15.37M10 15.6L10 17.6M6.04 13.96L4.63 15.37M4.4 10L2.4 10M6.04 6.04L4.63 4.63M10 4.4L10 2.4M13.96 6.04L15.37 4.63',
  ),
  playPause('M4 4.75v10.5L10.5 10ZM13.25 5v10M16.5 5v10'),
  next('M4.5 4.5v11L13 10ZM16 4.75v10.5'),
  previous('M15.5 4.5v11L7 10ZM4 4.75v10.5'),
  lock('M6 9h8a2 2 0 0 1 2 2v4a2 2 0 0 1 -2 2h-8a2 2 0 0 1 -2 -2v-4a2 2 0 0 1 2 -2ZM6.75 9V6.25a3.25 3.25 0 0 1 6.5 0V9'),
  screenshot('M6.25 2.5v9.25a2 2 0 0 0 2 2h9.25M2.5 6.25h9.25a2 2 0 0 1 2 2v9.25'),
  desktop(
    'M4.25 3.5h11.5a1.75 1.75 0 0 1 1.75 1.75v6.5a1.75 1.75 0 0 1 -1.75 1.75h-11.5a1.75 1.75 0 0 1 -1.75 -1.75v-6.5a1.75 1.75 0 0 1 1.75 -1.75ZM10 13.5v3M6.5 16.75h7',
  ),
  screen(
    'M9 13.5H4.25a1.75 1.75 0 0 1 -1.75 -1.75v-6.5a1.75 1.75 0 0 1 1.75 -1.75h11.5a1.75 1.75 0 0 1 1.75 1.75v3M6.5 16.75H9.5M11.5 9.5l6 2.6-2.5 1-1 2.5Z',
  ),
  trackpad(
    'M5.25 3h9.5a1.75 1.75 0 0 1 1.75 1.75v10.5a1.75 1.75 0 0 1 -1.75 1.75h-9.5a1.75 1.75 0 0 1 -1.75 -1.75v-10.5a1.75 1.75 0 0 1 1.75 -1.75ZM3.5 12.5h13M10 12.5V17',
  ),
  touch(
    'M8 11V4.75a1.5 1.5 0 0 1 3 0V9.500l3.75 .9a1.75 1.75 0 0 1 1.3 2l-.7 3.4a2 2 0 0 1 -1.95 1.6H9.7a2 2 0 0 1 -1.6 -.8L4.6 12.1a1.3 1.3 0 0 1 2 -1.650L8 12',
  ),
  keyboard(
    'M4 5h12a1.75 1.75 0 0 1 1.75 1.75v6.5a1.75 1.75 0 0 1 -1.75 1.75h-12a1.75 1.75 0 0 1 -1.75 -1.75v-6.5a1.75 1.75 0 0 1 1.75 -1.75ZM5.500 8.25v.1M8.5 8.25v.1M11.5 8.25v.1M14.5 8.25v.1M6.75 12h6.5',
  ),
  file('M11.5 2.5H6a1.75 1.75 0 0 0-1.75 1.75v11.5A1.75 1.75 0 0 0 6 17.5h8a1.75 1.75 0 0 0 1.75-1.75v-9ZM11.5 2.5v4.25h4.25'),
  controls('M3 6h7M14.5 6H17M3 14h2.5M10 14h7M10 6a2.25 2.25 0 1 0 4.5 0a2.25 2.25 0 1 0 -4.5 0M5.5 14a2.25 2.25 0 1 0 4.5 0a2.25 2.25 0 1 0 -4.5 0'),
  settings(
    'M7.4 10a2.6 2.6 0 1 0 5.2 0a2.6 2.6 0 1 0 -5.2 0M8.6 2.6h2.8l.45 2.1 1.75 1 2.05-.65 1.4 2.4-1.6 1.45v2.2l1.6 1.45-1.4 2.4-2.05-.65-1.75 1-.45 2.1H8.6l-.45-2.1-1.75-1-2.050.65-1.4-2.4 1.6-1.45V8.9L2.95 7.45l1.4-2.4 2.050.65 1.75-1Z',
  ),
  music('M7.25 15V4.5l9-2V13M2.75 15a2.25 2.25 0 1 0 4.5 0a2.25 2.25 0 1 0 -4.5 0M11.75 13a2.25 2.25 0 1 0 4.5 0a2.25 2.25 0 1 0 -4.5 0'),
  cloud('M6 16h8.25a3.25 3.25 0 0 0 .55-6.45A5 5 0 0 0 5.2 8.9 3.6 3.6 0 0 0 6 16Z'),
  link('M8.5 11.5a3 3 0 0 0 4.25 0l2.75-2.75a3 3 0 0 0-4.25-4.25L10 5.75M11.5 8.5a3 3 0 0 0-4.25 0L4.5 11.25a3 3 0 0 0 4.25 4.25L10 14.25'),
  wifi('M2.5 8a11 11 0 0 1 15 0M5.25 11a7 7 0 0 1 9.5 0M8 13.9a3 3 0 0 1 4 0M10 16.7v.1');

  const Glyph(this.data);

  final String data;

  static final _paths = <Glyph, Path>{};

  Path get path => _paths[this] ??= readStrokes(data);
}

class GlyphView extends StatelessWidget {
  const GlyphView(this.glyph, {super.key, this.size = 20, this.color, this.weight = 1.6});

  final Glyph glyph;
  final double size;
  final Color? color;
  final double weight;

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: CustomPaint(
      size: Size.square(size),
      painter: _GlyphPainter(glyph, color ?? DefaultTextStyle.of(context).style.color ?? Tone.text, weight),
    ),
  );
}

class _GlyphPainter extends CustomPainter {
  const _GlyphPainter(this.glyph, this.color, this.weight);

  final Glyph glyph;
  final Color color;
  final double weight;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 20, size.height / 20);
    canvas.drawPath(
      glyph.path,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = weight
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round,
    );
  }

  @override
  bool shouldRepaint(_GlyphPainter old) => old.glyph != glyph || old.color != color || old.weight != weight;
}
