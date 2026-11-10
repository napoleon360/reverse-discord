/** WebRTC toward rcord-voice (ICE-lite). Screen share uses getDisplayMedia in V2. */
export async function joinVoice(_endpoint: string, _token: string) {
  const pc = new RTCPeerConnection({ iceServers: [] });
  return pc;
}
