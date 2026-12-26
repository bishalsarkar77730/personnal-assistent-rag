import 'json.dart';

class FileItem {
  const FileItem({required this.path, required this.name, required this.canOpen, this.folder});

  static FileItem? read(Object? value) {
    final json = asJson(value);
    final path = asTextOrNull(json?['path']);
    if (json == null || path == null) return null;
    return FileItem(
      path: path,
      name: asTextOrNull(json['name']) ?? path.split(RegExp(r'[\\/]')).last,
      canOpen: asBool(json['can_open']),
      folder: asTextOrNull(json['folder']),
    );
  }

  final String path;
  final String name;
  final bool canOpen;
  final String? folder;
}

class ChatMessage {
  const ChatMessage({
    required this.id,
    required this.fromUser,
    required this.text,
    this.at,
    this.streaming = false,
    this.source,
    this.files = const [],
  });

  static ChatMessage? read(Object? value) {
    final json = asJson(value);
    final id = asInt(json?['id']);
    final role = json?['role'];
    if (json == null || id == null || (role != 'user' && role != 'assistant')) return null;
    final at = asInt(json['at']);
    return ChatMessage(
      id: id,
      fromUser: role == 'user',
      text: asText(json['text']),
      at: at == null || at.abs() > 8640000000000000 ? null : DateTime.fromMillisecondsSinceEpoch(at),
      streaming: asBool(json['streaming']),
      source: asTextOrNull(json['source']),
      files: [for (final file in asList(json['files'])) ?FileItem.read(file)],
    );
  }

  final int id;
  final bool fromUser;
  final String text;
  final DateTime? at;
  final bool streaming;
  final String? source;
  final List<FileItem> files;

  bool get isEmpty => text.trim().isEmpty && files.isEmpty;

  ChatMessage withText(String text, {bool? streaming}) =>
      ChatMessage(id: id, fromUser: fromUser, text: text, at: at, streaming: streaming ?? this.streaming, source: source, files: files);
}

enum PcState {
  idle,
  thinking,
  searching,
  listening,
  speaking;

  static PcState read(Object? value) => values.asNameMap()[value] ?? idle;

  bool get busy => this == thinking || this == searching || this == speaking;
}

enum CoreState { idle, listening, thinking, searching, speaking }

enum ControlStatus {
  looking,
  acting,
  asking,
  paused,
  done,
  failed;

  static ControlStatus read(Object? value) => values.asNameMap()[value] ?? acting;

  bool get running => this != done && this != failed;
}

class ScreenTask {
  const ScreenTask({required this.task, required this.step, required this.status, this.guide = false});

  static ScreenTask? read(Object? value) {
    final json = asJson(value);
    if (json == null) return null;
    return ScreenTask(
      task: asText(json['task']),
      step: asText(json['step']),
      status: ControlStatus.read(json['status']),
      guide: asBool(json['guide']),
    );
  }

  final String task;
  final String step;
  final ControlStatus status;
  final bool guide;
}

class PcHealth {
  const PcHealth({this.cpu, this.ram, this.battery, this.charging = false, this.gaming = false});

  static PcHealth? read(Object? value) {
    final json = asJson(value);
    if (json == null) return null;
    return PcHealth(
      cpu: asDouble(json['cpu']),
      ram: asDouble(json['ram']),
      battery: asInt(json['battery']),
      charging: asBool(json['charging']),
      gaming: asBool(json['gaming']),
    );
  }

  final double? cpu;
  final double? ram;
  final int? battery;
  final bool charging;
  final bool gaming;
}

String? readQuestion(Object? value) => asTextOrNull(asJson(value)?['text']);

int byName(PairedPc one, PairedPc two) {
  String spread(String name) => name.toLowerCase().replaceAllMapped(RegExp(r'\d+'), (digits) => digits[0]!.padLeft(12, '0'));
  return spread(one.name).compareTo(spread(two.name));
}

class PairedPc {
  const PairedPc({
    required this.id,
    required this.name,
    required this.host,
    required this.port,
    required this.fingerprint,
    required this.token,
    this.away,
  });

  static PairedPc? read(Object? value) {
    final json = asJson(value);
    final host = asTextOrNull(json?['host']);
    final port = asInt(json?['port']);
    final fingerprint = asTextOrNull(json?['fp']);
    final token = asTextOrNull(json?['token']);
    if (json == null || host == null || port == null || fingerprint == null || token == null) return null;
    return PairedPc(
      id: asText(json['id']),
      name: tidyName(json['name'], 'Your PC'),
      host: host,
      port: port,
      fingerprint: fingerprint,
      token: token,
      away: asTextOrNull(json['away']),
    );
  }

  final String id;
  final String name;
  final String host;
  final int port;
  final String fingerprint;
  final String token;
  final String? away;

  PairedPc moved({String? host, int? port, String? name, String? away}) => PairedPc(
    id: id,
    name: name ?? this.name,
    host: host ?? this.host,
    port: port ?? this.port,
    fingerprint: fingerprint,
    token: token,
    away: away ?? this.away,
  );

  Json toJson() => {'id': id, 'name': name, 'host': host, 'port': port, 'fp': fingerprint, 'token': token, 'away': ?away};
}
