import 'dart:io';

const defaultPort = 47600;

class Address {
  const Address(this.host, this.port);

  final String host;
  final int port;

  bool get isOverlay {
    final parts = host.split('.');
    if (parts.length != 4 || parts[0] != '100') return false;
    final second = int.tryParse(parts[1]) ?? 0;
    return second >= 64 && second <= 127;
  }

  @override
  bool operator ==(Object other) => other is Address && other.host == host && other.port == port;

  @override
  int get hashCode => Object.hash(host, port);

  @override
  String toString() {
    final shown = host.contains(':') ? '[$host]' : host;
    return port == defaultPort ? shown : '$shown:$port';
  }
}

enum AddressProblem { unreadable, outside }

class AddressInput {
  const AddressInput.good(Address this.address, {this.portGiven = false}) : problem = null;
  const AddressInput.bad(AddressProblem this.problem) : address = null, portGiven = false;

  final Address? address;
  final AddressProblem? problem;
  final bool portGiven;
}

AddressInput readAddress(String typed) {
  var text = typed.trim().replaceFirst(RegExp(r'^(wss?|https?)://', caseSensitive: false), '');
  final slash = text.indexOf('/');
  if (slash >= 0) text = text.substring(0, slash);

  var host = text;
  String? portText;
  final bracketed = RegExp(r'^\[([^\]]+)\](?::(\d+))?$').firstMatch(text);
  if (bracketed != null) {
    host = bracketed[1]!;
    portText = bracketed[2];
  } else if (':'.allMatches(text).length == 1) {
    final parts = text.split(':');
    host = parts[0].trim();
    portText = parts[1].trim();
  }

  final parsed = InternetAddress.tryParse(host);
  final port = portText == null ? defaultPort : int.tryParse(portText);
  if (parsed == null || port == null || port < 1 || port > 65535) {
    return const AddressInput.bad(AddressProblem.unreadable);
  }
  if (!isPrivate(parsed)) return const AddressInput.bad(AddressProblem.outside);
  return AddressInput.good(Address(parsed.address, port), portGiven: portText != null);
}

bool isPrivate(InternetAddress address) {
  final raw = address.rawAddress;
  if (raw.length == 4) {
    return raw[0] == 10 ||
        raw[0] == 127 ||
        (raw[0] == 172 && raw[1] >= 16 && raw[1] <= 31) ||
        (raw[0] == 192 && raw[1] == 168) ||
        (raw[0] == 169 && raw[1] == 254) ||
        (raw[0] == 100 && raw[1] >= 64 && raw[1] <= 127);
  }
  return (raw[0] & 0xfe) == 0xfc || (raw[0] == 0xfe && (raw[1] & 0xc0) == 0x80) || address.isLoopback;
}
