export function connectGateway(url = "ws://127.0.0.1:8080/gateway") {
  return new WebSocket(url);
}
