import 'dart:math' as math;
import 'dart:ui';

class ScreenView {
  static const closest = 8.0;

  Size screen = Size.zero;
  Size pane = Size.zero;
  double zoom = 1;
  Offset middle = Offset.zero;

  double get fit => screen.isEmpty || pane.isEmpty ? 1 : math.min(pane.width / screen.width, pane.height / screen.height);
  double get scale => fit * zoom;
  Offset get _centre => pane.center(Offset.zero);

  void resize(Size nextScreen, Size nextPane) {
    if (nextScreen == screen && nextPane == pane) return;
    final before = scale;
    final sameScreen = nextScreen == screen;
    final onlyHeight = sameScreen && nextPane.width == pane.width && !pane.isEmpty;
    screen = nextScreen;
    pane = nextPane;
    if (!onlyHeight) {
      zoom = 1;
      middle = screen.center(Offset.zero);
    } else {
      zoom = (before / fit).clamp(1.0, closest);
    }
    _settle();
  }

  Offset toPane(Offset point) => (point - middle) * scale + _centre;

  Offset toScreen(Offset point) => (point - _centre) / scale + middle;

  Offset inside(Offset point) => Offset(point.dx.clamp(0.0, math.max(0.0, screen.width - 1)), point.dy.clamp(0.0, math.max(0.0, screen.height - 1)));

  void pinch(Offset from, Offset to, double factor) {
    final held = toScreen(from);
    zoom = (zoom * factor).clamp(1.0, closest);
    middle = held - (to - _centre) / scale;
    _settle();
  }

  void follow(Offset point) {
    final at = toPane(point);
    final edge = Offset(pane.width * 0.15, pane.height * 0.15);
    double past(double value, double low, double high) => value < low ? value - low : (value > high ? value - high : 0);
    middle += Offset(past(at.dx, edge.dx, pane.width - edge.dx), past(at.dy, edge.dy, pane.height - edge.dy)) / scale;
    _settle();
  }

  void _settle() {
    double along(double at, double size, double shown) => size <= shown ? size / 2 : at.clamp(shown / 2, size - shown / 2);
    middle = Offset(along(middle.dx, screen.width, pane.width / scale), along(middle.dy, screen.height, pane.height / scale));
  }
}
