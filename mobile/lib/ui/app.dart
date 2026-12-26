import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../state/nova.dart';
import 'chat_page.dart';
import 'entry_page.dart';
import 'look.dart';
import 'pcs_page.dart';

class NovaApp extends StatefulWidget {
  const NovaApp({super.key, required this.nova});

  final Nova nova;

  @override
  State<NovaApp> createState() => _NovaAppState();
}

class _NovaAppState extends State<NovaApp> {
  late final AppLifecycleListener _life;
  final _pages = GlobalKey<NavigatorState>();
  Stage _stage = Stage.starting;

  @override
  void initState() {
    super.initState();
    _stage = widget.nova.stage;
    _life = AppLifecycleListener(onShow: () => unawaited(widget.nova.woke()), onHide: widget.nova.slept);
    widget.nova.addListener(_moved);
  }

  @override
  void dispose() {
    widget.nova.removeListener(_moved);
    _life.dispose();
    super.dispose();
  }

  void _moved() {
    final next = widget.nova.stage;
    if (_stage == Stage.talking && next != Stage.talking) _pages.currentState?.popUntil((page) => page.isFirst);
    _stage = next;
  }

  @override
  Widget build(BuildContext context) => MaterialApp(
    title: 'Nova',
    navigatorKey: _pages,
    debugShowCheckedModeBanner: false,
    theme: novaTheme(),
    themeMode: ThemeMode.dark,
    home: AnnotatedRegion<SystemUiOverlayStyle>(
      value: SystemUiOverlayStyle.light.copyWith(
        statusBarColor: Colors.transparent,
        systemNavigationBarColor: Colors.transparent,
        systemNavigationBarIconBrightness: Brightness.light,
        systemNavigationBarContrastEnforced: false,
      ),
      child: Scaffold(
        body: DefaultTextStyle(
          style: Type.body,
          child: ListenableBuilder(
            listenable: widget.nova,
            builder: (context, _) => switch (widget.nova.stage) {
              Stage.starting => const SizedBox.expand(),
              Stage.choosing => SafeArea(child: PcsPage(nova: widget.nova)),
              Stage.talking => ChatPage(nova: widget.nova),
              _ => EntryPage(nova: widget.nova),
            },
          ),
        ),
      ),
    ),
  );
}
