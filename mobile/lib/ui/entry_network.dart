import 'dart:async';

import 'package:flutter/material.dart';

import '../state/nova.dart';
import 'entry_page.dart';
import 'look.dart';
import 'parts.dart';

class NetworkContent extends StatelessWidget {
  const NetworkContent({super.key, required this.nova});

  final Nova nova;

  @override
  Widget build(BuildContext context) {
    final settings = nova.networkNeedsSettings;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const Brand(),
        Semantics(header: true, child: const Text('Let Nova reach your PC', style: Type.greeting)),
        const SizedBox(height: Gap.s),
        const Text('Your phone and PC talk directly over your Wi-Fi. Android asks before an app may do that.', style: Type.body),
        const SizedBox(height: Gap.m),
        const Text(
          'Android describes it as finding “nearby devices” and their position. Nova uses it only to find and control your PC. It does not read your location.',
          style: Type.soft,
        ),
        const SizedBox(height: Gap.xl),
        if (settings) ...[
          Text(
            'This is switched off for Nova. Turn it on in the phone’s settings, under Permissions.',
            style: Type.body.copyWith(color: Tone.danger),
          ),
          const SizedBox(height: Gap.l),
        ],
        PrimaryButton(settings ? 'Open settings' : 'Continue', onPressed: () => unawaited(nova.askNetworkAccess())),
      ],
    );
  }
}
