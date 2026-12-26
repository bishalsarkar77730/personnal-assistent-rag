import 'dart:async';

import 'package:flutter/material.dart';

import '../core/address.dart';
import '../link/discovery.dart';
import '../state/nova.dart';
import '../state/words.dart';
import 'entry_page.dart';
import 'glyphs.dart';
import 'look.dart';
import 'parts.dart';

class FindContent extends StatefulWidget {
  const FindContent({super.key, required this.nova});

  final Nova nova;

  @override
  State<FindContent> createState() => _FindContentState();
}

class _FindContentState extends State<FindContent> {
  final _typed = TextEditingController();
  bool _typing = false;
  AddressProblem? _problem;

  @override
  void dispose() {
    _typed.dispose();
    super.dispose();
  }

  void _connect() {
    final read = readAddress(_typed.text);
    final address = read.address;
    setState(() => _problem = read.problem);
    if (address == null) return;
    FocusScope.of(context).unfocus();
    unawaited(widget.nova.pairAt(address, portGiven: read.portGiven));
  }

  @override
  Widget build(BuildContext context) {
    final nova = widget.nova;
    final farewell = nova.farewell;
    final none = nova.found.isEmpty;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const Brand(),
        if (farewell != null) ...[_Farewell(farewell), const SizedBox(height: Gap.xl)],
        Semantics(header: true, child: Text(nova.adding ? 'Add another PC' : 'Choose your PC', style: Type.greeting)),
        const SizedBox(height: Gap.s),
        const Text('On the PC, open Nova, go to Settings, then Phone, and choose “Add a phone”.', style: Type.soft),
        const SizedBox(height: 20),
        for (final pc in nova.found)
          Padding(
            padding: const EdgeInsets.only(bottom: Gap.s),
            child: _PcCard(pc: pc, onTap: () => unawaited(nova.pair(pc))),
          ),
        if (none && !nova.lookedLong)
          Semantics(
            liveRegion: true,
            child: const Row(
              children: [
                LiveDot(color: Tone.live),
                SizedBox(width: 10),
                Expanded(child: Text('Looking for PCs on this network', style: Type.label)),
              ],
            ),
          ),
        if (none && nova.lookedLong) _NoneFound(nova: nova),
        const SizedBox(height: Gap.s),
        if (!_typing)
          Align(
            alignment: Alignment.centerLeft,
            child: Transform.translate(
              offset: const Offset(-Gap.s, 0),
              child: TextAction('Enter the address instead', onPressed: () => setState(() => _typing = true)),
            ),
          )
        else
          _AddressField(controller: _typed, problem: _problem, onSubmit: _connect),
        if (nova.adding) ...[const SizedBox(height: Gap.l), SecondaryButton('Back to my PCs', onPressed: nova.stopAdding)],
      ],
    );
  }
}

class _Farewell extends StatelessWidget {
  const _Farewell(this.explained);

  final Explained explained;

  @override
  Widget build(BuildContext context) => Raised(
    strong: true,
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const Padding(
          padding: EdgeInsets.only(top: 1),
          child: GlyphView(Glyph.alert, color: Tone.amber),
        ),
        const SizedBox(width: Gap.m),
        Expanded(
          child: Semantics(
            liveRegion: true,
            container: true,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(explained.title, style: Type.heading.copyWith(fontSize: 15)),
                const SizedBox(height: 2),
                Text(explained.body, style: Type.soft),
              ],
            ),
          ),
        ),
      ],
    ),
  );
}

class _PcCard extends StatelessWidget {
  const _PcCard({required this.pc, required this.onTap});

  final FoundPc pc;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => TextButton(
    onPressed: onTap,
    style: ButtonStyle(
      backgroundColor: const WidgetStatePropertyAll(Tone.raised),
      padding: const WidgetStatePropertyAll(EdgeInsets.fromLTRB(Gap.l, 14, Gap.m, 14)),
      shape: WidgetStateProperty.resolveWith(
        (states) => focusable(
          states,
          radius: Round.card,
          side: const BorderSide(color: Tone.lineStrong),
        ),
      ),
    ),
    child: Row(
      children: [
        const GlyphView(Glyph.desktop, color: Tone.textSoft, size: 24),
        const SizedBox(width: 14),
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(pc.name, style: Type.heading),
              const SizedBox(height: 1),
              Text('${pc.address}', style: Type.data.copyWith(color: Tone.textSoft)),
            ],
          ),
        ),
        const SizedBox(width: Gap.s),
        const GlyphView(Glyph.forward, color: Tone.textSoft),
      ],
    ),
  );
}

class _NoneFound extends StatelessWidget {
  const _NoneFound({required this.nova});

  final Nova nova;

  static const _checks = [
    (Glyph.wifi, 'Same Wi-Fi', 'Away from it, use Tailscale on both and enter the PC’s Tailscale address, which starts with 100.'),
    (Glyph.desktop, 'Nova is open on the PC', 'Phone access must be switched on in its settings.'),
    (
      Glyph.link,
      'Devices may see each other',
      'Routers can keep them apart: “client isolation” or “AP isolation”. Common in hotels, hostels and offices.',
    ),
  ];

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      Semantics(liveRegion: true, child: const Text('No PC found yet', style: Type.heading)),
      const SizedBox(height: 2),
      const Text('Nova keeps looking. Check these meanwhile:', style: Type.soft),
      const SizedBox(height: Gap.m),
      Raised(
        padding: EdgeInsets.zero,
        child: Column(
          children: [
            for (final (at, (glyph, title, detail)) in _checks.indexed) ...[
              if (at > 0) const Hairline(indent: 48),
              MergeSemantics(
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(Gap.l, Gap.m, Gap.l, Gap.m),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Padding(
                        padding: const EdgeInsets.only(top: 1),
                        child: GlyphView(glyph, color: Tone.textSoft),
                      ),
                      const SizedBox(width: Gap.m),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(title, style: Type.label),
                            Text(detail, style: Type.soft),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ],
        ),
      ),
      const SizedBox(height: Gap.m),
      Wrap(
        spacing: Gap.s,
        runSpacing: Gap.s,
        children: [
          SecondaryButton('Look again', onPressed: nova.lookAgain),
          SecondaryButton('Wi-Fi settings', onPressed: () => unawaited(nova.phone.openWifi())),
        ],
      ),
    ],
  );
}

class _AddressField extends StatelessWidget {
  const _AddressField({required this.controller, required this.problem, required this.onSubmit});

  final TextEditingController controller;
  final AddressProblem? problem;
  final VoidCallback onSubmit;

  @override
  Widget build(BuildContext context) {
    final trouble = switch (problem) {
      null => null,
      AddressProblem.unreadable => 'That is not an address. It looks like 192.168.1.5',
      AddressProblem.outside => 'That is a public address. Use the PC’s address in your network or its Tailscale address.',
    };
    OutlineInputBorder edge(Color color, double width) => OutlineInputBorder(
      borderRadius: Round.card,
      borderSide: BorderSide(color: color, width: width),
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SizedBox(height: Gap.s),
        const Text('Address of the PC', style: Type.label),
        const SizedBox(height: 2),
        const Text('Nova on the PC shows it in Settings, under Phone. A Tailscale address works from anywhere.', style: Type.soft),
        const SizedBox(height: 10),
        Semantics(
          label: 'Address of the PC',
          child: TextField(
            controller: controller,
            autofocus: true,
            scrollPadding: const EdgeInsets.fromLTRB(20, 20, 20, 150),
            autocorrect: false,
            enableSuggestions: false,
            keyboardType: TextInputType.visiblePassword,
            textInputAction: TextInputAction.go,
            onSubmitted: (_) => onSubmit(),
            style: Type.data.copyWith(fontSize: 16, color: Tone.text),
            decoration: InputDecoration(
              filled: true,
              fillColor: Tone.fill,
              isDense: true,
              hintText: '192.168.1.5',
              hintStyle: Type.data.copyWith(fontSize: 16, color: Tone.textSoft),
              contentPadding: const EdgeInsets.symmetric(horizontal: 14, vertical: 15),
              enabledBorder: edge(trouble == null ? Tone.lineStrong : Tone.danger, 1),
              focusedBorder: edge(trouble == null ? Tone.accent : Tone.danger, 2),
            ),
          ),
        ),
        if (trouble != null)
          Padding(
            padding: const EdgeInsets.only(top: Gap.s),
            child: Semantics(
              liveRegion: true,
              child: Text(trouble, style: Type.soft.copyWith(color: Tone.danger)),
            ),
          ),
        const SizedBox(height: Gap.m),
        PrimaryButton('Connect', onPressed: onSubmit),
      ],
    );
  }
}
