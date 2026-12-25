import 'dart:async';
import 'dart:convert';
import 'dart:io';

import '../core/address.dart';
import '../core/json.dart';
import '../platform/phone.dart';

class FoundPc {
  const FoundPc({required this.id, required this.name, required this.address});

  final String id;
  final String name;
  final Address address;
}

FoundPc? readFoundPc(List<int> data, String sender) {
  if (data.length > 1024) return null;
  try {
    final json = asJson(jsonDecode(utf8.decode(data)));
    final id = asTextOrNull(json?['id']);
    final port = asInt(json?['port']);
    if (json == null || json['nova'] != 1 || id == null || port == null || port < 1 || port > 65535) return null;
    return FoundPc(id: id, name: tidyName(json['name'], sender), address: Address(sender, port));
  } on FormatException {
    return null;
  }
}

abstract interface class PcFinder {
  Stream<FoundPc> search({List<String> also, Duration lasting});
}

class Discovery implements PcFinder {
  const Discovery(this._phone);

  final Phone _phone;

  static final _question = ascii.encode('NOVA?1');
  static const _askAgain = [0, 350, 900, 1800, 3000];

  @override
  Stream<FoundPc> search({List<String> also = const [], Duration lasting = const Duration(seconds: 4)}) {
    late final StreamController<FoundPc> results;
    RawDatagramSocket? socket;
    final timers = <Timer>[];

    void stop() {
      for (final timer in timers) {
        timer.cancel();
      }
      socket?.close();
      socket = null;
      if (!results.isClosed) unawaited(results.close());
    }

    Future<void> begin() async {
      final targets = {'255.255.255.255', ...await _phone.broadcasts(), ...also};
      final RawDatagramSocket open;
      try {
        open = await RawDatagramSocket.bind(InternetAddress.anyIPv4, 0);
      } on SocketException {
        return stop();
      }
      if (results.isClosed) return open.close();
      socket = open;
      open.broadcastEnabled = true;
      open.listen(
        (event) {
          if (event != RawSocketEvent.read) return;
          final packet = open.receive();
          if (packet == null || results.isClosed) return;
          final pc = isPrivate(packet.address) ? readFoundPc(packet.data, packet.address.address) : null;
          if (pc != null) results.add(pc);
        },
        onError: (Object _) {},
        onDone: stop,
      );
      for (final wait in _askAgain) {
        timers.add(Timer(Duration(milliseconds: wait), () => _ask(open, targets)));
      }
      timers.add(Timer(lasting, stop));
    }

    results = StreamController<FoundPc>(onListen: () => unawaited(begin()), onCancel: stop);
    return results.stream;
  }

  void _ask(RawDatagramSocket socket, Iterable<String> targets) {
    for (final target in targets) {
      final address = InternetAddress.tryParse(target);
      if (address == null || address.type != InternetAddressType.IPv4) continue;
      try {
        socket.send(_question, address, defaultPort);
      } on SocketException {
        continue;
      }
    }
  }
}
