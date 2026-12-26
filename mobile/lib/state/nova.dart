import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../core/address.dart';
import '../core/conversation.dart';
import '../core/frames.dart';
import '../core/markdown.dart';
import '../core/models.dart';
import '../core/voices.dart';
import '../link/discovery.dart';
import '../link/link.dart';
import '../link/pairing.dart';
import '../link/wire.dart';
import '../platform/phone.dart';
import '../platform/store.dart';
import 'remote.dart';
import 'words.dart';

enum Stage { starting, networkAccess, choosing, finding, pairing, talking }

enum Hearing { off, starting, listening, finishing }

enum NoticeFix { none, appSettings, wifi }

class Notice {
  const Notice(this.text, {this.fix = NoticeFix.none, this.problem = true});

  final String text;
  final NoticeFix fix;
  final bool problem;
}

class Outcome {
  const Outcome({this.waiting = false, this.value, this.text, this.problem = false});

  final bool waiting;
  final int? value;
  final String? text;
  final bool problem;
}

const _grace = Duration(seconds: 20);

class Nova extends ChangeNotifier {
  Nova({required this.phone, PcFinder? finder, this.dial = Wire.open}) : store = Store(phone), finder = finder ?? Discovery(phone);

  final Phone phone;
  final Store store;
  final PcFinder finder;
  final Dial dial;
  late final remote = RemoteScreen(send: (message) => _link?.send(message) ?? false);
  bool? screenView;

  Stage stage = Stage.starting;
  Access networkAccess = Access.granted;
  Explained? farewell;
  Notice? _notice;
  Timer? _noticeOver;
  Notice? get notice => _notice;
  set notice(Notice? next) {
    _noticeOver?.cancel();
    _notice = next;
    if (next == null || next.problem) return;
    _noticeOver = Timer(const Duration(seconds: 5), () {
      _notice = null;
      _tell();
    });
  }

  List<PairedPc> pcs = const [];
  final presence = <String, bool>{};
  List<FoundPc> found = const [];
  bool lookedLong = false;

  PairingStep? pairingStep;
  String pairingName = '';

  Conversation talk = const Conversation();
  LinkStatus status = LinkStatus.connecting;
  bool answering = false;
  final outcomes = <PcAction, Outcome>{};

  SpeechLanguage language = SpeechLanguage.both;
  bool readAloud = true;
  bool _askedElsewhere = false;
  String? _asked;
  bool _roomTaken = false;
  bool voiceSpeaking = false;
  VoiceGender voiceGender = VoiceGender.male;
  int _reading = 0;
  Hearing hearing = Hearing.off;
  String heard = '';
  final level = ValueNotifier<double?>(null);
  DateTime? _levelAt;

  CoreState get mood {
    if (stage == Stage.finding) return found.isEmpty ? CoreState.searching : CoreState.idle;
    if (stage == Stage.pairing) return pairingStep is PairingConnecting ? CoreState.thinking : CoreState.idle;
    if (hearing == Hearing.finishing) return CoreState.thinking;
    if (hearing != Hearing.off) return CoreState.listening;
    if (voiceSpeaking) return CoreState.speaking;
    return switch (talk.state) {
      PcState.speaking => CoreState.speaking,
      PcState.listening => CoreState.listening,
      PcState.searching => CoreState.searching,
      PcState.thinking => CoreState.thinking,
      PcState.idle => talk.streaming || talk.taskRunning ? CoreState.thinking : CoreState.idle,
    };
  }

  void _measured(double value) {
    level.value = value;
    _levelAt = DateTime.now();
  }

  void _trustLevel() {
    final at = _levelAt;
    if (at == null || DateTime.now().difference(at) > const Duration(milliseconds: 400)) level.value = null;
  }

  String _deviceId = '';
  Link? _link;
  Pairing? _pairing;
  FoundPc? _pairingTarget;
  StreamSubscription<FoundPc>? _search;
  Timer? _searchAgain;
  Timer? _searchLong;
  Timer? _goodnight;
  StreamSubscription<FoundPc>? _roll;
  Timer? _rollAgain;
  bool _rolling = false;
  bool _adding = false;
  bool _network = true;
  final _lineTimers = <int, Timer>{};
  final _outcomeTimers = <PcAction, Timer>{};
  final _subscriptions = <StreamSubscription<Object?>>[];
  DateTime? _sleptAt;
  bool _awake = true;
  bool _disposed = false;

  PairedPc? get pc => _link?.pc;
  bool get online => status == LinkStatus.online;
  bool get adding => pcs.isNotEmpty;
  bool get onTheRoad => _link?.onTheRoad ?? false;

  Future<void> begin() async {
    _subscriptions
      ..add(phone.networkChanges.listen(_networkChanged))
      ..add(phone.speech.listen(_speechHeard))
      ..add(phone.voice.listen(_voiceChanged));
    _deviceId = await store.deviceId();
    language = await store.language();
    readAloud = await store.readAloud();
    networkAccess = await phone.access('network');
    PairedPc? known;
    try {
      known = await store.pc();
    } on DamagedStore {
      await store.forgetPc();
      farewell = const Explained('Pair this phone again', 'The saved key for your PC could not be read on this phone, so it was deleted.');
    }
    pcs = _with(await store.pcs(), known);
    if (known != null) _link = _linkTo(known);
    _enter();
  }

  void _enter() {
    if (networkAccess != Access.granted) {
      stage = Stage.networkAccess;
    } else if (_adding) {
      stage = Stage.finding;
      _look();
    } else if (_link != null) {
      stage = Stage.talking;
      if (_awake) _link?.start();
    } else if (pcs.isNotEmpty) {
      stage = Stage.choosing;
    } else {
      stage = Stage.finding;
      _look();
    }
    _tell();
  }

  static List<PairedPc> _with(List<PairedPc> pcs, PairedPc? pc) => [
    for (final old in pcs)
      if (pc == null || (old.fingerprint != pc.fingerprint && (old.id.isEmpty || old.id != pc.id))) old,
    ?pc,
  ]..sort(byName);

  void _keep(PairedPc pc) {
    pcs = _with(pcs, pc);
    unawaited(store.savePcs(pcs).catchError((Object _) {}));
    unawaited(store.savePc(pc).catchError((Object _) {}));
  }

  void _part() {
    final link = _link;
    remote.close();
    link?.rest();
    cancelListening();
    quiet();
    _cancelLineTimers();
    for (final timer in _outcomeTimers.values) {
      timer.cancel();
    }
    _outcomeTimers.clear();
    outcomes.clear();
    talk = const Conversation();
    status = LinkStatus.connecting;
    screenView = null;
    answering = false;
    notice = null;
    farewell = null;
  }

  void switchTo(PairedPc next) {
    if (stage == Stage.talking && pc?.fingerprint == next.fingerprint) return connectNow();
    _part();
    _adding = false;
    _stopLooking();
    _link = _linkTo(next);
    _keep(next);
    _enter();
  }

  void addPc() {
    _part();
    _adding = true;
    _enter();
  }

  void stopAdding() {
    _stopLooking();
    farewell = null;
    _adding = false;
    _enter();
  }

  void watchPcs() {
    if (_rolling) return;
    _rolling = true;
    unawaited(_callRoll());
  }

  void unwatchPcs() {
    _rolling = false;
    _rollAgain?.cancel();
    unawaited(_roll?.cancel());
    _roll = null;
    presence.clear();
  }

  Future<void> _callRoll() async {
    if (!_rolling || _disposed) return;
    final busy = !_awake || status == LinkStatus.connecting && stage == Stage.talking;
    if (busy) {
      _rollAgain = Timer(const Duration(seconds: 1), () => unawaited(_callRoll()));
      return;
    }
    try {
      await phone.useLocal(false);
    } on PlatformException {
      _rolling = false;
      return;
    }
    if (!_rolling || _disposed) return;
    final here = <String>{};
    _roll = finder
        .search(
          also: [
            for (final pc in pcs) ...[pc.host, ?pc.away],
          ],
          lasting: const Duration(seconds: 3),
        )
        .listen(
          (answer) {
            if (!here.add(answer.id) || presence[answer.id] == true) return;
            presence[answer.id] = true;
            _tell();
          },
          onDone: () {
            for (final pc in pcs) {
              presence[pc.id] = here.contains(pc.id);
            }
            _tell();
            if (_rolling) _rollAgain = Timer(const Duration(seconds: 6), () => unawaited(_callRoll()));
          },
        );
  }

  void _tell() {
    _shareTheRoom();
    if (!_disposed) notifyListeners();
  }

  void _shareTheRoom() {
    final busy = hearing != Hearing.off || voiceSpeaking;
    if (busy == _roomTaken) return;
    _roomTaken = busy;
    _link?.send(Outgoing.rest(busy ? const Duration(minutes: 1) : const Duration(milliseconds: 1500)));
  }

  Future<void> askNetworkAccess() async {
    if (networkAccess == Access.blocked && _askedNetwork) {
      await phone.openSettings();
      return;
    }
    _askedNetwork = true;
    networkAccess = await phone.askAccess('network');
    _enter();
  }

  bool _askedNetwork = false;
  bool get networkNeedsSettings => _askedNetwork && networkAccess == Access.blocked;

  Future<void> woke() async {
    _goodnight?.cancel();
    final slept = !_awake;
    _awake = true;
    if (stage == Stage.starting) return;
    final access = await phone.access('network');
    if (access == Access.granted && networkAccess != Access.granted) {
      networkAccess = access;
      return _enter();
    }
    if (access != Access.granted && networkAccess == Access.granted) {
      networkAccess = access;
      _link?.rest();
      _stopLooking();
      return _enter();
    }
    final away = _sleptAt == null ? Duration.zero : DateTime.now().difference(_sleptAt!);
    _sleptAt = null;
    if (stage == Stage.talking && (slept || away >= _grace)) {
      _link?.rest();
      _link?.start();
    }
    if (online) {
      remote.resume();
    } else {
      remote.awake();
    }
    if (slept && stage == Stage.finding) _look();
  }

  void slept() {
    remote.pause();
    _stopLooking();
    cancelListening();
    quiet();
    _goodnight?.cancel();
    _sleptAt = DateTime.now();
    _goodnight = Timer(_grace, () {
      _awake = false;
      _link?.rest();
    });
    if (stage == Stage.finding) _awake = false;
  }

  void _look() {
    _stopLooking();
    found = const [];
    lookedLong = false;
    _searchLong = Timer(const Duration(seconds: 6), () {
      lookedLong = true;
      _tell();
    });
    _lookOnce();
  }

  void lookAgain() {
    _look();
    _tell();
  }

  void _lookOnce() {
    unawaited(phone.useLocal(true).then((_) {}, onError: (Object _) {}));
    final now = <String>{};
    _search = finder.search().listen(
      (pc) {
        if (pcs.any((old) => old.id == pc.id)) return;
        now.add(pc.id);
        final at = found.indexWhere((old) => old.id == pc.id);
        found = at < 0 ? [...found, pc] : ([...found]..[at] = pc);
        _tell();
      },
      onDone: () {
        if (stage != Stage.finding) return;
        found = [
          for (final pc in found)
            if (now.contains(pc.id)) pc,
        ];
        _tell();
        _searchAgain = Timer(const Duration(milliseconds: 1500), _lookOnce);
      },
    );
  }

  void _stopLooking() {
    unawaited(_search?.cancel());
    _search = null;
    _searchAgain?.cancel();
    _searchLong?.cancel();
  }

  Future<void> pairAt(Address address, {required bool portGiven}) async {
    _stopLooking();
    await _prepare(address);
    final search = finder.search(also: [address.host], lasting: const Duration(milliseconds: 1200));
    FoundPc? answer;
    pairingName = address.host;
    pairingStep = const PairingConnecting();
    stage = Stage.pairing;
    farewell = null;
    _tell();
    await for (final pc in search) {
      if (pc.address.host == address.host) {
        answer = pc;
        break;
      }
    }
    if (stage != Stage.pairing) return;
    final target = portGiven ? address : Address(address.host, answer?.address.port ?? address.port);
    await pair(FoundPc(id: answer?.id ?? '', name: answer?.name ?? address.host, address: target));
  }

  Future<void> pair(FoundPc target) async {
    _stopLooking();
    _pairing?.cancel();
    _pairingTarget = target;
    pairingName = target.name;
    pairingStep = const PairingConnecting();
    farewell = null;
    stage = Stage.pairing;
    _tell();
    await _prepare(target.address);
    if (stage != Stage.pairing) return;
    final pairing = Pairing(
      address: target.address,
      deviceId: _deviceId,
      deviceName: tidyPhoneName(await phone.deviceName()),
      dial: dial,
      onStep: _pairingMoved,
    );
    _pairing = pairing;
    await pairing.start();
  }

  Future<void> pairAgain() async {
    final target = _pairingTarget;
    if (target == null) return cancelPairing();
    await pair(target);
  }

  void cancelPairing() {
    _pairing?.cancel();
    _pairing = null;
    pairingStep = null;
    stage = Stage.finding;
    _look();
    _tell();
  }

  Future<void> _pairingMoved(PairingStep step) async {
    if (step is! PairingDone) {
      pairingStep = step;
      return _tell();
    }
    _pairing = null;
    pairingStep = null;
    talk = const Conversation();
    final link = _linkTo(step.pc);
    _link = link;
    _adding = false;
    pcs = _with(pcs, step.pc);
    stage = Stage.talking;
    link.adopt(step.wire);
    _tell();
    try {
      await store.savePcs(pcs);
      await store.savePc(step.pc);
    } on PlatformException {
      notice = const Notice('This phone could not store the key, so you will have to pair again next time.');
      _tell();
    }
  }

  Link _linkTo(PairedPc pc) => Link(
    pc: pc,
    deviceId: _deviceId,
    finder: finder,
    dial: dial,
    beforeDial: _prepare,
    onStatus: _statusChanged,
    onFrame: _framed,
    onPicture: remote.picture,
    onMoved: _keep,
    hasNetwork: _network,
  );

  Future<void> _prepare(Address address) async {
    try {
      await phone.useLocal(!address.isOverlay);
    } on PlatformException {
      return;
    }
  }

  void _networkChanged(bool available) {
    _network = available;
    _link?.networkChanged(available);
    if (available && stage == Stage.finding && _awake) _look();
    _tell();
  }

  void _statusChanged(LinkStatus next) {
    final before = status;
    status = next;
    if (next == LinkStatus.online) scheduleMicrotask(remote.connected);
    if (before == LinkStatus.online) {
      remote.lost();
      talk = talk.disconnected();
      answering = false;
      _cancelLineTimers();
      for (final entry in [...outcomes.entries]) {
        if (entry.value.waiting) _settle(entry.key, const Outcome(text: 'The connection was lost before the PC answered.', problem: true));
      }
    }
    if (next == LinkStatus.removed) {
      final name = pc?.name ?? 'The PC';
      unawaited(_leave(Explained('$name removed this phone', 'It can no longer control the PC. To use it again, pair it once more.')));
      return;
    }
    _tell();
  }

  @visibleForTesting
  void receive(Frame frame) => _framed(frame);

  void _framed(Frame frame) {
    if (frame is LevelChanged) {
      if (hearing == Hearing.off && !voiceSpeaking) _measured(frame.level);
      return;
    }
    if (frame is ScreenOn) return remote.shown(frame);
    if (frame is ScreenOff) return remote.hidden(frame.why);
    _trustLevel();
    talk = talk.apply(frame);
    switch (frame) {
      case Did():
        _did(frame);
      case Welcome(voiceGender: final gender, screenView: final view) || SettingsChanged(voiceGender: final gender, screenView: final view):
        voiceGender = gender;
        screenView = view;
        remote.allowed(view);
      case QuestionChanged():
        answering = false;
      case MessageDone(:final message):
        _readOut(message);
      case MessageAdded(:final message):
        if (message.fromUser) _askedElsewhere = message.text != _asked;
        if (!message.streaming) _readOut(message);
      case StateChanged(:final state):
        if (state == PcState.thinking || state == PcState.searching) quiet();
      default:
        break;
    }
    _tell();
  }

  void _readOut(ChatMessage message) {
    if (!readAloud || _askedElsewhere || message.fromUser || !_awake) return;
    final text = spokenText(message.text);
    if (text.isEmpty) return;
    unawaited(_readWith(text, languageOf(text), ++_reading).catchError((Object _) {}));
  }

  Future<void> _readWith(String text, String language, int turn) async {
    final voices = await phone.voices(language).onError((_, _) => const []);
    if (turn != _reading || _disposed) return;
    await phone.speak(text, language, voiceName: chooseVoice(voices, voiceGender));
  }

  void quiet() {
    _reading++;
    if (!voiceSpeaking && !readAloud) return;
    voiceSpeaking = false;
    unawaited(phone.stopSpeaking().catchError((Object _) {}));
  }

  bool say(String typed) {
    final text = typed.trim();
    if (text.isEmpty || text.length > longestMessage) return false;
    quiet();
    _asked = text;
    _askedElsewhere = false;
    final sent = _link?.send(Outgoing.say(text)) ?? false;
    final key = talk.nextKey;
    talk = talk.wrote(text, sent: sent);
    if (sent) {
      _lineTimers[key] = Timer(const Duration(seconds: 12), () {
        _lineTimers.remove(key);
        talk = talk.mark(key, Delivery.unconfirmed);
        _tell();
      });
    }
    _tell();
    return true;
  }

  void sayAgain(OwnLine line) {
    talk = talk.without(line.key);
    say(line.text);
  }

  void dropLine(OwnLine line) {
    talk = talk.without(line.key);
    _tell();
  }

  void answer(bool yes) {
    if (answering) return;
    answering = _link?.send(Outgoing.answer(yes)) ?? false;
    if (answering) _askedElsewhere = false;
    if (!answering) notice = const Notice('Your answer was not sent. The PC is not connected.');
    _tell();
  }

  void stop() {
    quiet();
    if (!(_link?.send(Outgoing.stop) ?? false)) notice = const Notice('Stop was not sent. The PC is not connected.');
    _tell();
  }

  void openFile(FileItem file) {
    final sent = _link?.send(Outgoing.openFile(file.path)) ?? false;
    notice = sent ? Notice('Asked the PC to open ${file.name}.', problem: false) : Notice('${file.name} was not opened. The PC is not connected.');
    _tell();
  }

  Future<void> openLink(String url) async {
    if (await phone.openLink(url)) return;
    notice = const Notice('No app on this phone can open that link.');
    _tell();
  }

  void act(PcAction action) {
    final sent = _link?.send(Outgoing.act(action)) ?? false;
    if (!sent) return _settle(action, const Outcome(text: 'Not sent. The PC is not connected.', problem: true));
    outcomes[action] = Outcome(waiting: true, value: outcomes[action]?.value);
    _outcomeTimers[action]?.cancel();
    _outcomeTimers[action] = Timer(const Duration(seconds: 10), () => _settle(action, const Outcome(text: 'The PC did not answer.', problem: true)));
    _tell();
  }

  void _did(Did did) {
    final action = did.action;
    final error = did.error;
    if (action == null) {
      if (error != null) notice = Notice(error);
      return;
    }
    _settle(action, error == null ? Outcome(value: did.value, text: actionDone(action, did.value)) : Outcome(text: error, problem: true));
  }

  void _settle(PcAction action, Outcome outcome) {
    _outcomeTimers.remove(action)?.cancel();
    outcomes.remove(action);
    outcomes[action] = outcome;
    _tell();
  }

  void _cancelLineTimers() {
    for (final timer in _lineTimers.values) {
      timer.cancel();
    }
    _lineTimers.clear();
  }

  void dismissNotice() {
    notice = null;
    _tell();
  }

  Future<void> fixNotice() async {
    final fix = notice?.fix;
    dismissNotice();
    if (fix == NoticeFix.appSettings) await phone.openSettings();
    if (fix == NoticeFix.wifi) await phone.openWifi();
  }

  void connectNow() => _link?.start();

  Future<void> chooseLanguage(SpeechLanguage next) async {
    if (hearing != Hearing.off) cancelListening();
    language = next;
    _tell();
    await store.saveLanguage(next);
  }

  Future<void> chooseReadAloud(bool on) async {
    if (!on) quiet();
    readAloud = on;
    _tell();
    await store.saveReadAloud(on);
  }

  Future<void> speak() async {
    if (hearing == Hearing.starting) return cancelListening();
    if (hearing == Hearing.listening) {
      hearing = Hearing.finishing;
      _tell();
      return phone.finishListening();
    }
    if (hearing == Hearing.finishing) return;
    quiet();
    notice = null;
    if (await phone.access('microphone') != Access.granted) {
      final access = await phone.askAccess('microphone');
      if (access != Access.granted) {
        notice = Notice(
          access == Access.blocked
              ? 'Nova may not use the microphone. Allow it in the phone’s settings, or type instead.'
              : 'Without the microphone you can still type to Nova.',
          fix: access == Access.blocked ? NoticeFix.appSettings : NoticeFix.none,
        );
        return _tell();
      }
    }
    heard = '';
    hearing = Hearing.starting;
    _tell();
    if (await phone.listen(language.tag)) return;
    hearing = Hearing.off;
    notice = const Notice('This phone has no speech recognition. Install or enable “Speech Recognition & Synthesis” from Google, or type instead.');
    _tell();
  }

  void cancelListening() {
    if (hearing == Hearing.off) return;
    hearing = Hearing.off;
    heard = '';
    level.value = null;
    unawaited(phone.cancelListening().catchError((Object _) {}));
    _tell();
  }

  void _speechHeard(SpeechEvent event) {
    if (hearing == Hearing.off) return;
    if (event.kind == SpeechKind.level) return _measured(event.level);
    switch (event.kind) {
      case SpeechKind.level:
        return;
      case SpeechKind.ready:
        hearing = Hearing.listening;
      case SpeechKind.partial:
        heard = event.text;
      case SpeechKind.ended:
        hearing = Hearing.finishing;
      case SpeechKind.heard:
        hearing = Hearing.off;
        heard = '';
        level.value = null;
        say(event.text);
      case SpeechKind.failed:
        hearing = Hearing.off;
        heard = '';
        level.value = null;
        notice = Notice(
          speechProblem(event.text, language.full),
          fix: event.text == 'permission' ? NoticeFix.appSettings : NoticeFix.none,
          problem: event.text != 'nothing',
        );
    }
    _tell();
  }

  void _voiceChanged(VoiceEvent event) {
    voiceSpeaking = event == VoiceEvent.speaking;
    level.value = null;
    if (event == VoiceEvent.failed) notice = const Notice('This phone could not read the reply aloud. Check its text-to-speech settings.');
    if (event == VoiceEvent.language) notice = const Notice('The phone’s voice does not have this language. Add it in the text-to-speech settings.');
    _tell();
  }

  Future<void> forget() => _leave(null);

  Future<void> _leave(Explained? why) async {
    final left = pc?.fingerprint;
    _part();
    _link = null;
    farewell = why;
    pcs = [
      for (final pc in pcs)
        if (pc.fingerprint != left) pc,
    ];
    await store.savePcs(pcs);
    await store.forgetPc();
    _enter();
  }

  @override
  void dispose() {
    _disposed = true;
    _noticeOver?.cancel();
    level.dispose();
    remote.dispose();
    _goodnight?.cancel();
    unwatchPcs();
    _stopLooking();
    _pairing?.cancel();
    _link?.rest();
    _cancelLineTimers();
    for (final timer in _outcomeTimers.values) {
      timer.cancel();
    }
    for (final subscription in _subscriptions) {
      unawaited(subscription.cancel());
    }
    super.dispose();
  }
}

String tidyPhoneName(String name) {
  final plain = name.replaceAll(RegExp(r'\s+'), ' ').trim();
  if (plain.isEmpty) return 'Android phone';
  return plain.length <= 40 ? plain : String.fromCharCodes(plain.runes.take(40)).trim();
}
