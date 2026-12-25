import 'dart:ui';

final _token = RegExp(r'[a-zA-Z]|-?(?:\d+\.\d+|\d+|\.\d+)');

Path readStrokes(String data) {
  final tokens = _token.allMatches(data).map((match) => match[0]!).toList();
  final path = Path();
  var at = 0;
  var command = '';
  var pen = Offset.zero;
  var start = Offset.zero;
  var control = Offset.zero;

  double number() => double.parse(tokens[at++]);
  Offset point(Offset from) {
    final x = number();
    return from + Offset(x, number());
  }

  while (at < tokens.length) {
    if (RegExp(r'^[a-zA-Z]$').hasMatch(tokens[at])) command = tokens[at++];
    final from = command == command.toLowerCase() ? pen : Offset.zero;
    var bend = false;
    switch (command.toUpperCase()) {
      case 'M':
        pen = start = point(from);
        path.moveTo(pen.dx, pen.dy);
        command = command == 'm' ? 'l' : 'L';
      case 'L':
        pen = point(from);
        path.lineTo(pen.dx, pen.dy);
      case 'H':
        pen = Offset(from.dx + number(), pen.dy);
        path.lineTo(pen.dx, pen.dy);
      case 'V':
        pen = Offset(pen.dx, from.dy + number());
        path.lineTo(pen.dx, pen.dy);
      case 'C' || 'S':
        final first = command.toUpperCase() == 'C' ? point(from) : pen * 2 - control;
        control = point(from);
        pen = point(from);
        path.cubicTo(first.dx, first.dy, control.dx, control.dy, pen.dx, pen.dy);
        bend = true;
      case 'Q':
        final middle = point(from);
        pen = point(from);
        path.quadraticBezierTo(middle.dx, middle.dy, pen.dx, pen.dy);
      case 'A':
        final radius = Radius.elliptical(number(), number());
        final rotation = number();
        final large = number() != 0;
        final clockwise = number() != 0;
        pen = point(from);
        path.arcToPoint(pen, radius: radius, rotation: rotation, largeArc: large, clockwise: clockwise);
      case 'Z':
        path.close();
        pen = start;
      default:
        return path;
    }
    if (!bend) control = pen;
  }
  return path;
}
