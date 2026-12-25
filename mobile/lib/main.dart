import 'dart:async';

import 'package:flutter/widgets.dart';

import 'platform/phone.dart';
import 'state/nova.dart';
import 'ui/app.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  final nova = Nova(phone: AndroidPhone());
  unawaited(nova.begin());
  runApp(NovaApp(nova: nova));
}
