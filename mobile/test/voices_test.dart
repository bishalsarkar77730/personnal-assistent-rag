import 'package:flutter_test/flutter_test.dart';
import 'package:nova/core/frames.dart';
import 'package:nova/core/voices.dart';
import 'package:nova/link/link.dart';
import 'package:nova/platform/store.dart';
import 'package:nova/state/nova.dart';

import 'support/fakes.dart';

const hindi = [
  PhoneVoice(name: 'hi-IN-language'),
  PhoneVoice(name: 'hi-in-x-hia-local'),
  PhoneVoice(name: 'hi-in-x-hid-network', offline: false),
  PhoneVoice(name: 'hi-in-x-hie-local'),
];

void main() {
  test('picks an installed offline voice of the wanted gender', () {
    expect(chooseVoice(hindi, VoiceGender.male), 'hi-in-x-hie-local');
    expect(chooseVoice(hindi, VoiceGender.female), 'hi-in-x-hia-local');
  });

  test('keeps the default voice when none can be recognised, is installed or works offline', () {
    expect(chooseVoice(const [], VoiceGender.male), isNull);
    expect(chooseVoice(const [PhoneVoice(name: 'hi-IN-language')], VoiceGender.female), isNull);
    expect(chooseVoice(const [PhoneVoice(name: 'en-in-x-end-local', installed: false)], VoiceGender.male), isNull);
    expect(chooseVoice(const [PhoneVoice(name: 'en-in-x-end-network', offline: false)], VoiceGender.male), isNull);
  });

  test('reads the gender from names and features without mixing up male and female', () {
    expect(genderOf(const PhoneVoice(name: 'en-us-x-sfg#female_2-local')), VoiceGender.female);
    expect(genderOf(const PhoneVoice(name: 'en-us-x-sfg#male_1-local')), VoiceGender.male);
    expect(genderOf(const PhoneVoice(name: 'voice7', features: ['gender=Female'])), VoiceGender.female);
    expect(genderOf(const PhoneVoice(name: 'hi-IN-SMTm00')), VoiceGender.male);
    expect(genderOf(const PhoneVoice(name: 'hi-in-x-new-local')), isNull);
  });

  test('the PC setting is read from the welcome and from changes, missing means male', () {
    VoiceGender? welcome(String extra) => (readFrame('{"t":"welcome","name":"PC","messages":[]$extra}')! as Welcome).voiceGender;
    expect(welcome(''), VoiceGender.male);
    expect(welcome(',"settings":{}'), VoiceGender.male);
    expect(welcome(',"settings":{"voice_gender":"female"}'), VoiceGender.female);
    final change = readFrame('{"t":"event","event":{"type":"settings","settings":{"voice_gender":"female"}}}');
    expect((change! as SettingsChanged).voiceGender, VoiceGender.female);
  });

  test('a spoken reply uses the voice that fits the PC setting', () async {
    final phone = FakePhone()..installedVoices = hindi;
    final nova = Nova(phone: phone, finder: FakeFinder(), dial: noAnswer)
      ..readAloud = true
      ..status = LinkStatus.online;
    void receive(String event) => nova.receive(readFrame('{"t":"event","event":$event}')!);
    String done(int id) => '{"type":"done","message":{"id":$id,"role":"assistant","text":"ठीक है","at":1}}';
    receive(done(1));
    await pumpEventQueue();
    receive('{"type":"settings","settings":{"voice_gender":"female"}}');
    receive(done(2));
    await pumpEventQueue();
    receive(done(3));
    nova.quiet();
    await pumpEventQueue();
    expect(phone.spoken, [('ठीक है', 'hi-IN', 'hi-in-x-hie-local'), ('ठीक है', 'hi-IN', 'hi-in-x-hia-local')]);
    nova.dispose();
  });

  test('replies are read aloud unless the question was asked somewhere else', () async {
    final phone = FakePhone();
    final nova = Nova(phone: phone, finder: FakeFinder(), dial: noAnswer)..status = LinkStatus.online;
    void receive(String event) => nova.receive(readFrame('{"t":"event","event":$event}')!);
    void asked(int id, String text) => receive('{"type":"message","message":{"id":$id,"role":"user","text":"$text","at":1}}');
    void answered(int id, String text) => receive('{"type":"done","message":{"id":$id,"role":"assistant","text":"$text","at":1}}');
    asked(1, 'asked at the PC');
    answered(2, 'for the PC');
    await pumpEventQueue();
    nova.say('asked here');
    asked(3, 'asked here');
    answered(4, 'for the phone');
    await pumpEventQueue();
    expect(phone.spoken.map((said) => said.$1), ['for the phone']);
    nova.dispose();
  });

  test('reading aloud is on until it is turned off', () async {
    final store = Store(FakePhone());
    expect(await store.readAloud(), isTrue);
    await store.saveReadAloud(false);
    expect(await store.readAloud(), isFalse);
    await store.saveReadAloud(true);
    expect(await store.readAloud(), isTrue);
  });
}
