import 'dart:async';
import 'dart:ui';

enum TouchMode { pad, direct }

enum Finger { left, right, middle }

abstract interface class Pointing {
  void nudge(Offset by, Duration took);
  void place(Offset at);
  void press(Finger finger);
  void release(Finger finger);
  void scroll(Offset by);
  void pinch(Offset from, Offset to, double factor);
  void felt();
}

enum _Act { none, undecided, moving, dragging, scrolling, pinching, spent }

class Fingers {
  Fingers(this.to);

  static const slop = 8.0;
  static const hold = Duration(milliseconds: 480);
  static const again = Duration(milliseconds: 280);

  final Pointing to;
  TouchMode mode = TouchMode.pad;

  final _at = <int, Offset>{};
  _Act _act = _Act.none;
  int _most = 0;
  bool _second = false;
  Offset _start = Offset.zero;
  Offset _centre = Offset.zero;
  Offset _firstCentre = Offset.zero;
  double _spread = 0;
  double _firstSpread = 0;
  Duration _began = Duration.zero;
  Duration _last = Duration.zero;
  Duration? _tappedAt;
  Offset _tapped = Offset.zero;
  Timer? _holding;

  void down(int id, Offset at, Duration time) {
    _at[id] = at;
    if (_at.length == 1) {
      final tapped = _tappedAt;
      _second = tapped != null && time - tapped < again && (at - _tapped).distance < 48;
      _act = _Act.undecided;
      _most = 1;
      _start = at;
      _began = time;
      _last = time;
      _holding = Timer(hold, _held);
      return;
    }
    _holding?.cancel();
    if (_at.length != 2 || (_act != _Act.undecided && _act != _Act.moving)) return;
    _act = _Act.undecided;
    _most = 2;
    _measure();
    _firstCentre = _centre;
    _firstSpread = _spread;
  }

  void move(int id, Offset at, Duration time) {
    final before = _at[id];
    if (before == null) return;
    _at[id] = at;
    final took = time - _last;
    _last = time;
    if (_most == 1) return _moveOne(before, at, took);
    if (_at.length == 2) return _moveTwo();
    if (_at.length == 1 && (at - _start).distance >= slop) _act = _Act.spent;
  }

  void _moveOne(Offset before, Offset at, Duration took) {
    switch (_act) {
      case _Act.undecided:
        if ((at - _start).distance < slop) return;
        _holding?.cancel();
        if (mode == TouchMode.direct) {
          to
            ..place(_start)
            ..press(Finger.left)
            ..place(at);
          _act = _Act.dragging;
          return;
        }
        if (_second) to.press(Finger.left);
        _act = _second ? _Act.dragging : _Act.moving;
        to.nudge(at - before, took);
      case _Act.moving:
        to.nudge(at - before, took);
      case _Act.dragging:
        mode == TouchMode.direct ? to.place(at) : to.nudge(at - before, took);
      default:
        return;
    }
  }

  void _measure() {
    final [one, two] = _at.values.take(2).toList();
    _centre = (one + two) / 2;
    _spread = (one - two).distance;
  }

  void _moveTwo() {
    final (centre, spread) = (_centre, _spread);
    _measure();
    if (_act == _Act.undecided) {
      if ((_spread - _firstSpread).abs() > 20) {
        _act = _Act.pinching;
      } else if ((_centre - _firstCentre).distance > slop) {
        _act = _Act.scrolling;
      }
    }
    if (_act == _Act.pinching && spread > 1) to.pinch(centre, _centre, _spread / spread);
    if (_act == _Act.scrolling) to.scroll(_centre - centre);
  }

  void up(int id, Duration time) {
    if (_at.remove(id) == null) return;
    if (_at.isNotEmpty) {
      if (_most > 1 && _act != _Act.undecided) _act = _Act.spent;
      _start = _at.values.first;
      return;
    }
    _holding?.cancel();
    final act = _act;
    _act = _Act.none;
    _tappedAt = null;
    if (act == _Act.dragging) return to.release(Finger.left);
    if (act != _Act.undecided) return;
    if (_most == 2) {
      if (time - _began < hold) _click(_firstCentre, Finger.right);
      return;
    }
    _click(_start, Finger.left);
    _tappedAt = time;
    _tapped = _start;
  }

  void cancel() {
    _holding?.cancel();
    if (_act == _Act.dragging) to.release(Finger.left);
    _at.clear();
    _act = _Act.none;
    _tappedAt = null;
  }

  void _held() {
    if (_act != _Act.undecided || _most != 1) return;
    to.felt();
    if (_second && mode == TouchMode.pad) {
      to.press(Finger.left);
      _act = _Act.dragging;
      return;
    }
    _act = _Act.spent;
    _click(_start, Finger.right);
  }

  void _click(Offset at, Finger finger) {
    if (mode == TouchMode.direct) to.place(at);
    to
      ..press(finger)
      ..release(finger);
  }
}
