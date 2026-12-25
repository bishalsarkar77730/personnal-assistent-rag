import 'dart:async';

import '../core/address.dart';
import '../core/frames.dart';
import '../core/json.dart';
import '../core/models.dart';
import 'discovery.dart';
import 'wire.dart';

typedef Dial = Future<Wire> Function(Address address, {String? pinned});

enum LinkStatus { resting, connecting, online, unreachable, noNetwork, certificateChanged, wrongVersion, removed }

const waitsBetweenTries = [
  Duration(milliseconds: 500),
  Duration(seconds: 1),
  Duration(seconds: 2),
  Duration(seconds: 4),
  Duration(seconds: 8),
  Duration(seconds: 15),
];

class Link {
  Link({
    required this._pc,
    required this.deviceId,
    required this.finder,
    required this.onStatus,
    required this.onFrame,
    required this.onMoved,
    this.dial = Wire.open,
    this.beforeDial,
    this.welcomePatience = const Duration(seconds: 10),
  });

  final String deviceId;
  final PcFinder finder;
  final void Function(LinkStatus status) onStatus;
  final void Function(Frame frame) onFrame;
  final void Function(PairedPc pc) onMoved;
  final Dial dial;
  final Future<void> Function(Address address)? beforeDial;
  final Duration welcomePatience;

  PairedPc _pc;
  Wire? _wire;
  Timer? _again;
  Timer? _welcomeLimit;
  int _failures = 0;
  int _turn = 0;
  LinkStatus _status = LinkStatus.resting;
  bool _hasNetwork = true;

  PairedPc get pc => _pc;
  LinkStatus get status => _status;
  bool get online => _status == LinkStatus.online;

  void adopt(Wire wire) {
    _turn++;
    _say(LinkStatus.connecting);
    _take(wire, greet: false);
  }

  void start() {
    if (_status == LinkStatus.online || _status == LinkStatus.connecting) return;
    _failures = 0;
    unawaited(_try());
  }

  void rest() {
    _drop();
    _say(LinkStatus.resting);
  }

  void networkChanged(bool available) {
    _hasNetwork = available;
    if (_status == LinkStatus.resting || _finalStatus) return;
    if (available) {
      if (_status != LinkStatus.online) {
        _drop();
        _failures = 0;
        unawaited(_try());
      }
    } else {
      _drop();
      _failed(LinkStatus.noNetwork);
    }
  }

  bool send(Json message) => online && (_wire?.send(message) ?? false);

  bool get _finalStatus => _status == LinkStatus.removed || _status == LinkStatus.certificateChanged || _status == LinkStatus.wrongVersion;

  void _say(LinkStatus status) {
    if (_status == status) return;
    _status = status;
    onStatus(status);
  }

  void _drop() {
    _turn++;
    _again?.cancel();
    _welcomeLimit?.cancel();
    final wire = _wire;
    _wire = null;
    wire?.detach();
    wire?.close();
  }

  Future<void> _try() async {
    _again?.cancel();
    final turn = ++_turn;
    if (_failures == 0) _say(LinkStatus.connecting);

    var changed = false;
    final first = Address(_pc.host, _pc.port);
    try {
      final wire = await _open(first);
      return turn == _turn ? _take(wire, greet: true) : wire.close();
    } on CertificateChanged {
      changed = true;
    } on Unreachable {
      changed = false;
    }
    if (turn != _turn) return;

    final heard = await _locate();
    if (turn != _turn) return;
    if (heard != null && heard.address != first) {
      try {
        final wire = await _open(heard.address);
        if (turn != _turn) return wire.close();
        _remember(_pc.moved(host: heard.address.host, port: heard.address.port));
        return _take(wire, greet: true);
      } on CertificateChanged {
        changed = true;
      } on Unreachable {
        changed = false;
      }
      if (turn != _turn) return;
    }
    if (changed) return _say(LinkStatus.certificateChanged);
    _failed(_hasNetwork ? LinkStatus.unreachable : LinkStatus.noNetwork);
  }

  Future<Wire> _open(Address address) async {
    await beforeDial?.call(address);
    return dial(address, pinned: _pc.fingerprint);
  }

  Future<FoundPc?> _locate() async {
    try {
      await for (final found in finder.search(also: [_pc.host], lasting: const Duration(milliseconds: 1500))) {
        if (found.id == _pc.id) return found;
      }
    } on Exception {
      return null;
    }
    return null;
  }

  void _take(Wire wire, {required bool greet}) {
    _wire = wire;
    _welcomeLimit?.cancel();
    _welcomeLimit = Timer(welcomePatience, () {
      _drop();
      _failed(LinkStatus.unreachable);
    });
    wire.attach(
      onFrame: (text) => _received(wire, text),
      onClosed: () {
        if (_wire != wire) return;
        _drop();
        _failed(LinkStatus.unreachable);
      },
    );
    if (greet) wire.send(Outgoing.hello(device: deviceId, token: _pc.token));
  }

  void _received(Wire wire, String text) {
    if (_wire != wire) return;
    final frame = readFrame(text);
    switch (frame) {
      case null:
        return;
      case Welcome(:final name):
        _welcomeLimit?.cancel();
        _failures = 0;
        if (name != _pc.name) _remember(_pc.moved(name: name));
        onFrame(frame);
        _say(LinkStatus.online);
      case Denied(:final reason):
        _drop();
        switch (reason) {
          case Denial.unknown:
            _say(LinkStatus.removed);
          case Denial.version:
            _say(LinkStatus.wrongVersion);
          default:
            _failed(LinkStatus.unreachable);
        }
      default:
        if (online) onFrame(frame);
    }
  }

  void _remember(PairedPc pc) {
    _pc = pc;
    onMoved(pc);
  }

  void _failed(LinkStatus status) {
    _say(status);
    final wait = waitsBetweenTries[_failures.clamp(0, waitsBetweenTries.length - 1)];
    _failures++;
    _again?.cancel();
    _again = Timer(wait, () => unawaited(_try()));
  }
}
