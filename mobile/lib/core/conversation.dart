import 'frames.dart';
import 'models.dart';

const keptMessages = 200;

enum Delivery { sending, notSent, unconfirmed }

class OwnLine {
  const OwnLine({required this.key, required this.text, required this.delivery, this.after = -1});

  final int key;
  final String text;
  final Delivery delivery;
  final int after;

  OwnLine marked(Delivery delivery) => OwnLine(key: key, text: text, delivery: delivery, after: after);
}

class Conversation {
  const Conversation({
    this.messages = const [],
    this.own = const [],
    this.state = PcState.idle,
    this.question,
    this.task,
    this.health,
    this.loaded = false,
    this.nextKey = 1,
  });

  final List<ChatMessage> messages;
  final List<OwnLine> own;
  final PcState state;
  final String? question;
  final ScreenTask? task;
  final PcHealth? health;
  final bool loaded;
  final int nextKey;

  bool get streaming => messages.isNotEmpty && messages.last.streaming;

  bool get taskRunning => task?.status.running ?? false;

  bool get busy => state.busy || streaming || taskRunning;

  Conversation _with({
    List<ChatMessage>? messages,
    List<OwnLine>? own,
    PcState? state,
    String? Function()? question,
    ScreenTask? Function()? task,
    PcHealth? Function()? health,
    bool? loaded,
    int? nextKey,
  }) => Conversation(
    messages: messages ?? this.messages,
    own: own ?? this.own,
    state: state ?? this.state,
    question: question == null ? this.question : question(),
    task: task == null ? this.task : task(),
    health: health == null ? this.health : health(),
    loaded: loaded ?? this.loaded,
    nextKey: nextKey ?? this.nextKey,
  );

  Conversation apply(Frame frame) => switch (frame) {
    Welcome() => _welcome(frame),
    MessageAdded(:final message) => _put(message),
    MessageDone(:final message) => _put(message.withText(message.text, streaming: false)),
    TextGrew(:final id, :final text) => _change(id, (old) => old.withText(old.text + text)),
    TextRestarted(:final id) => _change(id, (old) => old.withText('', streaming: true)),
    StateChanged(:final state) => _with(state: state),
    HealthChanged(:final health) => _with(health: () => health),
    QuestionChanged(:final question) => _with(question: () => question),
    TaskChanged(:final task) => _with(task: () => task),
    ChatCleared() => _with(messages: const [], own: const []),
    LevelChanged() || SettingsChanged() || ScreenOn() || ScreenOff() || Did() || Denied() || Paired() || PairNonce() => this,
  };

  Conversation _welcome(Welcome frame) {
    final fresh = frame.messages.length > keptMessages ? frame.messages.sublist(frame.messages.length - keptMessages) : frame.messages;
    final newest = fresh.isEmpty ? -1 : fresh.last.id;
    final arrived = [
      for (final message in fresh)
        if (message.fromUser) message,
    ];
    final waiting = <OwnLine>[];
    for (final line in own) {
      final at = line.delivery == Delivery.notSent
          ? -1
          : arrived.lastIndexWhere((message) => _same(message.text, line.text) && (message.id > line.after || newest < line.after));
      if (at < 0) {
        waiting.add(line.delivery == Delivery.notSent ? line : line.marked(Delivery.notSent));
      } else {
        arrived.removeAt(at);
      }
    }
    return Conversation(
      messages: fresh,
      own: waiting,
      state: frame.state,
      question: frame.question,
      task: frame.task,
      health: frame.health,
      loaded: true,
      nextKey: nextKey,
    );
  }

  Conversation _put(ChatMessage message) {
    final at = messages.indexWhere((old) => old.id == message.id);
    if (at >= 0) return _with(messages: [...messages]..[at] = message);
    var next = [...messages, message];
    if (next.length > keptMessages) next = next.sublist(next.length - keptMessages);
    if (!message.fromUser) return _with(messages: next);
    final echo = own.indexWhere((line) => line.delivery != Delivery.notSent && _same(line.text, message.text));
    return _with(messages: next, own: echo < 0 ? own : ([...own]..removeAt(echo)));
  }

  Conversation _change(int id, ChatMessage Function(ChatMessage) change) {
    final at = messages.indexWhere((old) => old.id == id);
    if (at < 0) return this;
    return _with(messages: [...messages]..[at] = change(messages[at]));
  }

  Conversation wrote(String text, {required bool sent}) => _with(
    own: [
      ...own,
      OwnLine(key: nextKey, text: text, delivery: sent ? Delivery.sending : Delivery.notSent, after: messages.isEmpty ? -1 : messages.last.id),
    ],
    nextKey: nextKey + 1,
  );

  Conversation mark(int key, Delivery delivery) =>
      _with(own: [for (final line in own) line.key == key && line.delivery != delivery ? line.marked(delivery) : line]);

  Conversation without(int key) => _with(
    own: [
      for (final line in own)
        if (line.key != key) line,
    ],
  );

  Conversation answered() => _with(question: () => null);

  Conversation disconnected() => _with(
    own: [for (final line in own) line.delivery == Delivery.sending ? line.marked(Delivery.unconfirmed) : line],
    messages: [for (final message in messages) message.streaming ? message.withText(message.text, streaming: false) : message],
    state: PcState.idle,
    question: () => null,
    task: () => null,
    health: () => null,
  );
}

bool _same(String a, String b) => _flat(a) == _flat(b);

String _flat(String text) => text.replaceAll(RegExp(r'\s+'), ' ').trim();
