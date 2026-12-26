import 'dart:convert';

import 'address.dart';
import 'fingers.dart';
import 'json.dart';
import 'models.dart';
import 'voices.dart';

const protocolVersion = 1;
const longestMessage = 8000;

enum PcAction {
  volumeUp('volume_up'),
  volumeDown('volume_down'),
  mute('mute'),
  playPause('play_pause'),
  next('next'),
  previous('previous'),
  brightnessUp('brightness_up'),
  brightnessDown('brightness_down'),
  lock('lock'),
  showDesktop('show_desktop'),
  screenshot('screenshot');

  const PcAction(this.wire);

  final String wire;

  static PcAction? read(Object? value) {
    for (final action in values) {
      if (action.wire == value) return action;
    }
    return null;
  }
}

enum Denial {
  closed,
  busy,
  refused,
  timeout,
  unknown,
  version,
  bad,
  other;

  static Denial read(Object? value) => values.asNameMap()[value] ?? other;
}

sealed class Frame {
  const Frame();
}

class PairNonce extends Frame {
  const PairNonce(this.nonce);
  final List<int> nonce;
}

class Paired extends Frame {
  const Paired({required this.token, required this.id, required this.name});
  final String token;
  final String id;
  final String name;
}

class Denied extends Frame {
  const Denied(this.reason);
  final Denial reason;
}

class Welcome extends Frame {
  const Welcome({
    required this.name,
    required this.version,
    required this.messages,
    required this.state,
    this.question,
    this.task,
    this.health,
    this.voiceGender = VoiceGender.male,
    this.screenView,
    this.away,
  });
  final String name;
  final String version;
  final List<ChatMessage> messages;
  final PcState state;
  final String? question;
  final ScreenTask? task;
  final PcHealth? health;
  final VoiceGender voiceGender;
  final bool? screenView;
  final String? away;
}

class SettingsChanged extends Frame {
  const SettingsChanged(this.voiceGender, {this.screenView});
  final VoiceGender voiceGender;
  final bool? screenView;
}

enum ScreenAway {
  notAllowed,
  stopped,
  hidden,
  closed;

  static ScreenAway read(Object? value) => switch (value) {
    'not_allowed' => notAllowed,
    'stopped' => stopped,
    'hidden' => hidden,
    _ => closed,
  };
}

class ScreenOn extends Frame {
  const ScreenOn({required this.width, required this.height, required this.monitor, required this.monitors});
  final int width;
  final int height;
  final int monitor;
  final int monitors;
}

class ScreenOff extends Frame {
  const ScreenOff(this.why);
  final ScreenAway why;
}

class Did extends Frame {
  const Did({required this.action, required this.actionName, this.value, this.error});
  final PcAction? action;
  final String actionName;
  final int? value;
  final String? error;
}

class MessageAdded extends Frame {
  const MessageAdded(this.message);
  final ChatMessage message;
}

class TextGrew extends Frame {
  const TextGrew(this.id, this.text);
  final int id;
  final String text;
}

class TextRestarted extends Frame {
  const TextRestarted(this.id);
  final int id;
}

class MessageDone extends Frame {
  const MessageDone(this.message);
  final ChatMessage message;
}

class StateChanged extends Frame {
  const StateChanged(this.state);
  final PcState state;
}

class HealthChanged extends Frame {
  const HealthChanged(this.health);
  final PcHealth health;
}

class QuestionChanged extends Frame {
  const QuestionChanged(this.question);
  final String? question;
}

class TaskChanged extends Frame {
  const TaskChanged(this.task);
  final ScreenTask? task;
}

class LevelChanged extends Frame {
  const LevelChanged(this.level);
  final double level;
}

class ChatCleared extends Frame {
  const ChatCleared();
}

Frame? readFrame(String text) {
  final Json? json;
  try {
    json = asJson(jsonDecode(text));
  } on FormatException {
    return null;
  }
  if (json == null) return null;
  return switch (json['t']) {
    'pair_nonce' => _nonce(json['nonce']),
    'paired' => _paired(json),
    'denied' => Denied(Denial.read(json['reason'])),
    'welcome' => _welcome(json),
    'did' => _did(json),
    'screen_on' => _screenOn(json),
    'screen_off' => ScreenOff(ScreenAway.read(json['why'])),
    'event' => _event(asJson(json['event'])),
    _ => null,
  };
}

Frame? _nonce(Object? value) {
  final bytes = _bytes(value, 32);
  return bytes == null ? null : PairNonce(bytes);
}

Frame? _paired(Json json) {
  final token = asText(json['token']);
  if (_bytes(token, 32) == null) return null;
  return Paired(token: token, id: asText(json['id']), name: tidyName(json['name'], 'Your PC'));
}

List<int>? _bytes(Object? value, int length) {
  if (value is! String) return null;
  try {
    final bytes = base64.decode(value);
    return bytes.length == length ? bytes : null;
  } on FormatException {
    return null;
  }
}

Welcome _welcome(Json json) => Welcome(
  name: tidyName(json['name'], 'Your PC'),
  version: asText(json['version']),
  messages: [for (final message in asList(json['messages'])) ?ChatMessage.read(message)],
  state: PcState.read(json['state']),
  question: readQuestion(json['confirm']),
  task: ScreenTask.read(json['control']),
  health: PcHealth.read(json['system']),
  voiceGender: _voiceGender(json),
  screenView: _screenView(json),
  away: asList(json['addresses']).map(asText).where((host) => Address(host, defaultPort).isOverlay).firstOrNull,
);

Frame? _screenOn(Json json) {
  final (width, height) = (asInt(json['width']) ?? 0, asInt(json['height']) ?? 0);
  if (width < 1 || height < 1) return null;
  return ScreenOn(width: width, height: height, monitor: asInt(json['monitor']) ?? 0, monitors: asInt(json['monitors']) ?? 1);
}

bool? _screenView(Json json) {
  final value = asJson(json['settings'])?['screen_view'];
  return value is bool ? value : null;
}

VoiceGender _voiceGender(Json json) => VoiceGender.read(asJson(json['settings'])?['voice_gender']);

Did _did(Json json) =>
    Did(action: PcAction.read(json['action']), actionName: asText(json['action']), value: asInt(json['value']), error: asTextOrNull(json['error']));

Frame? _event(Json? event) {
  if (event == null) return null;
  switch (event['type']) {
    case 'message':
      final message = ChatMessage.read(event['message']);
      return message == null ? null : MessageAdded(message);
    case 'done':
      final message = ChatMessage.read(event['message']);
      return message == null ? null : MessageDone(message);
    case 'delta':
      final id = asInt(event['id']);
      return id == null ? null : TextGrew(id, asText(event['text']));
    case 'restart':
      final id = asInt(event['id']);
      return id == null ? null : TextRestarted(id);
    case 'state':
      return StateChanged(PcState.read(event['state']));
    case 'system':
      final health = PcHealth.read(event['system']);
      return health == null ? null : HealthChanged(health);
    case 'confirm':
      return QuestionChanged(readQuestion(event['confirm']));
    case 'control':
      return TaskChanged(ScreenTask.read(event['control']));
    case 'level':
      final level = asDouble(event['level']);
      return level == null ? null : LevelChanged((level / 100).clamp(0.0, 1.0));
    case 'settings':
      return SettingsChanged(_voiceGender(event), screenView: _screenView(event));
    case 'cleared':
      return const ChatCleared();
    default:
      return null;
  }
}

abstract final class Outgoing {
  static Json pair({required String device, required String name, required String commit}) => {
    't': 'pair',
    'v': protocolVersion,
    'device': device,
    'name': name,
    'commit': commit,
  };

  static Json reveal(List<int> nonce) => {'t': 'pair_reveal', 'nonce': base64.encode(nonce)};

  static Json hello({required String device, required String token}) => {'t': 'hello', 'v': protocolVersion, 'device': device, 'token': token};

  static Json say(String text) => {'t': 'say', 'text': text};

  static Json answer(bool yes) => {'t': 'answer', 'yes': yes};

  static const Json stop = {'t': 'stop'};

  static Json rest(Duration time) => {'t': 'rest', 'ms': time.inMilliseconds};

  static Json openFile(String path) => {'t': 'open_file', 'path': path};

  static Json act(PcAction action) => {'t': 'do', 'action': action.wire};

  static Json screenOpen(int monitor) => {'t': 'screen_open', 'monitor': monitor};

  static const Json screenClose = {'t': 'screen_close'};

  static Json screenSeen(int number) => {'t': 'screen_seen', 'n': number};

  static Json handMove(int x, int y) => {'t': 'hand', 'k': 'move', 'x': x, 'y': y};

  static Json handPress(Finger finger, {required bool down}) => {'t': 'hand', 'k': down ? 'down' : 'up', 'b': finger.name};

  static Json handWheel(int x, int y) => {'t': 'hand', 'k': 'wheel', 'x': x, 'y': y};

  static Json handText(String text) => {'t': 'hand', 'k': 'text', 's': text};

  static Json handKeys(String keys) => {'t': 'hand', 'k': 'keys', 's': keys};
}
