import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:nova/core/frames.dart';
import 'package:nova/core/models.dart';
import 'package:nova/link/discovery.dart';

Frame? event(Map<String, Object?> body) => readFrame(jsonEncode({'t': 'event', 'event': body}));

void main() {
  test('reads a full welcome and drops what it cannot understand', () {
    final frame =
        readFrame(
              jsonEncode({
                't': 'welcome',
                'name': 'DESK\u0000TOP',
                'version': '1.0.0',
                'messages': [
                  {'id': 1, 'role': 'user', 'text': 'hi', 'at': 5, 'streaming': false},
                  {'id': 2, 'role': 'system', 'text': 'no'},
                  {
                    'id': 3,
                    'role': 'assistant',
                    'text': 'ok',
                    'streaming': true,
                    'source': 'web',
                    'files': [
                      {'path': r'C:\a\b.pdf', 'can_open': true, 'size': 4},
                      {'name': 'no path'},
                    ],
                  },
                  'junk',
                ],
                'state': 'dancing',
                'confirm': {'text': 'Sure?'},
                'control': {'task': 'a', 'step': 'b', 'status': 'looking', 'marks': <Object>[]},
                'system': {'cpu': 12.4, 'ram': 48, 'battery': null, 'charging': false},
              }),
            )!
            as Welcome;
    expect(frame.name, 'DESK TOP');
    expect(frame.messages.map((message) => message.id), [1, 3]);
    expect(frame.messages.last.files.single.name, 'b.pdf');
    expect(frame.state, PcState.idle);
    expect(frame.question, 'Sure?');
    expect(frame.task!.status, ControlStatus.looking);
    expect(frame.health!.battery, isNull);
    expect(frame.health!.cpu, 12.4);
  });

  test('reads every event', () {
    expect(event({'type': 'delta', 'id': 7, 'text': 'x'}), isA<TextGrew>());
    expect(event({'type': 'restart', 'id': 7}), isA<TextRestarted>());
    expect(event({'type': 'state', 'state': 'thinking'}), isA<StateChanged>());
    expect((event({'type': 'confirm', 'confirm': null})! as QuestionChanged).question, isNull);
    expect((event({'type': 'control', 'control': null})! as TaskChanged).task, isNull);
    expect(event({'type': 'cleared'}), isA<ChatCleared>());
    expect(event({'type': 'system', 'system': <String, Object>{}}), isA<HealthChanged>());
  });

  test('ignores unknown and broken input', () {
    for (final text in [
      '',
      'null',
      '[]',
      '{',
      '{"t":"party"}',
      '{"t":"event"}',
      '{"t":"event","event":{"type":"new"}}',
      '{"t":"pair_nonce","nonce":"AAAA"}',
      '{"t":"pair_nonce","nonce":"***"}',
      '{"t":"paired","token":"short"}',
    ]) {
      expect(readFrame(text), isNull, reason: text);
    }
  });

  test('reads denials, known or not', () {
    expect((readFrame('{"t":"denied","reason":"closed"}')! as Denied).reason, Denial.closed);
    expect((readFrame('{"t":"denied","reason":"later"}')! as Denied).reason, Denial.other);
  });

  test('reads action results', () {
    final did = readFrame('{"t":"did","action":"volume_up","value":40,"error":null}')! as Did;
    expect((did.action, did.value, did.error), (PcAction.volumeUp, 40, null));
    expect((readFrame('{"t":"did","action":"open_file","value":null,"error":"gone"}')! as Did).action, isNull);
  });

  test('writes the agreed shapes', () {
    expect(Outgoing.pair(device: 'd', name: 'n', commit: 'c'), {'t': 'pair', 'v': 1, 'device': 'd', 'name': 'n', 'commit': 'c'});
    expect(Outgoing.hello(device: 'd', token: 't'), {'t': 'hello', 'v': 1, 'device': 'd', 'token': 't'});
    expect(Outgoing.reveal(List.filled(32, 0))['nonce'], hasLength(44));
    expect(PcAction.values.map((action) => action.wire).toSet(), {
      'volume_up',
      'volume_down',
      'mute',
      'play_pause',
      'next',
      'previous',
      'brightness_up',
      'brightness_down',
      'lock',
      'show_desktop',
      'screenshot',
    });
  });

  test('reads discovery answers strictly', () {
    List<int> bytes(Object value) => utf8.encode(jsonEncode(value));
    final pc = readFoundPc(bytes({'nova': 1, 'id': 'x', 'name': 'Desk', 'port': 47601}), '192.168.1.9')!;
    expect('${pc.name} ${pc.address}', 'Desk 192.168.1.9:47601');
    expect(readFoundPc(bytes({'nova': 2, 'id': 'x', 'port': 47601}), 'a'), isNull);
    expect(readFoundPc(bytes({'nova': 1, 'id': 'x', 'port': 0}), 'a'), isNull);
    expect(readFoundPc(bytes({'nova': 1, 'port': 5}), 'a'), isNull);
    expect(readFoundPc([255, 254], 'a'), isNull);
    expect(readFoundPc(List.filled(2000, 32), 'a'), isNull);
  });
}
