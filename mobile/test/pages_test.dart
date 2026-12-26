import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nova/core/address.dart';
import 'package:nova/core/conversation.dart';
import 'package:nova/core/frames.dart';
import 'package:nova/core/models.dart';
import 'package:nova/link/discovery.dart';
import 'package:nova/link/link.dart';
import 'package:nova/link/pairing.dart';
import 'package:nova/platform/phone.dart';
import 'package:nova/state/nova.dart';
import 'package:nova/ui/app.dart';
import 'package:nova/ui/opening.dart';

import 'support/fakes.dart';

const sizes = {
  'small phone': Size(320, 568),
  'phone': Size(412, 915),
  'phone on its side': Size(915, 412),
  'small phone on its side': Size(568, 320),
  'tablet': Size(800, 1280),
  'tablet on its side': Size(1280, 800),
};

final chat = Conversation(
  loaded: true,
  health: const PcHealth(cpu: 12, battery: 80, charging: true),
  messages: [
    ChatMessage(id: 1, fromUser: true, text: 'Resume wali PDF dhoondo', at: DateTime(2026, 12, 24, 18, 5)),
    const ChatMessage(
      id: 2,
      fromUser: false,
      text: 'Do files mili:\n\n- **ek**\n- do\n\n```\nek bahut lambi line jo kabhi khatam nahi hoti aur chalti rehti hai\n```',
      source: 'device',
      files: [
        FileItem(path: 'a', name: 'Resume_with_a_very_long_name_that_never_ends_2026.pdf', canOpen: true, folder: 'Documents'),
        FileItem(path: 'b', name: 'setup.exe', canOpen: false),
      ],
    ),
  ],
  own: const [
    OwnLine(key: 1, text: 'lock karo', delivery: Delivery.notSent),
    OwnLine(key: 2, text: 'volume', delivery: Delivery.unconfirmed),
  ],
);

Future<Nova> paired() async {
  final nova = Nova(
    phone: FakePhone(pcHost: '192.168.1.5'),
    finder: FakeFinder(),
    dial: noAnswer,
  );
  await nova.begin();
  return nova;
}

void showOnline(Nova nova, Conversation talk) {
  nova
    ..status = LinkStatus.online
    ..talk = talk
    ..dismissNotice();
}

Future<void> show(WidgetTester tester, Nova nova, Size size, {double scale = 1, double keyboard = 0}) async {
  tester.view
    ..devicePixelRatio = 1
    ..physicalSize = size
    ..viewInsets = FakeViewPadding(bottom: keyboard);
  tester.platformDispatcher.textScaleFactorTestValue = scale;
  addTearDown(tester.view.reset);
  addTearDown(tester.platformDispatcher.clearAllTestValues);
  await tester.pumpWidget(NovaApp(nova: nova));
  await tester.pump(const Duration(milliseconds: 50));
}

Future<void> finish(WidgetTester tester, Nova nova) async {
  await tester.pumpWidget(const SizedBox());
  nova.dispose();
  await tester.pump(const Duration(seconds: 30));
}

void main() {
  for (final MapEntry(key: name, value: size) in sizes.entries) {
    for (final scale in [1.0, 1.5, 2.0]) {
      testWidgets('$name at text size $scale fits every state', (tester) async {
        final nova = await paired();
        showOnline(nova, const Conversation(loaded: true));
        await show(tester, nova, size, scale: scale);
        expect(find.text(greetingAt(DateTime.now())), findsOneWidget);

        showOnline(nova, chat);
        await tester.pump();
        expect(find.text('Not sent'), findsOneWidget);

        showOnline(
          nova,
          chat
              .apply(const QuestionChanged('PC band kar doon? Jo kaam save nahi hua hai woh chala jaayega.'))
              .apply(
                const TaskChanged(ScreenTask(task: 'Notepad mein list likho', step: 'Start menu dhoondh raha hoon', status: ControlStatus.looking)),
              )
              .apply(const StateChanged(PcState.thinking)),
        );
        await tester.pump(const Duration(milliseconds: 20));
        expect(find.text('Yes, do it'), findsOneWidget);

        tester.view.viewInsets = FakeViewPadding(bottom: size.height * 0.45);
        await tester.pump(const Duration(milliseconds: 20));
        expect(find.byType(TextField), findsOneWidget);
        tester.view.viewInsets = FakeViewPadding.zero;
        await tester.pump(const Duration(milliseconds: 20));

        if (size.width < 840) {
          await tester.tap(find.bySemanticsLabel('Quick controls'));
          await tester.pump();
          await tester.pump(const Duration(milliseconds: 400));
          expect(find.text('Volume'), findsOneWidget);
          await tester.ensureVisible(find.bySemanticsLabel('Close'));
          await tester.tap(find.bySemanticsLabel('Close'));
          await tester.pump();
          await tester.pump(const Duration(milliseconds: 400));
        } else {
          expect(find.text('Volume'), findsOneWidget);
        }

        for (final state in [PcState.speaking, PcState.listening, PcState.searching, PcState.idle]) {
          showOnline(nova, chat.apply(StateChanged(state)));
          await tester.pump();
          await tester.pump(const Duration(milliseconds: 400));
        }
        nova.hearing = Hearing.listening;
        for (final heard in const ['', 'Chrome mein mera email kholo, sabse naya wala padh kar sunao aur uske baad gaana bhi chala dena']) {
          nova
            ..heard = heard
            ..dismissNotice();
          await tester.pump();
          await tester.pump(const Duration(milliseconds: 400));
          expect(find.text('Send now'), findsOneWidget);
        }
        nova
          ..hearing = Hearing.off
          ..dismissNotice();
        await tester.pump();

        await tester.tap(find.bySemanticsLabel('Settings'));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 200));
        expect(find.text('Forget this PC'), findsOneWidget);

        nova
          ..status = LinkStatus.certificateChanged
          ..dismissNotice();
        await tester.pump();
        await tester.tap(find.bySemanticsLabel('Back'));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 200));
        expect(find.text('Connection refused for your safety'), findsOneWidget);
        await finish(tester, nova);
      });

      testWidgets('$name at text size $scale fits first use', (tester) async {
        final nova = Nova(
          phone: FakePhone(network: Access.refused),
          finder: FakeFinder(),
          dial: noAnswer,
        );
        await nova.begin();
        await show(tester, nova, size, scale: scale);
        expect(find.text('Let Nova reach your PC'), findsOneWidget);
        nova
          ..stage = Stage.finding
          ..lookedLong = true
          ..dismissNotice();
        await tester.pump();
        expect(find.text('No PC found yet'), findsOneWidget);
        await tester.ensureVisible(find.text('Enter the address instead'));
        await tester.tap(find.text('Enter the address instead'));
        await tester.pump();
        nova
          ..found = [const FoundPc(id: 'a', name: 'BISHAL-DESKTOP-WITH-A-LONG-NAME', address: Address('192.168.1.5', 47601))]
          ..dismissNotice();
        await tester.pump();
        expect(find.text('192.168.1.5:47601'), findsOneWidget);
        for (final step in const [PairingConnecting(), PairingCompare('004213'), PairingFailed(PairingFailure.denied, Denial.closed)]) {
          nova
            ..stage = Stage.pairing
            ..pairingStep = step
            ..dismissNotice();
          await tester.pump();
        }
        expect(find.text('Try again'), findsOneWidget);
        await finish(tester, nova);
      });
    }
  }

  for (final MapEntry(key: name, value: size) in sizes.entries) {
    testWidgets('$name shows the PC screen in every state', (tester) async {
      final handle = tester.ensureSemantics();
      final nova = await paired();
      showOnline(nova, chat);
      nova.screenView = false;
      await show(tester, nova, size, scale: 2);
      await tester.pump(const Duration(seconds: 2));
      showOnline(nova, chat);
      await tester.pump();
      final open = find.bySemanticsLabel('See and control the PC screen');
      if (open.evaluate().isEmpty) {
        handle.dispose();
        return finish(tester, nova);
      }
      await tester.tap(open);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 600));
      showOnline(nova, chat);
      await tester.pump();
      expect(find.text('Opening the screen'), findsOneWidget);
      for (final why in ScreenAway.values) {
        nova.receive(ScreenOff(why));
        await tester.pump();
      }
      nova.receive(const ScreenOff(ScreenAway.notAllowed));
      await tester.pump();
      expect(find.textContaining('Show my screen on my phone'), findsOneWidget);
      nova.receive(const ScreenOn(width: 1920, height: 1080, monitor: 1, monitors: 3));
      await tester.pump();
      expect(find.bySemanticsLabel('Next screen, now 2 of 3'), findsOneWidget);
      await tester.tap(find.bySemanticsLabel('Trackpad mode, switch to touch'));
      await tester.pump();
      expect(find.bySemanticsLabel('Touch mode, switch to trackpad'), findsOneWidget);
      await tester.tap(find.bySemanticsLabel('Show the keyboard'));
      tester.view.viewInsets = FakeViewPadding(bottom: size.height * 0.45);
      await tester.pump();
      expect(find.bySemanticsLabel('Escape'), findsOneWidget);
      expect(tester.testTextInput.hasAnyClients, isTrue);
      await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
      await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
      tester.view.viewInsets = FakeViewPadding.zero;
      await tester.pump();
      nova.status = LinkStatus.unreachable;
      nova.remote.lost();
      await tester.pump();
      expect(find.textContaining('is not connected'), findsOneWidget);
      await tester.tap(find.bySemanticsLabel('Close the screen'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 600));
      expect(nova.remote.wanted, isFalse);
      handle.dispose();
      await finish(tester, nova);
    });
  }

  for (final MapEntry(key: name, value: size) in sizes.entries) {
    testWidgets('$name lists every PC, switches, and adds one', (tester) async {
      final handle = tester.ensureSemantics();
      final phone = FakePhone(pcHost: '192.168.1.5')
        ..secrets['pcs'] = jsonEncode([
          for (final number in [10, 2])
            {'id': 'pc-x$number', 'name': 'OFFICE$number-DESKTOP', 'host': '100.95.8.$number', 'port': 47600, 'fp': 'b$number', 'token': 'dG9rZW4='},
        ]);
      final finder = FakeFinder([const FoundPc(id: 'pc-x2', name: 'OFFICE2-DESKTOP', address: Address('100.95.8.2', 47600))]);
      final nova = Nova(phone: phone, finder: finder, dial: noAnswer);
      await nova.begin();
      expect(nova.pcs.map((pc) => pc.name), ['BISHAL-DESKTOP', 'OFFICE2-DESKTOP', 'OFFICE10-DESKTOP']);
      await show(tester, nova, size, scale: 2);
      await tester.pump(const Duration(seconds: 2));
      final open = find.text('BISHAL-DESKTOP');
      if (size.height < 330) {
        handle.dispose();
        return finish(tester, nova);
      }
      await tester.tap(open);
      await tester.pump();
      await tester.pump(const Duration(seconds: 2));
      expect(find.text('Online'), findsOneWidget);
      expect(find.text('Not answering'), findsOneWidget);
      await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
      await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
      await tester.ensureVisible(find.text('OFFICE2-DESKTOP'));
      await tester.tap(find.text('OFFICE2-DESKTOP'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      expect(nova.pc!.id, 'pc-x2');
      expect(find.text('OFFICE2-DESKTOP'), findsOneWidget);
      expect(jsonDecode(phone.secrets['pc']!), containsPair('id', 'pc-x2'));

      await tester.tap(find.text('OFFICE2-DESKTOP'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      final screen = find.bySemanticsLabel('Open the screen of OFFICE10-DESKTOP');
      await tester.ensureVisible(screen);
      await tester.tap(screen);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 600));
      expect(nova.pc!.id, 'pc-x10');
      expect(nova.remote.wanted, isTrue);
      await tester.tap(find.bySemanticsLabel('Close the screen'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 600));

      await tester.ensureVisible(find.text('Add a PC'));
      await tester.tap(find.text('Add a PC'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      expect(find.text('Add another PC'), findsOneWidget);
      expect(nova.found, isEmpty);
      await tester.ensureVisible(find.text('Back to my PCs'));
      await tester.tap(find.text('Back to my PCs'));
      await tester.pump();
      expect(nova.stage, Stage.talking);
      expect(nova.pc!.id, 'pc-x10');

      await nova.forget();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      expect(nova.stage, Stage.choosing);
      expect(find.text('My PCs'), findsOneWidget);
      expect(find.text('OFFICE10-DESKTOP'), findsNothing);
      expect(phone.secrets.containsKey('pc'), isFalse);
      handle.dispose();
      await finish(tester, nova);
    });
  }

  testWidgets('touch targets and labels', (tester) async {
    final handle = tester.ensureSemantics();
    final nova = await paired();
    showOnline(nova, chat.apply(const QuestionChanged('Sure?')));
    await show(tester, nova, const Size(360, 740));
    await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
    await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
    await tester.tap(find.bySemanticsLabel('Quick controls'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
    await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
    expect(find.bySemanticsLabel('Volume up'), findsOneWidget);
    await finish(tester, nova);
    handle.dispose();
  });

  testWidgets('the keyboard keeps its text field while the layout tightens or turns', (tester) async {
    final nova = await paired();
    showOnline(nova, chat);
    await show(tester, nova, const Size(412, 915));
    await tester.tap(find.byType(TextField));
    await tester.pump();
    final before = tester.state(find.byType(EditableText));
    for (final (size, keyboard) in const [(Size(412, 915), 340.0), (Size(915, 412), 220.0), (Size(412, 915), 0.0)]) {
      tester.view
        ..physicalSize = size
        ..viewInsets = FakeViewPadding(bottom: keyboard);
      await tester.pump();
      expect(tester.state(find.byType(EditableText)), same(before));
      expect(tester.testTextInput.hasAnyClients, isTrue);
    }
    await finish(tester, nova);
  });

  testWidgets('an offline command is shown as not sent and can be removed', (tester) async {
    final nova = await paired();
    await show(tester, nova, const Size(360, 740));
    await tester.enterText(find.byType(TextField), 'volume kam karo');
    await tester.pump();
    await tester.tap(find.bySemanticsLabel('Send'));
    await tester.pump();
    expect(find.text('Not sent'), findsOneWidget);
    expect(find.text('volume kam karo'), findsOneWidget);
    await tester.tap(find.text('Remove'));
    await tester.pump();
    expect(find.text('volume kam karo'), findsNothing);
    await finish(tester, nova);
  });

  testWidgets('the full composer returns when the keyboard has slid behind the navigation bar', (tester) async {
    final nova = await paired();
    showOnline(nova, chat);
    await show(tester, nova, const Size(412, 915), keyboard: 340);
    tester.view.viewPadding = const FakeViewPadding(bottom: 24);
    await tester.pump();
    expect(find.bySemanticsLabel('Quick controls'), findsNothing);
    for (final (keyboard, padding) in const [(30.0, 0.0), (10.0, 14.0), (0.0, 24.0)]) {
      tester.view
        ..viewInsets = FakeViewPadding(bottom: keyboard)
        ..padding = FakeViewPadding(bottom: padding);
      await tester.pump();
    }
    expect(find.bySemanticsLabel('Quick controls'), findsOneWidget);
    await finish(tester, nova);
  });

  testWidgets('a plain notice leaves by itself, a problem stays', (tester) async {
    final nova = await paired();
    await show(tester, nova, const Size(360, 740));
    nova.notice = const Notice('Opened', problem: false);
    await tester.pump(const Duration(seconds: 6));
    expect(nova.notice, isNull);
    nova.notice = const Notice('Failed');
    await tester.pump(const Duration(seconds: 6));
    expect(nova.notice, isNotNull);
    await finish(tester, nova);
  });

  testWidgets('speech without a recogniser or permission explains itself', (tester) async {
    final phone = FakePhone(pcHost: '192.168.1.5', hasSpeech: false);
    final nova = Nova(phone: phone, finder: FakeFinder(), dial: noAnswer);
    await nova.begin();
    await show(tester, nova, const Size(360, 740));
    await tester.tap(find.bySemanticsLabel('Speak'));
    await tester.pump();
    await tester.pump();
    expect(find.textContaining('no speech recognition'), findsOneWidget);
    phone.microphone = Access.blocked;
    await tester.tap(find.bySemanticsLabel('Speak'));
    await tester.pump();
    await tester.pump();
    expect(find.textContaining('may not use the microphone'), findsOneWidget);
    expect(find.text('Open settings'), findsOneWidget);
    await finish(tester, nova);
  });

  testWidgets('speech shows partial words and sends the final ones', (tester) async {
    final phone = FakePhone(pcHost: '192.168.1.5');
    final nova = Nova(phone: phone, finder: FakeFinder(), dial: noAnswer);
    await nova.begin();
    await show(tester, nova, const Size(360, 740));
    await tester.tap(find.bySemanticsLabel('Speak'));
    await tester.pump();
    phone.speechEvents.add(const SpeechEvent(SpeechKind.ready));
    await tester.pump(const Duration(milliseconds: 20));
    expect(find.text('Listening in Hindi and English'), findsOneWidget);
    phone.speechEvents.add(const SpeechEvent(SpeechKind.partial, 'gaana'));
    await tester.pump(const Duration(milliseconds: 20));
    expect(find.text('gaana'), findsOneWidget);
    phone.speechEvents.add(const SpeechEvent(SpeechKind.heard, 'gaana chalao'));
    await tester.pump(const Duration(milliseconds: 20));
    expect(nova.talk.own.single.text, 'gaana chalao');
    await finish(tester, nova);
  });
}
