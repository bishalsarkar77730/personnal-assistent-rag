import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import '../core/address.dart';
import '../core/json.dart';
import '../core/pairing_code.dart';

class CertificateChanged implements Exception {
  const CertificateChanged();
}

class Unreachable implements Exception {
  const Unreachable([this.answered = false]);

  final bool answered;
}

class Wire {
  Wire._(this._socket, this.fingerprint, this.address) {
    _socket.pingInterval = const Duration(seconds: 15);
    _listening = _socket.listen(_received, onError: (Object _) => close(), onDone: _finished, cancelOnError: false);
  }

  final WebSocket _socket;
  final String fingerprint;
  final Address address;
  late final StreamSubscription<Object?> _listening;
  final _early = <String>[];
  void Function(String frame)? _onFrame;
  void Function(Uint8List picture)? _onPicture;
  void Function()? _onClosed;
  bool _closed = false;

  bool get isOpen => !_closed && _socket.readyState == WebSocket.open;

  static Future<Wire> open(Address address, {String? pinned, Duration patience = const Duration(seconds: 6)}) async {
    String? seen;
    var refused = false;
    var reached = false;
    final client = HttpClient(context: SecurityContext(withTrustedRoots: false))
      ..connectionTimeout = patience
      ..findProxy = (_) => 'DIRECT';

    bool accepts(X509Certificate certificate) {
      final fingerprint = fingerprintOf(certificate.der);
      if (pinned == null || sameFingerprint(fingerprint, pinned)) return true;
      refused = true;
      return false;
    }

    client.connectionFactory = (_, _, _) async {
      final task = await SecureSocket.startConnect(
        address.host,
        address.port,
        context: SecurityContext(withTrustedRoots: false),
        onBadCertificate: (certificate) {
          reached = true;
          return accepts(certificate);
        },
      );
      final checked = task.socket.then<Socket>((socket) {
        final certificate = socket.peerCertificate;
        if (certificate == null || !accepts(certificate)) {
          socket.destroy();
          throw const CertificateChanged();
        }
        seen = fingerprintOf(certificate.der);
        return socket;
      });
      return ConnectionTask.fromSocket(checked, task.cancel);
    };

    try {
      final socket = await WebSocket.connect(
        Uri(scheme: 'wss', host: address.host, port: address.port, path: '/nova').toString(),
        compression: CompressionOptions.compressionOff,
        customClient: client,
      ).timeout(patience);
      final fingerprint = seen;
      if (fingerprint == null || (pinned != null && !sameFingerprint(fingerprint, pinned))) {
        await socket.close();
        throw const CertificateChanged();
      }
      return Wire._(socket, fingerprint, address);
    } on CertificateChanged {
      rethrow;
    } on Exception {
      client.close(force: true);
      if (refused) throw const CertificateChanged();
      throw Unreachable(reached);
    }
  }

  void attach({required void Function(String frame) onFrame, required void Function() onClosed, void Function(Uint8List picture)? onPicture}) {
    _onFrame = onFrame;
    _onPicture = onPicture;
    _onClosed = onClosed;
    final waiting = [..._early];
    _early.clear();
    for (final frame in waiting) {
      _onFrame?.call(frame);
    }
    if (_closed) scheduleMicrotask(() => _onClosed?.call());
  }

  void detach() {
    _onFrame = null;
    _onPicture = null;
    _onClosed = null;
  }

  bool send(Json message) {
    if (!isOpen) return false;
    try {
      _socket.add(jsonEncode(message));
      return true;
    } on Object {
      close();
      return false;
    }
  }

  void close() {
    if (_closed) return;
    _closed = true;
    unawaited(_listening.cancel());
    unawaited(_socket.close().timeout(const Duration(seconds: 2), onTimeout: () {}).catchError((Object _) {}));
    _onClosed?.call();
  }

  void _received(Object? data) {
    if (_closed) return;
    if (data is Uint8List) return _onPicture?.call(data);
    if (data is! String) return;
    final handler = _onFrame;
    if (handler == null) {
      _early.add(data);
    } else {
      handler(data);
    }
  }

  void _finished() {
    if (_closed) return;
    _closed = true;
    _onClosed?.call();
  }
}
