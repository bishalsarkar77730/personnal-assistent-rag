import 'dart:async';

import 'package:flutter/material.dart';

import '../core/pairing_code.dart';
import '../link/pairing.dart';
import '../state/nova.dart';
import '../state/words.dart';
import 'entry_page.dart';
import 'look.dart';
import 'parts.dart';

class PairContent extends StatelessWidget {
  const PairContent({super.key, required this.nova});

  final Nova nova;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: switch (nova.pairingStep) {
      PairingCompare(:final code) => _compare(code),
      PairingFailed() && final failed => _failed(failed),
      _ => _connecting(),
    },
  );

  List<Widget> _connecting() => [
    const Brand(),
    Semantics(liveRegion: true, header: true, child: Text('Connecting to ${nova.pairingName}', style: Type.greeting)),
    const SizedBox(height: Gap.s),
    const Text('This takes a moment.', style: Type.soft),
    const SizedBox(height: Gap.xl),
    SecondaryButton('Cancel', onPressed: nova.cancelPairing),
  ];

  List<Widget> _compare(String code) => [
    Semantics(header: true, child: const Text('Compare this code', style: Type.greeting)),
    const SizedBox(height: Gap.s),
    Text('${nova.pairingName} must show exactly the same number.', style: Type.soft),
    const SizedBox(height: Gap.l),
    Semantics(
      liveRegion: true,
      label: 'The number is ${code.split('').join(' ')}',
      excludeSemantics: true,
      child: Raised(
        ticks: true,
        padding: const EdgeInsets.symmetric(horizontal: Gap.l, vertical: 18),
        child: Center(
          child: FittedBox(
            fit: BoxFit.scaleDown,
            child: Text(
              spacedCode(code),
              maxLines: 1,
              style: Type.greeting.copyWith(fontSize: 48, height: 1.15, letterSpacing: 2, fontFeatures: const [FontFeature.tabularFigures()]),
            ),
          ),
        ),
      ),
    ),
    const SizedBox(height: Gap.l),
    const Row(
      children: [
        LiveDot(color: Tone.live),
        SizedBox(width: 10),
        Expanded(child: Text('Waiting for you to allow it on the PC', style: Type.label)),
      ],
    ),
    const SizedBox(height: Gap.s),
    const Text('If the numbers differ, do not allow it. Someone else on this network may be trying to connect.', style: Type.soft),
    const SizedBox(height: 20),
    SecondaryButton('Cancel', onPressed: nova.cancelPairing),
  ];

  List<Widget> _failed(PairingFailed failed) {
    final why = explainPairing(failed, nova.pairingName);
    return [
      const Brand(),
      Semantics(liveRegion: true, header: true, child: Text(why.title, style: Type.greeting)),
      const SizedBox(height: Gap.s),
      Text(why.body, style: Type.body.copyWith(color: Tone.textSoft)),
      const SizedBox(height: Gap.xl),
      PrimaryButton('Try again', onPressed: () => unawaited(nova.pairAgain())),
      const SizedBox(height: Gap.s),
      SecondaryButton('Choose another PC', onPressed: nova.cancelPairing),
    ];
  }
}
