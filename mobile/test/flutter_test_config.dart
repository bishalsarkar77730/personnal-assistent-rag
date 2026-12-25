import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

Future<void> testExecutable(FutureOr<void> Function() testMain) async {
  TestWidgetsFlutterBinding.ensureInitialized();
  HttpOverrides.global = null;
  final folder = '${Platform.environment['FLUTTER_ROOT']}/bin/cache/artifacts/material_fonts';
  final font = File('$folder/Roboto-Regular.ttf');
  if (font.existsSync()) {
    for (final family in ['sans-serif', 'serif', 'monospace', 'Roboto']) {
      final loader = FontLoader(family)..addFont(font.readAsBytes().then((bytes) => ByteData.sublistView(bytes)));
      await loader.load();
    }
  }
  await testMain();
}
