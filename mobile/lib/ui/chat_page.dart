import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../core/models.dart';
import '../state/nova.dart';
import 'chat_bar.dart';
import 'chat_layout.dart';
import 'chat_log.dart';
import 'chat_stage.dart';
import 'composer.dart';
import 'controls.dart';
import 'desk.dart';
import 'look.dart';
import 'notices.dart';
import 'opening.dart';
import 'parts.dart';
import 'pcs_page.dart';
import 'screen_page.dart';
import 'settings_page.dart';

enum _Shown { chat, settings, pcs }

class ChatPage extends StatefulWidget {
  const ChatPage({super.key, required this.nova});

  final Nova nova;

  @override
  State<ChatPage> createState() => _ChatPageState();
}

class _ChatPageState extends State<ChatPage> {
  final _entry = TextEditingController();
  final _focus = FocusNode();
  final _composer = GlobalKey();
  _Shown _shown = _Shown.chat;
  bool _moved = false;

  @override
  void dispose() {
    _entry.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _suggest(String phrase) {
    _entry.value = TextEditingValue(
      text: phrase,
      selection: TextSelection.collapsed(offset: phrase.length),
    );
    _focus.requestFocus();
  }

  void _show(_Shown next) {
    _focus.unfocus();
    setState(() {
      _shown = next;
      _moved = true;
    });
  }

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: _shown == _Shown.chat,
    onPopInvokedWithResult: (popped, _) {
      if (!popped) _show(_Shown.chat);
    },
    child: SafeArea(
      child: LayoutBuilder(
        builder: (context, size) => Arrive(
          key: ValueKey(_shown),
          animate: _moved,
          rise: 0,
          child: switch (_shown) {
            _Shown.chat => _chat(context, size),
            _Shown.settings => _page('Settings', SettingsPage(nova: widget.nova)),
            _Shown.pcs => _page('My PCs', PcsPage(nova: widget.nova, titled: false, onChosen: () => _show(_Shown.chat))),
          },
        ),
      ),
    ),
  );

  Widget _page(String title, Widget page) => Column(
    children: [
      PageBar(title, onBack: () => _show(_Shown.chat)),
      Expanded(child: page),
    ],
  );

  Widget _chat(BuildContext context, BoxConstraints size) {
    final nova = widget.nova;
    final wide = size.maxWidth >= Extent.spread;
    final column = _conversation(context, size, wide: wide);
    if (!wide) return column;
    return Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Expanded(child: column),
        DecoratedBox(
          decoration: const BoxDecoration(
            color: Tone.side,
            border: Border(left: BorderSide(color: Tone.line)),
          ),
          child: SizedBox(
            width: 320,
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(Gap.l),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Semantics(header: true, child: const Text('Quick controls', style: Type.heading)),
                  const SizedBox(height: Gap.xs),
                  ControlsPanel(nova: nova),
                ],
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _conversation(BuildContext context, BoxConstraints size, {required bool wide}) {
    final nova = widget.nova;
    final keyboard = keyboardOpen(context);
    final height = size.maxHeight;
    final width = size.maxWidth - (wide ? 321 : 0);
    final cramped = height < 300;
    final tight = keyboard || height < 480;
    final side = math.max(Gap.l, (width - Extent.chat) / 2);
    final text = MediaQuery.textScalerOf(context).scale(1);
    final lines = (height * 0.28 / (23 * text)).floor().clamp(1, tight ? 3 : 5);
    final empty = nova.talk.messages.isEmpty && nova.talk.own.isEmpty;
    final edge = EdgeInsets.symmetric(horizontal: math.max(Gap.m, side));
    return ChatLayout(
      parts: {
        if (!cramped)
          ChatPart.bar: ChatBar(
            nova: nova,
            onSettings: () => _show(_Shown.settings),
            onPcs: () => _show(_Shown.pcs),
            onScreen: () => unawaited(openScreen(context, nova)),
          ),
        ChatPart.notices: Notices(nova: nova, side: side),
        if (!empty)
          ChatPart.stage: ChatStage(
            nova: nova,
            stage: _stage(nova, tight: tight, height: height),
            openHeight: (height * 0.3).clamp(180, 280),
            side: side,
          ),
        ChatPart.log: AnimatedSwitcher(
          duration: Pace.page,
          child: empty
              ? Opening(key: const ValueKey('opening'), nova: nova, side: side, onSuggestion: _suggest)
              : ChatLog(key: const ValueKey('log'), nova: nova, side: side),
        ),
        ChatPart.desk: Desk(nova: nova, padding: edge),
        ChatPart.composer: Padding(
          padding: edge.copyWith(bottom: Gap.m),
          child: Composer(
            key: _composer,
            nova: nova,
            entry: _entry,
            focus: _focus,
            tight: tight,
            lines: lines,
            onControls: wide || keyboard ? null : () => openControls(context, nova),
          ),
        ),
      },
    );
  }

  StageSize _stage(Nova nova, {required bool tight, required double height}) {
    final mood = nova.mood;
    if (mood == CoreState.idle || height < 360) return StageSize.closed;
    final loud = mood == CoreState.speaking || mood == CoreState.listening;
    final busy = nova.talk.task != null || nova.talk.question != null;
    if (busy) return loud && height >= 700 ? StageSize.strip : StageSize.closed;
    return loud && !tight && height >= 600 ? StageSize.open : StageSize.strip;
  }
}
