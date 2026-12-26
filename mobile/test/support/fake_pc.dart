import 'dart:async';
import 'dart:convert';
import 'dart:io';

class FakePc {
  FakePc._(this._server) : port = _server.port;

  final HttpServer _server;
  final sockets = <WebSocket>[];
  final frames = <Map<String, Object?>>[];
  void Function(WebSocket socket, Map<String, Object?> frame)? onFrame;

  final int port;

  static Future<FakePc> start(String certificate, {int port = 0}) async {
    final file = 'test/support/${certificate}_test_only.pem';
    final context = SecurityContext()
      ..useCertificateChain(file)
      ..usePrivateKey(file);
    final pc = FakePc._(await HttpServer.bindSecure('127.0.0.1', port, context));
    pc._server.listen((request) async {
      if (request.uri.path != '/nova') {
        request.response.statusCode = 404;
        return request.response.close();
      }
      final socket = await WebSocketTransformer.upgrade(request);
      pc.sockets.add(socket);
      socket.listen((data) {
        final frame = (jsonDecode(data as String) as Map).cast<String, Object?>();
        pc.frames.add(frame);
        pc.onFrame?.call(socket, frame);
      });
    });
    return pc;
  }

  Future<void> stop() async {
    for (final socket in sockets) {
      unawaited(socket.close());
    }
    await _server.close(force: true);
  }
}

String welcomeText({List<Object> messages = const [], List<String>? addresses}) => jsonEncode({
  't': 'welcome',
  'name': 'BISHAL-DESKTOP',
  'version': '1.0.0',
  'messages': messages,
  'state': 'idle',
  'confirm': null,
  'control': null,
  'addresses': ?addresses,
  'system': {'cpu': 12, 'battery': 80, 'charging': true},
});
