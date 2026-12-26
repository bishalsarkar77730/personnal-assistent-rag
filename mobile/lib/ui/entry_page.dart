import 'package:flutter/material.dart';

import '../state/nova.dart';
import 'core_view.dart';
import 'entry_find.dart';
import 'entry_network.dart';
import 'entry_pair.dart';
import 'look.dart';
import 'parts.dart';

class EntryPage extends StatelessWidget {
  const EntryPage({super.key, required this.nova});

  final Nova nova;

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: nova.stage != Stage.pairing && !(nova.stage == Stage.finding && nova.adding),
    onPopInvokedWithResult: (popped, _) {
      if (popped) return;
      nova.stage == Stage.pairing ? nova.cancelPairing() : nova.stopAdding();
    },
    child: LayoutBuilder(
      builder: (context, size) {
        final keyboard = keyboardOpen(context);
        final helping = nova.stage == Stage.finding && nova.found.isEmpty && nova.lookedLong;
        final beside = size.maxWidth >= 640 && size.maxHeight < 560;
        final tall = size.maxHeight - MediaQuery.paddingOf(context).vertical;
        final core = keyboard
            ? 0.0
            : (beside ? (tall * 0.72).clamp(120.0, 260.0) : (tall < 520 ? 0.0 : (tall * (helping ? 0.17 : 0.29)).clamp(120.0, 260.0)));
        final content = _Content(nova: nova);
        return SafeArea(
          child: beside
              ? Row(
                  children: [
                    if (core > 0)
                      Expanded(
                        flex: 2,
                        child: Center(
                          child: _CoreStage(nova: nova, size: core),
                        ),
                      ),
                    Expanded(
                      flex: 3,
                      child: Center(
                        child: SingleChildScrollView(
                          padding: const EdgeInsets.fromLTRB(Gap.l, Gap.l, Gap.xl, Gap.l),
                          child: _Column(child: content),
                        ),
                      ),
                    ),
                  ],
                )
              : SingleChildScrollView(
                  child: ConstrainedBox(
                    constraints: BoxConstraints(minHeight: tall, minWidth: size.maxWidth),
                    child: Padding(
                      padding: const EdgeInsets.fromLTRB(20, Gap.l, 20, Gap.xl),
                      child: Column(
                        mainAxisAlignment: size.maxWidth >= 640 ? MainAxisAlignment.center : MainAxisAlignment.start,
                        children: [
                          if (core > 0) ...[_CoreStage(nova: nova, size: core), SizedBox(height: size.maxWidth >= 640 ? Gap.xxl : Gap.l)],
                          _Column(child: content),
                        ],
                      ),
                    ),
                  ),
                ),
        );
      },
    ),
  );
}

class _Column extends StatelessWidget {
  const _Column({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => ConstrainedBox(
    constraints: const BoxConstraints(maxWidth: Extent.entry),
    child: SizedBox(width: double.infinity, child: child),
  );
}

class _CoreStage extends StatelessWidget {
  const _CoreStage({required this.nova, required this.size});

  final Nova nova;
  final double size;

  @override
  Widget build(BuildContext context) => CustomPaint(
    painter: const DotGridPainter(),
    foregroundPainter: const TickPainter(),
    child: Padding(
      padding: const EdgeInsets.symmetric(horizontal: 28, vertical: 4),
      child: CoreView(size: size, state: nova.mood, assemble: true),
    ),
  );
}

class _Content extends StatelessWidget {
  const _Content({required this.nova});

  final Nova nova;

  @override
  Widget build(BuildContext context) => AnimatedSwitcher(
    duration: Pace.page,
    layoutBuilder: (current, previous) => Stack(alignment: Alignment.topLeft, children: [...previous, ?current]),
    child: switch (nova.stage) {
      Stage.networkAccess => NetworkContent(key: const ValueKey('network'), nova: nova),
      Stage.pairing => PairContent(key: const ValueKey('pair'), nova: nova),
      _ => FindContent(key: const ValueKey('find'), nova: nova),
    },
  );
}

class Brand extends StatelessWidget {
  const Brand({super.key});

  @override
  Widget build(BuildContext context) => const Padding(
    padding: EdgeInsets.only(bottom: Gap.xl),
    child: Row(
      children: [
        NovaMark(size: 28),
        SizedBox(width: 10),
        Flexible(child: Text('Nova', style: Type.title)),
      ],
    ),
  );
}
