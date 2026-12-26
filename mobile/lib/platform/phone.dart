import 'dart:async';

import 'package:flutter/services.dart';

import '../core/json.dart';
import '../core/voices.dart';

enum Access { granted, refused, blocked }

enum SpeechKind { ready, level, partial, ended, heard, failed }

class SpeechEvent {
  const SpeechEvent(this.kind, [this.text = '', this.level = 0]);
  final SpeechKind kind;
  final String text;
  final double level;
}

enum VoiceEvent { speaking, quiet, failed, language }

abstract interface class Phone {
  Stream<bool> get networkChanges;
  Stream<SpeechEvent> get speech;
  Stream<VoiceEvent> get voice;

  Future<String?> readPlain(String name);
  Future<void> writePlain(String name, String? value);
  Future<String?> readSecret(String name);
  Future<void> writeSecret(String name, String value);
  Future<void> eraseSecret(String name);

  Future<Access> access(String name);
  Future<Access> askAccess(String name);
  Future<void> openSettings();
  Future<void> openWifi();
  Future<bool> openLink(String url);

  Future<bool> useLocal(bool wanted);
  Future<void> stayLit(bool wanted);
  Future<List<String>> broadcasts();
  Future<String> deviceName();

  Future<bool> listen(String language);
  Future<void> finishListening();
  Future<void> cancelListening();
  Future<List<PhoneVoice>> voices(String language);
  Future<void> speak(String text, String language, {String? voiceName});
  Future<void> stopSpeaking();
}

class AndroidPhone implements Phone {
  AndroidPhone() {
    _channel.setMethodCallHandler(_told);
  }

  static const _channel = MethodChannel('nova/phone');

  final _network = StreamController<bool>.broadcast();
  final _speech = StreamController<SpeechEvent>.broadcast();
  final _voice = StreamController<VoiceEvent>.broadcast();

  @override
  Stream<bool> get networkChanges => _network.stream;
  @override
  Stream<SpeechEvent> get speech => _speech.stream;
  @override
  Stream<VoiceEvent> get voice => _voice.stream;

  Future<void> _told(MethodCall call) async {
    final event = asJson(call.arguments);
    if (call.method != 'event' || event == null) return;
    final kind = event['kind'];
    final text = asText(event['text']);
    switch (event['on']) {
      case 'network':
        _network.add(asBool(event['available']));
      case 'speech':
        _speech.add(switch (kind) {
          'ready' => const SpeechEvent(SpeechKind.ready),
          'level' => SpeechEvent(SpeechKind.level, '', asDouble(event['level']) ?? 0),
          'partial' => SpeechEvent(SpeechKind.partial, text),
          'ended' => const SpeechEvent(SpeechKind.ended),
          'final' => SpeechEvent(SpeechKind.heard, text),
          _ => SpeechEvent(SpeechKind.failed, text),
        });
      case 'voice':
        final heard = VoiceEvent.values.asNameMap()[kind];
        if (heard != null) _voice.add(heard);
    }
  }

  Future<T?> _call<T>(String method, [Map<String, Object?>? arguments]) => _channel.invokeMethod<T>(method, arguments);

  Access _access(String? state) => Access.values.asNameMap()[state] ?? Access.blocked;

  @override
  Future<String?> readPlain(String name) => _call('readPlain', {'name': name});
  @override
  Future<void> writePlain(String name, String? value) => _call('writePlain', {'name': name, 'value': value});
  @override
  Future<String?> readSecret(String name) => _call('readSecret', {'name': name});
  @override
  Future<void> writeSecret(String name, String value) => _call('writeSecret', {'name': name, 'value': value});
  @override
  Future<void> eraseSecret(String name) => _call('eraseSecret', {'name': name});

  @override
  Future<Access> access(String name) async => _access(await _call('permission', {'name': name}));
  @override
  Future<Access> askAccess(String name) async => _access(await _call('askPermission', {'name': name}));
  @override
  Future<void> openSettings() => _call('openSettings');
  @override
  Future<void> openWifi() => _call('openWifi');
  @override
  Future<bool> openLink(String url) async => await _call<bool>('openLink', {'url': url}) ?? false;

  @override
  Future<bool> useLocal(bool wanted) async => await _call<bool>('useLocal', {'wanted': wanted}) ?? false;
  @override
  Future<void> stayLit(bool wanted) => _call('stayLit', {'wanted': wanted});
  @override
  Future<List<String>> broadcasts() async => await _channel.invokeListMethod<String>('broadcasts') ?? const [];
  @override
  Future<String> deviceName() async => await _call<String>('deviceName') ?? 'Android phone';

  @override
  Future<bool> listen(String language) async => await _call<bool>('listen', {'language': language}) ?? false;
  @override
  Future<void> finishListening() => _call('finishListening');
  @override
  Future<void> cancelListening() => _call('cancelListening');
  @override
  Future<List<PhoneVoice>> voices(String language) async => [
    for (final entry in asList(await _call<Object>('voices', {'language': language})))
      if (asJson(entry) case final voice?)
        PhoneVoice(
          name: asText(voice['name']),
          offline: asBool(voice['offline']),
          installed: asBool(voice['installed']),
          features: [for (final feature in asList(voice['features'])) asText(feature)],
        ),
  ];
  @override
  Future<void> speak(String text, String language, {String? voiceName}) => _call('speak', {'text': text, 'language': language, 'voice': voiceName});
  @override
  Future<void> stopSpeaking() => _call('stopSpeaking');
}
