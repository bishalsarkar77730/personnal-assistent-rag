import 'package:flutter_test/flutter_test.dart';
import 'package:nova/core/conversation.dart';
import 'package:nova/core/frames.dart';
import 'package:nova/core/models.dart';

ChatMessage user(int id, String text) => ChatMessage(id: id, fromUser: true, text: text);
ChatMessage reply(int id, String text, {bool streaming = false}) => ChatMessage(id: id, fromUser: false, text: text, streaming: streaming);
Welcome welcome(List<ChatMessage> messages) => Welcome(name: 'PC', version: '1', messages: messages, state: PcState.idle);

void main() {
  final open = const Conversation().apply(welcome([user(1, 'hi'), reply(2, 'hello')]));

  test('streams, restarts and finishes a reply', () {
    var talk = open.apply(MessageAdded(reply(3, '', streaming: true)));
    talk = talk.apply(const TextGrew(3, 'Aaj ')).apply(const TextGrew(3, 'garmi'));
    expect(talk.messages.last.text, 'Aaj garmi');
    expect(talk.busy, isTrue);
    talk = talk.apply(const TextRestarted(3)).apply(const TextGrew(3, 'Kal'));
    expect(talk.messages.last.text, 'Kal');
    talk = talk.apply(MessageDone(reply(3, 'Kal thand.', streaming: true)));
    expect(talk.messages.last.text, 'Kal thand.');
    expect(talk.busy, isFalse);
    expect(talk.messages, hasLength(3));
  });

  test('ignores growth of unknown messages', () {
    expect(open.apply(const TextGrew(99, 'x')), same(open));
  });

  test('own line becomes the message the PC echoes', () {
    var talk = open.wrote('volume  kam karo', sent: true);
    expect(talk.own.single.delivery, Delivery.sending);
    talk = talk.apply(MessageAdded(user(3, 'volume kam karo')));
    expect(talk.own, isEmpty);
    expect(talk.messages.last.text, 'volume kam karo');
  });

  test('a line written while offline stays unsent, even when the same words arrive', () {
    var talk = open.wrote('hi', sent: false);
    talk = talk.apply(welcome([user(1, 'hi'), reply(2, 'hello')])).apply(MessageAdded(user(3, 'hi')));
    expect(talk.own.single.delivery, Delivery.notSent);
  });

  test('after a break, history decides whether a line arrived', () {
    var talk = open.wrote('hi', sent: true).wrote('lock karo', sent: true).disconnected();
    expect(talk.own.map((line) => line.delivery), everyElement(Delivery.unconfirmed));
    talk = talk.apply(welcome([user(1, 'hi'), reply(2, 'hello'), user(3, 'lock karo')]));
    expect(talk.own.single.text, 'hi');
    expect(talk.own.single.delivery, Delivery.notSent);
  });

  test('ids that start over do not hide an arrived line', () {
    var talk = const Conversation().apply(welcome([user(40, 'x')])).wrote('naya', sent: true).disconnected();
    talk = talk.apply(welcome([user(1, 'naya')]));
    expect(talk.own, isEmpty);
  });

  test('disconnecting closes what is no longer true', () {
    var talk = open
        .apply(const QuestionChanged('Sure?'))
        .apply(const StateChanged(PcState.thinking))
        .apply(MessageAdded(reply(3, 'a', streaming: true)));
    talk = talk.disconnected();
    expect(talk.question, isNull);
    expect(talk.health, isNull);
    expect(talk.busy, isFalse);
    expect(talk.messages, hasLength(3));
  });

  test('screen task and clearing', () {
    var talk = open.apply(const TaskChanged(ScreenTask(task: 't', step: 's', status: ControlStatus.acting)));
    expect(talk.busy, isTrue);
    talk = talk.apply(const TaskChanged(ScreenTask(task: 't', step: 's', status: ControlStatus.done)));
    expect(talk.busy, isFalse);
    talk = talk.apply(const ChatCleared());
    expect(talk.messages, isEmpty);
  });

  test('keeps a bounded history', () {
    var talk = open;
    for (var id = 10; id < 260; id++) {
      talk = talk.apply(MessageAdded(reply(id, '$id')));
    }
    expect(talk.messages, hasLength(keptMessages));
    expect(talk.messages.last.id, 259);
  });
}
