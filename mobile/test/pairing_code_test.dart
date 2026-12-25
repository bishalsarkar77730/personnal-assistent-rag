import 'package:flutter_test/flutter_test.dart';
import 'package:nova/core/pairing_code.dart';

void main() {
  final fingerprint = List.generate(32, (at) => at);
  final phoneNonce = List.generate(32, (at) => at + 32);

  test('first shared vector', () {
    final pcNonce = List.generate(32, (at) => at + 64);
    expect(pairingCode(fingerprint: fingerprint, phoneNonce: phoneNonce, pcNonce: pcNonce), '292114');
    expect(commitTo(phoneNonce), 'ctu3M2x2eAAj+D2kw1Xy7uqFczsT00d2l5F3kMEikIQ=');
  });

  test('second shared vector keeps leading zeros and reads the number as unsigned', () {
    final pcNonce = bytesOfHex('4604c5d20e55123a9b70979c71b7aad47658ee6547c1384e1c9459523d790df6');
    final code = pairingCode(fingerprint: fingerprint, phoneNonce: phoneNonce, pcNonce: pcNonce);
    expect(code, '000134');
    expect(spacedCode(code), '000 134');
  });

  test('a different certificate gives a different code', () {
    final pcNonce = List.generate(32, (at) => at + 64);
    final other = [...fingerprint]..[0] = 1;
    expect(pairingCode(fingerprint: other, phoneNonce: phoneNonce, pcNonce: pcNonce), isNot('292114'));
  });

  test('fingerprints compare exactly', () {
    expect(sameFingerprint('ab' * 32, 'ab' * 32), isTrue);
    expect(sameFingerprint('ab' * 32, '${'ab' * 31}ac'), isFalse);
    expect(sameFingerprint('', ''), isFalse);
    expect(hexOf(bytesOfHex('00ff10')), '00ff10');
  });

  test('device ids are version 4 uuids and nonces differ', () {
    expect(newDeviceId(), matches(RegExp(r'^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$')));
    expect(randomBytes(32), isNot(randomBytes(32)));
  });
}
