//! Per-room packet loss / RTT exported to Prometheus (V2).

#[derive(Default, Clone, Debug)]
pub struct RoomStats {
    pub packets_forwarded: u64,
    pub packets_dropped: u64,
}
