import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';

Uint8List randomBytes(int count) {
  final source = Random.secure();
  return Uint8List.fromList(List.generate(count, (_) => source.nextInt(256)));
}

String commitTo(List<int> nonce) => base64.encode(sha256.convert(nonce).bytes);

String fingerprintOf(List<int> der) => hexOf(sha256.convert(der).bytes);

String hexOf(List<int> bytes) => bytes.map((byte) => byte.toRadixString(16).padLeft(2, '0')).join();

Uint8List bytesOfHex(String hex) =>
    Uint8List.fromList([for (var at = 0; at + 1 < hex.length; at += 2) int.parse(hex.substring(at, at + 2), radix: 16)]);

String pairingCode({required List<int> fingerprint, required List<int> phoneNonce, required List<int> pcNonce}) {
  final digest = sha256.convert([...ascii.encode('nova-pair-v1'), ...fingerprint, ...phoneNonce, ...pcNonce]).bytes;
  final number = ByteData.sublistView(Uint8List.fromList(digest)).getUint32(0);
  return (number % 1000000).toString().padLeft(6, '0');
}

String spacedCode(String code) => '${code.substring(0, 3)} ${code.substring(3)}';

bool sameFingerprint(String a, String b) {
  if (a.length != b.length || a.isEmpty) return false;
  var difference = 0;
  for (var at = 0; at < a.length; at++) {
    difference |= a.codeUnitAt(at) ^ b.codeUnitAt(at);
  }
  return difference == 0;
}

String newDeviceId() {
  final bytes = randomBytes(16);
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  final hex = hexOf(bytes);
  return [hex.substring(0, 8), hex.substring(8, 12), hex.substring(12, 16), hex.substring(16, 20), hex.substring(20)].join('-');
}
