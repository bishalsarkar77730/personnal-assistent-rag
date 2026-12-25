import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:nova/core/address.dart';
import 'package:nova/core/conversation.dart';
import 'package:nova/core/pairing_code.dart';
import 'package:nova/link/discovery.dart';
import 'package:nova/link/link.dart';
import 'package:nova/link/pairing.dart';
import 'package:nova/link/wire.dart';
import 'package:nova/state/nova.dart';

import 'support/fake_pc.dart';
import 'support/fakes.dart';

Future<void> until(bool Function() ready) async {
  final limit = DateTime.now().add(const Duration(seconds: 12));
  while (!ready()) {
    if (DateTime.now().isAfter(limit)) fail('waited too long');
    await Future<void>.delayed(const Duration(milliseconds: 15));
  }
}

Future<String> fingerprintAt(FakePc pc) async {
  final wire = await Wire.open(Address('127.0.0.1', pc.port));
  wire.close();
  return wire.fingerprint;
}

void main() {
  test('accepts only the pinned certificate', () async {
    final first = await FakePc.start('first');
    final second = await FakePc.start('second');
    final fingerprint = await fingerprintAt(first);
    expect(fingerprint, hasLength(64));
    final wire = await Wire.open(Address('127.0.0.1', first.port), pinned: fingerprint);
    expect(wire.isOpen, isTrue);
    wire.close();
    await expectLater(Wire.open(Address('127.0.0.1', second.port), pinned: fingerprint), throwsA(isA<CertificateChanged>()));
    expect(second.sockets, isEmpty);
    await first.stop();
    await second.stop();
    await expectLater(Wire.open(Address('127.0.0.1', first.port), pinned: fingerprint), throwsA(isA<Unreachable>()));
  });

  test('pairs, keeps the key, and talks on the same connection', () async {
    final pc = await FakePc.start('first');
    final fingerprint = await fingerprintAt(pc);
    final pcNonce = List.filled(32, 9);
    String? commit;
    String? pcCode;
    pc.onFrame = (socket, frame) {
      switch (frame['t']) {
        case 'pair':
          commit = frame['commit']! as String;
          socket.add(jsonEncode({'t': 'pair_nonce', 'nonce': base64.encode(pcNonce)}));
        case 'pair_reveal':
          final nonce = base64.decode(frame['nonce']! as String);
          expect(commitTo(nonce), commit);
          pcCode = pairingCode(fingerprint: bytesOfHex(fingerprint), phoneNonce: nonce, pcNonce: pcNonce);
          Timer(const Duration(milliseconds: 100), () {
            socket
              ..add(jsonEncode({'t': 'paired', 'token': base64.encode(List.filled(32, 7)), 'id': 'pc-1', 'name': 'Desk'}))
              ..add(welcomeText());
          });
        case 'say':
          socket.add(
            jsonEncode({
              't': 'event',
              'event': {
                'type': 'message',
                'message': {'id': 1, 'role': 'user', 'text': frame['text']},
              },
            }),
          );
      }
    };
    final phone = FakePhone();
    final nova = Nova(phone: phone, finder: FakeFinder());
    final codes = <String>{};
    nova.addListener(() {
      if (nova.pairingStep case PairingCompare(:final code)) codes.add(code);
    });
    await nova.begin();
    expect(nova.stage, Stage.finding);
    unawaited(nova.pair(FoundPc(id: 'pc-1', name: 'Desk', address: Address('127.0.0.1', pc.port))));
    await until(() => nova.online);
    expect(codes, {pcCode});
    expect(pc.sockets, hasLength(2));
    expect(jsonDecode(phone.secrets['pc']!), containsPair('fp', fingerprint));
    nova.say('volume kam karo');
    expect(nova.talk.own.single.delivery, Delivery.sending);
    await until(() => nova.talk.own.isEmpty);
    expect(nova.talk.messages.single.text, 'volume kam karo');
    nova.dispose();
    await pc.stop();
  });

  test('reconnects by itself, resends nothing, and refuses a changed certificate', () async {
    var pc = await FakePc.start('first');
    final port = pc.port;
    final fingerprint = await fingerprintAt(pc);
    void greet(FakePc pc) => pc.onFrame = (socket, frame) {
      if (frame['t'] == 'hello') socket.add(welcomeText());
    };
    greet(pc);
    final nova = Nova(
      phone: FakePhone(pcHost: '127.0.0.1', pcPort: port, fingerprint: fingerprint),
      finder: FakeFinder(),
    );
    await nova.begin();
    await until(() => nova.online);
    await pc.stop();
    await until(() => nova.status == LinkStatus.unreachable);
    nova.say('lock karo');
    expect(nova.talk.own.single.delivery, Delivery.notSent);

    pc = await FakePc.start('first', port: port);
    greet(pc);
    await until(() => nova.online);
    await Future<void>.delayed(const Duration(milliseconds: 200));
    expect(pc.frames.map((frame) => frame['t']), ['hello']);
    expect(nova.talk.own.single.delivery, Delivery.notSent);
    await pc.stop();

    pc = await FakePc.start('second', port: port);
    await until(() => nova.status == LinkStatus.certificateChanged);
    expect(pc.frames, isEmpty);
    nova.dispose();
    await pc.stop();
  });

  test('being removed on the PC deletes the key and says so', () async {
    final pc = await FakePc.start('first');
    final fingerprint = await fingerprintAt(pc);
    pc.onFrame = (socket, frame) => socket.add('{"t":"denied","reason":"unknown"}');
    final phone = FakePhone(pcHost: '127.0.0.1', pcPort: pc.port, fingerprint: fingerprint);
    final nova = Nova(phone: phone, finder: FakeFinder());
    await nova.begin();
    await until(() => nova.stage == Stage.finding);
    expect(phone.secrets, isEmpty);
    expect(nova.farewell!.title, 'BISHAL-DESKTOP removed this phone');
    nova.dispose();
    await pc.stop();
  });

  test('follows a PC that moved to another address', () async {
    final pc = await FakePc.start('first');
    final fingerprint = await fingerprintAt(pc);
    pc.onFrame = (socket, frame) => socket.add(welcomeText());
    final gone = await FakePc.start('second');
    final phone = FakePhone(pcHost: '127.0.0.1', pcPort: gone.port, fingerprint: fingerprint);
    final nova = Nova(
      phone: phone,
      finder: FakeFinder([FoundPc(id: 'pc-1', name: 'x', address: Address('127.0.0.1', pc.port))]),
    );
    await nova.begin();
    await until(() => nova.online);
    expect(jsonDecode(phone.secrets['pc']!), containsPair('port', pc.port));
    expect(gone.frames, isEmpty);
    nova.dispose();
    await pc.stop();
    await gone.stop();
  });
}
