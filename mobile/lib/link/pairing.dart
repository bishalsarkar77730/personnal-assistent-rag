import 'dart:async';

import '../core/address.dart';
import '../core/frames.dart';
import '../core/models.dart';
import '../core/pairing_code.dart';
import 'link.dart';
import 'wire.dart';

enum PairingFailure { unreachable, dropped, denied }

sealed class PairingStep {
  const PairingStep();
}

class PairingConnecting extends PairingStep {
  const PairingConnecting();
}

class PairingCompare extends PairingStep {
  const PairingCompare(this.code);
  final String code;
}

class PairingFailed extends PairingStep {
  const PairingFailed(this.failure, [this.denial]);
  final PairingFailure failure;
  final Denial? denial;
}

class PairingDone extends PairingStep {
  const PairingDone(this.pc, this.wire);
  final PairedPc pc;
  final Wire wire;
}

class Pairing {
  Pairing({
    required this.address,
    required this.deviceId,
    required this.deviceName,
    required this.onStep,
    this.dial = Wire.open,
    this.replyPatience = const Duration(seconds: 12),
    this.answerPatience = const Duration(seconds: 100),
  });

  final Address address;
  final String deviceId;
  final String deviceName;
  final void Function(PairingStep step) onStep;
  final Dial dial;
  final Duration replyPatience;
  final Duration answerPatience;

  final _nonce = randomBytes(32);
  Wire? _wire;
  Timer? _limit;
  bool _over = false;
  bool _revealed = false;

  Future<void> start() async {
    onStep(const PairingConnecting());
    final Wire wire;
    try {
      wire = await dial(address);
    } on Exception {
      return _fail(PairingFailure.unreachable);
    }
    if (_over) return wire.close();
    _wire = wire;
    wire.attach(onFrame: _received, onClosed: () => _fail(PairingFailure.dropped));
    wire.send(Outgoing.pair(device: deviceId, name: deviceName, commit: commitTo(_nonce)));
    _limit = Timer(replyPatience, () => _fail(PairingFailure.dropped));
  }

  void cancel() {
    if (_over) return;
    _over = true;
    _limit?.cancel();
    _wire?.close();
  }

  void _received(String text) {
    final wire = _wire;
    if (_over || wire == null) return;
    switch (readFrame(text)) {
      case PairNonce(:final nonce) when !_revealed:
        _revealed = true;
        wire.send(Outgoing.reveal(_nonce));
        _limit?.cancel();
        _limit = Timer(answerPatience, () => _fail(PairingFailure.denied, Denial.timeout));
        onStep(PairingCompare(pairingCode(fingerprint: bytesOfHex(wire.fingerprint), phoneNonce: _nonce, pcNonce: nonce)));
      case Paired(:final token, :final id, :final name) when _revealed:
        _over = true;
        _limit?.cancel();
        wire.detach();
        onStep(
          PairingDone(
            PairedPc(id: id, name: name, host: wire.address.host, port: wire.address.port, fingerprint: wire.fingerprint, token: token),
            wire,
          ),
        );
      case Denied(:final reason):
        _fail(PairingFailure.denied, reason);
      default:
        return;
    }
  }

  void _fail(PairingFailure failure, [Denial? denial]) {
    if (_over) return;
    _over = true;
    _limit?.cancel();
    _wire?.close();
    onStep(PairingFailed(failure, denial));
  }
}
