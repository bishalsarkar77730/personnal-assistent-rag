import 'dart:async';
import 'dart:convert';

import 'package:nova/core/address.dart';
import 'package:nova/core/voices.dart';
import 'package:nova/link/discovery.dart';
import 'package:nova/link/wire.dart';
import 'package:nova/platform/phone.dart';

class FakePhone implements Phone {
  FakePhone({
    this.network = Access.granted,
    this.microphone = Access.granted,
    this.hasSpeech = true,
    String? pcHost,
    int pcPort = 47600,
    String fingerprint = 'aa',
  }) {
    if (pcHost != null) {
      secrets['pc'] = jsonEncode({'id': 'pc-1', 'name': 'BISHAL-DESKTOP', 'host': pcHost, 'port': pcPort, 'fp': fingerprint, 'token': 'dG9rZW4='});
    }
  }

  Access network;
  Access microphone;
  bool hasSpeech;
  final plain = <String, String>{};
  final secrets = <String, String>{};
  final spoken = <(String, String, String?)>[];
  List<PhoneVoice> installedVoices = const [];
  final networkEvents = StreamController<bool>.broadcast(sync: true);
  final speechEvents = StreamController<SpeechEvent>.broadcast(sync: true);
  final voiceEvents = StreamController<VoiceEvent>.broadcast(sync: true);

  @override
  Stream<bool> get networkChanges => networkEvents.stream;
  @override
  Stream<SpeechEvent> get speech => speechEvents.stream;
  @override
  Stream<VoiceEvent> get voice => voiceEvents.stream;
  @override
  Future<String?> readPlain(String name) async => plain[name];
  @override
  Future<void> writePlain(String name, String? value) async => value == null ? plain.remove(name) : plain[name] = value;
  @override
  Future<String?> readSecret(String name) async => secrets[name];
  @override
  Future<void> writeSecret(String name, String value) async => secrets[name] = value;
  @override
  Future<void> eraseSecret(String name) async => secrets.remove(name);
  @override
  Future<Access> access(String name) async => name == 'network' ? network : microphone;
  @override
  Future<Access> askAccess(String name) => access(name);
  @override
  Future<void> openSettings() async {}
  @override
  Future<void> openWifi() async {}
  @override
  Future<bool> openLink(String url) async => true;
  @override
  Future<bool> useLocal(bool wanted) async => false;
  @override
  Future<void> stayLit(bool wanted) async {}
  @override
  Future<List<String>> broadcasts() async => const [];
  @override
  Future<String> deviceName() async => 'Test phone';
  @override
  Future<bool> listen(String language) async => hasSpeech;
  @override
  Future<void> finishListening() async {}
  @override
  Future<void> cancelListening() async {}
  @override
  Future<List<PhoneVoice>> voices(String language) async => installedVoices;
  @override
  Future<void> speak(String text, String language, {String? voiceName}) async => spoken.add((text, language, voiceName));
  @override
  Future<void> stopSpeaking() async {}
}

class FakeFinder implements PcFinder {
  FakeFinder([this.pcs = const []]);

  List<FoundPc> pcs;

  @override
  Stream<FoundPc> search({List<String> also = const [], Duration lasting = const Duration(seconds: 4)}) => Stream.fromIterable(pcs);
}

Future<Wire> noAnswer(Address address, {String? pinned, Duration patience = Duration.zero}) async => throw const Unreachable();
