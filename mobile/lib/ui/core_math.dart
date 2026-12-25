import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' show Offset, Size;

import '../core/models.dart';

class _Mood {
  const _Mood({this.gyro = 0, this.scan = 0, this.inward = 0, required this.swirl, required this.stir, required this.heat});

  final double gyro;
  final double scan;
  final double inward;
  final double swirl;
  final double stir;
  final double heat;
}

const _moods = {
  CoreState.idle: _Mood(swirl: 0.1, stir: 0.55, heat: 0),
  CoreState.listening: _Mood(inward: 1, swirl: -0.16, stir: 0.9, heat: 0.15),
  CoreState.thinking: _Mood(gyro: 1, swirl: 0.75, stir: 1.5, heat: 0.25),
  CoreState.searching: _Mood(scan: 1, swirl: 0.3, stir: 1, heat: 0.1),
  CoreState.speaking: _Mood(swirl: 0.22, stir: 1.15, heat: 0.45),
};

const _wave = 32;
const _waveStep = 0.028;

double _smooth(double from, double to, double at) {
  final t = ((at - from) / (to - from)).clamp(0.0, 1.0);
  return t * t * (3 - 2 * t);
}

double _mix(double a, double b, double t) => a + (b - a) * t;

class CoreMotion {
  CoreMotion({bool assemble = false}) : grow = assemble ? 0 : 1;

  double gyro = 0;
  double scan = 0;
  double inward = 0;
  double swirl = 0.1;
  double stir = 0.55;
  double heat = 0;
  double time = 8;
  double turn = 0;
  double grow;
  double heard = 0;
  double _shifted = 0;
  double _voice = 0;
  final wave = Float64List(_wave);

  void advance(double seconds, CoreState state, double? level) {
    final mood = _moods[state]!;
    final ease = 1 - math.exp(-seconds * 4);
    gyro += (mood.gyro - gyro) * ease;
    scan += (mood.scan - scan) * ease;
    inward += (mood.inward - inward) * ease;
    swirl += (mood.swirl - swirl) * ease;
    stir += (mood.stir - stir) * ease;
    heat += (mood.heat - heat) * ease;
    _voice += seconds;
    final target = switch (state) {
      CoreState.speaking => level ?? _speech(_voice),
      CoreState.listening => level ?? 0.0,
      _ => 0.0,
    };
    heard += (target - heard) * (1 - math.exp(-seconds * (target > heard ? 24 : 8)));
    time += seconds * stir;
    turn += seconds * swirl;
    grow = math.min(1, grow + seconds / 1.5);
    _shifted += seconds;
    while (_shifted >= _waveStep) {
      _shifted -= _waveStep;
      wave.setRange(1, _wave, wave);
      wave[0] = heard;
    }
  }

  static double _speech(double at) {
    final syllable = 0.5 + 0.5 * math.sin(at * 21 + 2 * math.sin(at * 3.1));
    final word = 0.5 + 0.5 * math.sin(at * 6.3 + 1.6 * math.sin(at * 1.7));
    final breath = _smooth(-0.75, -0.2, math.sin(at * 1.15 + 0.6 * math.sin(at * 0.43)));
    return (0.18 + 0.72 * syllable * (0.35 + 0.65 * word)) * breath;
  }
}

class CorePoints {
  CorePoints(this.count) : places = Float32List(count * 4), inks = Int32List(count), _seeds = Float32List(count * 3) {
    _star = (count * 0.42).round();
    final rows = math.max(2, math.sqrt(_star / 2).round());
    _lanes = math.max(3, math.sqrt((count - _star) / 7).round());
    for (var i = 0; i < count; i++) {
      final chance = (math.sin(i * 127.1 + 11.7) * 43758.5453).abs() % 1;
      if (i < _star) {
        final row = i % rows;
        _seeds[i * 3] = (i ~/ rows + (row % 2) * 0.5) / (_star / rows).ceil() * math.pi * 2;
        _seeds[i * 3 + 1] = 1 - 2 * (row + 0.5) / rows;
      } else {
        final at = i - _star;
        final lane = at % _lanes;
        _seeds[i * 3] = (at ~/ _lanes + lane * 0.618) / ((count - _star) / _lanes).ceil() * math.pi * 2;
        _seeds[i * 3 + 1] = lane.toDouble();
      }
      _seeds[i * 3 + 2] = chance;
    }
    _outward = _weights((lane) => lane);
    _towards = _weights((lane) => 1 - lane);
    _sound = Float64List(_lanes);
  }

  final int count;
  final Float32List places;
  final Int32List inks;
  final Float32List _seeds;
  late final int _star;
  late final int _lanes;
  late final List<Float64List> _outward;
  late final List<Float64List> _towards;
  late final Float64List _sound;

  List<Float64List> _weights(double Function(double lane) where) => List.generate(_lanes, (index) {
    final spot = where((index + 0.5) / _lanes) * (_wave - 1);
    final weights = Float64List(_wave);
    var share = 0.0;
    for (var i = 0; i < _wave; i++) {
      weights[i] = math.exp(-(i - spot) * (i - spot) * 0.22);
      share += weights[i];
    }
    for (var i = 0; i < _wave; i++) {
      weights[i] /= share;
    }
    return weights;
  });

  static double _heardAt(Float64List weights, Float64List wave) {
    var found = 0.0;
    for (var i = 0; i < _wave; i++) {
      found += weights[i] * wave[i];
    }
    return found;
  }

  late double _px, _py, _pz, _shine, _red, _green, _blue;

  void lay(CoreMotion motion, Size size, {required double density, required double pixel, required double dot, Offset origin = Offset.zero}) {
    for (var lane = 0; lane < _lanes; lane++) {
      final near = _heardAt(_outward[lane], motion.wave);
      _sound[lane] = motion.inward < 0.001 ? near : _mix(near, _heardAt(_towards[lane], motion.wave), motion.inward);
    }
    final tilt = -0.50 + 0.05 * math.sin(motion.time * 0.31);
    final lean = 0.36 + 0.04 * math.sin(motion.time * 0.23);
    final (tiltSin, tiltCos) = (math.sin(tilt), math.cos(tilt));
    final (leanSin, leanCos) = (math.sin(lean), math.cos(lean));
    final half = size.width / 2;

    for (var i = 0; i < count; i++) {
      final angle = _seeds[i * 3];
      final chance = _seeds[i * 3 + 2];
      final star = i < _star;
      if (star) {
        _starPoint(motion, angle, _seeds[i * 3 + 1]);
      } else {
        _ringPoint(motion, angle, _seeds[i * 3 + 1].toInt());
      }
      if (motion.grow < 1) {
        final come = _smooth(chance * 0.45, 0.55 + chance * 0.45, motion.grow);
        final far = 2.4 + chance * 2;
        _px = _mix(_px * far + math.sin(chance * 91) * 0.5, _px, come);
        _py = _mix(_py * far + math.cos(chance * 57) * 0.5, _py, come);
        _pz = _mix(_pz * far + math.sin(chance * 33) * 0.5, _pz, come);
        _shine *= come;
      }
      final y = tiltCos * _py + tiltSin * _pz;
      final z = -tiltSin * _py + tiltCos * _pz;
      final flatX = leanCos * _px + leanSin * y;
      final flatY = -leanSin * _px + leanCos * y;
      final near = 1 / (1 - z * 0.34);
      final facing = _smooth(-0.6, 0.6, z);
      if (star) {
        _shine *= _mix(0.45, 1, _smooth(-0.2, 0.25, z));
      } else if (z < 0) {
        _shine *= _mix(0.12, 1, _smooth(0.22, 0.34, math.sqrt(flatX * flatX + flatY * flatY)));
      }
      final wide = math.max(pixel, size.width * (0.0052 + 0.0036 * facing) * near * (0.8 + chance * 0.5) * density);
      final scale = wide / dot;
      final at = i * 4;
      places[at] = scale;
      places[at + 1] = 0;
      places[at + 2] = origin.dx + half + flatX * near * 0.98 * half - wide / 2;
      places[at + 3] = origin.dy + half - flatY * near * 0.98 * half - wide / 2;
      final strength = (_shine * _mix(0.45, 1, facing)).clamp(0.0, 1.0);
      inks[i] = (strength * 255).toInt() << 24 | _part(_red) << 16 | _part(_green) << 8 | _part(_blue);
    }
  }

  static int _part(double value) => (value.clamp(0.0, 1.0) * 255).toInt();

  void _tint(double red, double green, double blue, double share) {
    _red = _mix(_red, red, share);
    _green = _mix(_green, green, share);
    _blue = _mix(_blue, blue, share);
  }

  void _starPoint(CoreMotion motion, double angle, double y) {
    final time = motion.time;
    final ring = math.sqrt(math.max(0, 1 - y * y));
    final spin = angle - (motion.turn * 1.6 + y * 0.9);
    final x = math.cos(spin) * ring;
    final z = math.sin(spin) * ring;
    final p = math.sin(3.1 * x + time * 0.9 + 1.7 * math.sin(2.3 * y + time * 0.6));
    final q = math.cos(2.6 * z - time * 0.7 + 1.4 * math.sin(2.9 * x - time * 0.5));
    final r = math.sin(4.2 * y + time * 0.8 + 1.2 * math.cos(2.2 * z + time * 0.4));
    final fold = p * q * 0.7 + r * 0.35;
    final body = 0.27 * (1 + 0.24 * fold) + motion.heard * (0.05 + 0.07 * fold.abs());
    _px = x * body;
    _py = y * body;
    _pz = z * body;
    _shine = 0.20 + 0.22 * _smooth(-0.4, 0.9, fold) + motion.heard * 0.25;
    _red = 0.07;
    _green = 0.22;
    _blue = 1;
    _tint(0.36, 0.86, 1, _smooth(-0.6, 0.8, fold));
    _tint(0.86, 0.96, 1, _smooth(0.35, 1, fold) * 0.7);
    if (motion.heat > 0.01) _tint(1, 0.62, 0.28, motion.heat * _smooth(-0.1, 0.7, -fold) * (0.35 + motion.heard));
  }

  void _ringPoint(CoreMotion motion, double angle, int index) {
    final time = motion.time;
    final turn = motion.turn;
    final gyro = motion.gyro;
    final lane = (index + 0.5) / _lanes;
    final sound = _sound[index];
    final r = _mix(0.44, 0.93, lane);
    final swing = angle + turn * (1.5 - lane * 0.8) + 1.9 * math.log(r + 0.4);
    final arms = 0.5 + 0.5 * math.sin(swing * 2 - lane * 7 + turn * 2);
    final ripple = math.sin(lane * 15 + 0.8 * math.sin(swing * 2) + (motion.inward * 2 - 1) * time * 6);
    final edge = _smooth(0, 0.10, lane) * (1 - _smooth(0.62, 1, lane));

    var flatShine = 0.0;
    if (gyro < 0.999) {
      final lift = 0.022 * math.sin(swing * 3 + time * 0.9 + lane * 9) + 0.016 * math.sin(swing * 5 - time * 1.3) + sound * 0.085 * ripple;
      _px = math.cos(swing) * r;
      _py = lift;
      _pz = math.sin(swing) * r;
      flatShine = edge * (0.16 + 0.50 * arms * arms);
    }
    _shine = flatShine;
    if (gyro > 0.001) {
      final band = (index % 3).toDouble();
      final own = angle + turn * (2.6 - band * 1.5) + band;
      final wide = 0.48 + band * 0.15 + 0.012 * math.sin(lane * 9 + own * 3);
      final x = math.cos(own) * wide;
      final y = (lane - 0.5) * 0.17 + 0.02 * math.sin(own * 4 + time * 2);
      final z = math.sin(own) * wide;
      final first = band * 1.1 + time * 0.35 * (1 - band);
      final second = band * 0.9 - time * 0.28;
      final turnedX = math.cos(first) * x + math.sin(first) * y;
      final turnedY = -math.sin(first) * x + math.cos(first) * y;
      final lastY = math.cos(second) * turnedY + math.sin(second) * z;
      final lastZ = -math.sin(second) * turnedY + math.cos(second) * z;
      final glow = 0.5 + 0.5 * math.sin(own - time * 1.5);
      final loopShine = (0.16 + 0.60 * glow * glow * glow) * (0.35 + 0.65 * math.sin(lane * math.pi));
      if (gyro >= 0.999) {
        _px = turnedX;
        _py = lastY;
        _pz = lastZ;
        _shine = loopShine;
      } else {
        _px = _mix(_px, turnedX, gyro);
        _py = _mix(_py, lastY, gyro);
        _pz = _mix(_pz, lastZ, gyro);
        _shine = _mix(flatShine, loopShine, gyro);
      }
    }

    final crest = 0.5 + 0.5 * ripple;
    _shine += sound * (0.12 + 0.55 * crest * crest) * edge * (1 - gyro);
    _red = 0.36;
    _green = 0.86;
    _blue = 1;
    _tint(0.07, 0.22, 1, _smooth(0, 0.75, lane));
    _tint(0.86, 0.96, 1, (sound * crest * 0.75 + (1 - _smooth(0, 0.16, lane)) * 0.4).clamp(0.0, 0.8));
    if (motion.heat > 0.01) _tint(1, 0.62, 0.28, motion.heat * _smooth(0.25, 0.9, sound * crest * (0.6 + arms)));
    if (motion.scan > 0.01) {
      final beam = math.pow(0.5 + 0.5 * math.cos(swing - time * 2.6), 16).toDouble();
      _shine = _mix(_shine, _shine * 0.55 + beam * 0.85 * edge, motion.scan);
      _tint(0.86, 0.96, 1, motion.scan * beam * 0.6);
    }
  }
}
