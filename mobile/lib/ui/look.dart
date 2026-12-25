import 'package:flutter/material.dart';

abstract final class Tone {
  static const canvas = Color(0xFF070A10);
  static const side = Color(0xFF0A0E16);
  static const raised = Color(0xFF0E131D);
  static const fill = Color(0xFF131A26);
  static const hover = Color(0xFF1A2332);
  static const line = Color(0xFF1B2433);
  static const lineStrong = Color(0xFF2B384E);
  static const text = Color(0xFFE8EEF8);
  static const textSoft = Color(0xFF93A1B8);
  static const accent = Color(0xFF4D82FF);
  static const button = Color(0xFF1F5EFF);
  static const buttonPressed = Color(0xFF184FDB);
  static const onButton = Color(0xFFFFFFFF);
  static const tint = Color(0xFF0F1D3D);
  static const live = Color(0xFF7FE3FF);
  static const amber = Color(0xFFFFB86B);
  static const danger = Color(0xFFFF8A80);
  static const success = Color(0xFF4CC38A);
}

abstract final class Gap {
  static const xs = 4.0;
  static const s = 8.0;
  static const m = 12.0;
  static const l = 16.0;
  static const xl = 24.0;
  static const xxl = 32.0;
}

abstract final class Round {
  static const control = BorderRadius.all(Radius.circular(8));
  static const card = BorderRadius.all(Radius.circular(10));
  static const composer = BorderRadius.all(Radius.circular(14));
  static const bubble = BorderRadius.all(Radius.circular(16));
  static const sheet = BorderRadius.vertical(top: Radius.circular(16));
}

abstract final class Extent {
  static const touch = 48.0;
  static const bar = 56.0;
  static const chat = 760.0;
  static const page = 640.0;
  static const entry = 440.0;
  static const spread = 840.0;
}

abstract final class Pace {
  static const quick = Duration(milliseconds: 120);
  static const page = Duration(milliseconds: 140);
  static const arrive = Duration(milliseconds: 160);
  static const stage = Duration(milliseconds: 260);
}

const _sans = 'sans-serif';
const _tabular = [FontFeature.tabularFigures()];

abstract final class Type {
  static const greeting = TextStyle(
    fontFamily: _sans,
    color: Tone.text,
    fontSize: 27,
    height: 1.25,
    fontWeight: FontWeight.w600,
    letterSpacing: -0.4,
  );
  static const title = TextStyle(fontFamily: _sans, color: Tone.text, fontSize: 21, height: 1.3, fontWeight: FontWeight.w600, letterSpacing: -0.2);
  static const heading = TextStyle(fontFamily: _sans, color: Tone.text, fontSize: 16, height: 1.35, fontWeight: FontWeight.w600, letterSpacing: 0);
  static const talk = TextStyle(fontFamily: _sans, color: Tone.text, fontSize: 16, height: 1.55, letterSpacing: 0);
  static const label = TextStyle(fontFamily: _sans, color: Tone.text, fontSize: 15, height: 1.4, fontWeight: FontWeight.w500, letterSpacing: 0);
  static const body = TextStyle(fontFamily: _sans, color: Tone.text, fontSize: 15, height: 1.5, letterSpacing: 0);
  static const soft = TextStyle(fontFamily: _sans, color: Tone.textSoft, fontSize: 14, height: 1.45, letterSpacing: 0);
  static const meta = TextStyle(fontFamily: _sans, color: Tone.textSoft, fontSize: 12.5, height: 1.4, letterSpacing: 0.1, fontFeatures: _tabular);
  static const data = TextStyle(fontFamily: 'monospace', color: Tone.live, fontSize: 12.5, height: 1.4, letterSpacing: 0, fontFeatures: _tabular);
}

bool keyboardOpen(BuildContext context) {
  final view = View.of(context);
  return view.viewInsets.bottom > view.viewPadding.bottom;
}

OutlinedBorder focusable(Set<WidgetState> states, {BorderRadius radius = Round.control, BorderSide side = BorderSide.none}) => RoundedRectangleBorder(
  borderRadius: radius,
  side: states.contains(WidgetState.focused) ? const BorderSide(color: Tone.accent, width: 2) : side,
);

final overlayTone = WidgetStateProperty.resolveWith((states) {
  if (states.contains(WidgetState.pressed)) return Tone.text.withValues(alpha: 0.08);
  if (states.contains(WidgetState.hovered) || states.contains(WidgetState.focused)) return Tone.text.withValues(alpha: 0.05);
  return Colors.transparent;
});

ThemeData novaTheme() => ThemeData(
  brightness: Brightness.dark,
  useMaterial3: true,
  fontFamily: _sans,
  scaffoldBackgroundColor: Tone.canvas,
  canvasColor: Tone.canvas,
  highlightColor: Tone.text.withValues(alpha: 0.05),
  splashFactory: InkSparkle.splashFactory,
  colorScheme: const ColorScheme.dark(
    primary: Tone.accent,
    onPrimary: Tone.onButton,
    secondary: Tone.accent,
    onSecondary: Tone.onButton,
    surface: Tone.canvas,
    onSurface: Tone.text,
    onSurfaceVariant: Tone.textSoft,
    outline: Tone.lineStrong,
    outlineVariant: Tone.line,
    error: Tone.danger,
    surfaceTint: Colors.transparent,
  ),
  textSelectionTheme: TextSelectionThemeData(
    cursorColor: Tone.accent,
    selectionColor: Tone.accent.withValues(alpha: 0.35),
    selectionHandleColor: Tone.accent,
  ),
  bottomSheetTheme: const BottomSheetThemeData(
    backgroundColor: Tone.raised,
    modalBackgroundColor: Tone.raised,
    surfaceTintColor: Colors.transparent,
    modalBarrierColor: Color(0xB3000000),
    elevation: 0,
    shape: RoundedRectangleBorder(
      borderRadius: Round.sheet,
      side: BorderSide(color: Tone.lineStrong),
    ),
  ),
  textButtonTheme: TextButtonThemeData(
    style: ButtonStyle(
      overlayColor: overlayTone,
      shape: WidgetStateProperty.resolveWith(focusable),
      foregroundColor: const WidgetStatePropertyAll(Tone.text),
      minimumSize: const WidgetStatePropertyAll(Size(Extent.touch, Extent.touch)),
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      textStyle: const WidgetStatePropertyAll(Type.label),
      animationDuration: Pace.quick,
    ),
  ),
);
