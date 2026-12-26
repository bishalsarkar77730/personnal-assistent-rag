import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:nova/core/address.dart';
import 'package:nova/core/conversation.dart';
import 'package:nova/core/pairing_code.dart';
import 'package:nova/link/discovery.dart';
import 'package:nova/link/link.dart';
import 'package:nova/link/pairing.dart';
import 'package:nova/link/wire.dart';
import 'package:nova/platform/phone.dart';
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

  test('talks to one PC at a time and keeps the others', () async {
    final first = await FakePc.start('first');
    final second = await FakePc.start('second');
    final prints = [await fingerprintAt(first), await fingerprintAt(second)];
    var removed = false;
    first.onFrame = (socket, frame) {
      if (frame['t'] == 'hello') socket.add(welcomeText());
    };
    second.onFrame = (socket, frame) {
      if (frame['t'] == 'hello') socket.add(removed ? '{"t":"denied","reason":"unknown"}' : welcomeText().replaceAll('BISHAL-DESKTOP', 'Office'));
    };
    final phone = FakePhone(pcHost: '127.0.0.1', pcPort: first.port, fingerprint: prints[0])
      ..secrets['pcs'] = jsonEncode([
        {'id': 'pc-2', 'name': 'Office', 'host': '127.0.0.1', 'port': second.port, 'fp': prints[1], 'token': 'b3RoZXI='},
      ]);
    final nova = Nova(phone: phone, finder: FakeFinder());
    await nova.begin();
    await until(() => nova.online);
    final [home, office] = nova.pcs;
    nova.say('for home');
    await until(() => first.frames.length == 2);

    nova.switchTo(office);
    expect(nova.online, isFalse);
    expect(nova.talk.own, isEmpty);
    await until(() => nova.online);
    nova.say('for the office');
    await until(() => second.frames.length == 2);
    expect(second.frames.map((frame) => frame['token'] ?? frame['text']), ['b3RoZXI=', 'for the office']);
    expect(first.frames, hasLength(2));
    await until(() => first.sockets.last.readyState != WebSocket.open);

    nova.switchTo(home);
    await until(() => nova.online);
    removed = true;
    nova.switchTo(office);
    await until(() => nova.stage == Stage.choosing);
    expect(nova.farewell!.title, 'Office removed this phone');
    expect(nova.pcs.single.name, 'BISHAL-DESKTOP');
    expect(jsonDecode(phone.secrets['pcs']!), hasLength(1));

    final again = Nova(phone: phone, finder: FakeFinder());
    await again.begin();
    expect(again.stage, Stage.choosing);
    again.switchTo(again.pcs.single);
    await until(() => again.online);
    nova.dispose();
    again.dispose();
    await first.stop();
    await second.stop();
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

  test('asks the PC to keep its ears closed while this phone listens or reads aloud', () async {
    final pc = await FakePc.start('first');
    final fingerprint = await fingerprintAt(pc);
    pc.onFrame = (socket, frame) {
      if (frame['t'] == 'hello') socket.add(welcomeText());
    };
    final phone = FakePhone(pcHost: '127.0.0.1', pcPort: pc.port, fingerprint: fingerprint);
    final nova = Nova(phone: phone, finder: FakeFinder());
    await nova.begin();
    await until(() => nova.online);
    List<Object?> rests() => [
      for (final frame in pc.frames)
        if (frame['t'] == 'rest') frame['ms'],
    ];
    await nova.speak();
    await until(() => rests().length == 1);
    nova.cancelListening();
    await until(() => rests().length == 2);
    phone.voiceEvents.add(VoiceEvent.speaking);
    phone.voiceEvents.add(VoiceEvent.quiet);
    await until(() => rests().length == 4);
    expect(rests(), [60000, 1500, 60000, 1500]);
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

  test('reaches the PC from anywhere through the address it learned at home', () async {
    final (home, away) = ('192.168.1.5', '100.101.102.103');
    final pc = await FakePc.start('first');
    final fingerprint = await fingerprintAt(pc);
    pc.onFrame = (socket, frame) {
      if (frame['t'] == 'hello') socket.add(welcomeText(addresses: [home, away]));
    };
    var atHome = true;
    final dialled = <(String, Duration)>[];
    Future<Wire> dial(Address address, {String? pinned, Duration patience = Duration.zero}) {
      dialled.add((address.host, patience));
      expect((address.port, pinned), (pc.port, fingerprint));
      if (address.host == home && !atHome) throw const Unreachable();
      return Wire.open(Address('127.0.0.1', pc.port), pinned: pinned, patience: patience);
    }

    final phone = FakePhone(pcHost: home, pcPort: pc.port, fingerprint: fingerprint);
    final nova = Nova(phone: phone, finder: FakeFinder(), dial: dial);
    await nova.begin();
    await until(() => nova.online);
    expect(dialled, [(home, const Duration(seconds: 6))]);
    expect(jsonDecode(phone.secrets['pc']!), allOf(containsPair('host', home), containsPair('away', away)));

    atHome = false;
    dialled.clear();
    await pc.sockets.last.close();
    await until(() => !nova.online);
    await until(() => nova.online);
    expect(dialled, [(home, const Duration(milliseconds: 2500)), (away, const Duration(seconds: 6))]);
    expect(jsonDecode(phone.secrets['pc']!), allOf(containsPair('host', home), containsPair('away', away)));

    dialled.clear();
    phone.networkEvents.add(false);
    expect(nova.online, isFalse);
    expect(nova.onTheRoad, isTrue);
    await until(() => nova.online);
    expect(dialled.map((one) => one.$1), [away]);
    nova.dispose();

    dialled.clear();
    final later = Nova(phone: phone, finder: FakeFinder(), dial: dial);
    await later.begin();
    await until(() => later.online);
    expect(dialled.map((one) => one.$1), [home, away]);
    later.dispose();
    await pc.stop();
  });
}
