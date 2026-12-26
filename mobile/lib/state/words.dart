import '../core/frames.dart';
import '../link/link.dart';
import '../link/pairing.dart';

class Explained {
  const Explained(this.title, this.body);

  final String title;
  final String body;
}

Explained explainPairing(PairingFailed failed, String pc) => switch (failed.failure) {
  PairingFailure.unreachable => Explained(
    '$pc did not answer',
    'Check that Nova is open on the PC, that phone access is on in its settings, and that both are on the same Wi-Fi or both use Tailscale. A firewall on the PC can also block the phone.',
  ),
  PairingFailure.dropped => const Explained('The connection was lost', 'Stay close to the router and try again.'),
  PairingFailure.denied => explainDenial(failed.denial ?? Denial.other, pc),
};

Explained explainDenial(Denial denial, String pc) => switch (denial) {
  Denial.closed => Explained(
    '$pc is not adding phones right now',
    'In Nova on the PC, open Settings and press “Add a phone”. Then try again here within 5 minutes.',
  ),
  Denial.busy => Explained('$pc is adding another phone', 'Finish or cancel that one on the PC, then try again.'),
  Denial.refused => const Explained('The PC said no', 'If that was a mistake, try again and choose “Allow” on the PC once the numbers match.'),
  Denial.timeout => const Explained('Nobody answered on the PC', 'The number was not approved in time. Sit at the PC and try again.'),
  Denial.version => const Explained(
    'The versions do not match',
    'This app and Nova on the PC speak different versions. Update both, then try again.',
  ),
  Denial.unknown => Explained('$pc does not know this phone', 'It may have been removed there. Pair it again.'),
  Denial.bad || Denial.other => Explained('$pc could not complete this', 'Close and reopen Nova on the PC, then try again.'),
};

String statusWords(LinkStatus status) => switch (status) {
  LinkStatus.resting || LinkStatus.connecting => 'Connecting',
  LinkStatus.online => 'Connected',
  LinkStatus.unreachable => 'Not reachable, trying again',
  LinkStatus.noNetwork => 'Phone is not on Wi-Fi',
  LinkStatus.certificateChanged => 'Refused: identity changed',
  LinkStatus.wrongVersion => 'Update needed',
  LinkStatus.removed => 'Removed',
};

String speechProblem(String reason, String language) => switch (reason) {
  'nothing' => 'I did not hear anything. Tap the microphone and try again.',
  'network' => 'Speech recognition on this phone needs the internet right now. You can type instead.',
  'permission' => 'Nova may not use the microphone. Allow it in the phone’s settings, or type instead.',
  'language' => '$language is not installed for speech on this phone. Add it in the phone’s speech settings, or use the other language.',
  'busy' => 'The phone’s speech service is busy. Wait a moment and try again.',
  'audio' => 'The microphone could not be used. Another app may be holding it.',
  _ => 'Speech recognition stopped. Try again, or type instead.',
};

String actionDone(PcAction action, int? value) => switch (action) {
  PcAction.volumeUp || PcAction.volumeDown => value == null ? 'Volume changed' : 'Volume $value%',
  PcAction.mute => value == null ? 'Mute switched' : (value == 0 ? 'Muted' : 'Sound on, $value%'),
  PcAction.brightnessUp || PcAction.brightnessDown => value == null ? 'Brightness changed' : 'Brightness $value%',
  PcAction.playPause => 'Play or pause sent',
  PcAction.next => 'Next track',
  PcAction.previous => 'Previous track',
  PcAction.lock => 'PC locked',
  PcAction.showDesktop => 'Desktop shown',
  PcAction.screenshot => 'Screenshot saved on the PC',
};
