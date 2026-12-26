import 'dart:convert';

import 'package:flutter/services.dart';

import '../core/json.dart';
import '../core/models.dart';
import '../core/pairing_code.dart';
import 'phone.dart';

enum SpeechLanguage {
  both('auto', 'Auto', 'Hindi and English'),
  english('en-IN', 'English', 'English (India)'),
  hindi('hi-IN', 'Hindi', 'Hindi');

  const SpeechLanguage(this.tag, this.short, this.full);

  final String tag;
  final String short;
  final String full;
}

class DamagedStore implements Exception {
  const DamagedStore();
}

class Store {
  const Store(this._phone);

  final Phone _phone;

  static const _pc = 'pc';
  static const _pcs = 'pcs';
  static const _device = 'device';
  static const _language = 'language';
  static const _readAloud = 'read_aloud';

  Future<String> deviceId() async {
    final known = await _phone.readPlain(_device);
    if (known != null && known.length == 36) return known;
    final fresh = newDeviceId();
    await _phone.writePlain(_device, fresh);
    return fresh;
  }

  Future<PairedPc?> pc() async {
    final String? text;
    try {
      text = await _phone.readSecret(_pc);
    } on PlatformException {
      throw const DamagedStore();
    }
    if (text == null) return null;
    try {
      final pc = PairedPc.read(asJson(jsonDecode(text)));
      if (pc != null) return pc;
    } on FormatException {
      throw const DamagedStore();
    }
    throw const DamagedStore();
  }

  Future<List<PairedPc>> pcs() async {
    try {
      final text = await _phone.readSecret(_pcs);
      if (text == null) return const [];
      return [for (final entry in asList(jsonDecode(text))) ?PairedPc.read(entry)];
    } on PlatformException {
      return const [];
    } on FormatException {
      return const [];
    }
  }

  Future<void> savePcs(List<PairedPc> pcs) =>
      pcs.isEmpty ? _phone.eraseSecret(_pcs) : _phone.writeSecret(_pcs, jsonEncode([for (final pc in pcs) pc.toJson()]));

  Future<void> savePc(PairedPc pc) => _phone.writeSecret(_pc, jsonEncode(pc.toJson()));

  Future<void> forgetPc() async {
    try {
      await _phone.eraseSecret(_pc);
    } on PlatformException {
      await _phone.writePlain(_pc, null);
    }
  }

  Future<SpeechLanguage> language() async => SpeechLanguage.values.asNameMap()[await _phone.readPlain(_language)] ?? SpeechLanguage.both;

  Future<void> saveLanguage(SpeechLanguage language) => _phone.writePlain(_language, language.name);

  Future<bool> readAloud() async => await _phone.readPlain(_readAloud) != 'off';

  Future<void> saveReadAloud(bool on) => _phone.writePlain(_readAloud, on ? 'on' : 'off');
}
