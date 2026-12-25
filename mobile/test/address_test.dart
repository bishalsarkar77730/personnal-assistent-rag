import 'package:flutter_test/flutter_test.dart';
import 'package:nova/core/address.dart';

void main() {
  test('reads plain and decorated addresses', () {
    expect(readAddress(' 192.168.1.5 ').address, const Address('192.168.1.5', 47600));
    expect(readAddress('10.0.0.4:47603').address, const Address('10.0.0.4', 47603));
    expect(readAddress('10.0.0.4:47603').portGiven, isTrue);
    expect(readAddress('wss://172.20.0.9:47601/nova').address, const Address('172.20.0.9', 47601));
    expect(readAddress('[fe80::1]:47602').address, const Address('fe80::1', 47602));
    expect(readAddress('fd00::12').address, const Address('fd00::12', 47600));
  });

  test('says what is wrong', () {
    for (final text in ['', 'my pc', '192.168.1', '192.168.1.5:99999', '192.168.1.5:abc', '300.1.1.1']) {
      expect(readAddress(text).problem, AddressProblem.unreadable, reason: text);
    }
    for (final text in ['8.8.8.8', '172.32.0.1', '2001:db8::1', '100.128.0.1']) {
      expect(readAddress(text).problem, AddressProblem.outside, reason: text);
    }
  });

  test('knows overlay addresses', () {
    expect(const Address('100.101.2.3', 47600).isOverlay, isTrue);
    expect(const Address('192.168.1.5', 47600).isOverlay, isFalse);
    expect('${const Address('fe80::1', 47601)}', '[fe80::1]:47601');
    expect('${const Address('192.168.1.5', 47600)}', '192.168.1.5');
  });
}
