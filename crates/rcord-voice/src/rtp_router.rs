use std::collections::HashMap;
use std::net::SocketAddr;

struct Route<E> {
    source: E,
    recipients: Vec<E>,
}

pub struct RtpRouter<E = SocketAddr> {
    routes: HashMap<u32, Route<E>>,
}

impl<E> Default for RtpRouter<E> {
    fn default() -> Self {
        Self {
            routes: HashMap::new(),
        }
    }
}

impl<E: Copy + Eq> RtpRouter<E> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.routes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }

    pub fn set_route(&mut self, ssrc: u32, source: E, recipients: Vec<E>) {
        match self.routes.get_mut(&ssrc) {
            Some(route) if route.source == source && route.recipients == recipients => {}
            _ => {
                self.routes.insert(ssrc, Route { source, recipients });
            }
        }
    }

    pub fn remove_ssrc(&mut self, ssrc: u32) -> bool {
        self.routes.remove(&ssrc).is_some()
    }

    pub fn source_of(&self, ssrc: u32) -> Option<E> {
        self.routes.get(&ssrc).map(|route| route.source)
    }

    pub fn recipients(&self, ssrc: u32, from: E) -> Option<&[E]> {
        let route = self.routes.get(&ssrc)?;
        if route.source != from {
            return None;
        }
        Some(route.recipients.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    thread_local! {
        static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
    }

    struct CountingAllocator;

    unsafe impl GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            ALLOCATIONS.with(|count| count.set(count.get() + 1));
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
            unsafe { System.dealloc(pointer, layout) }
        }

        unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            ALLOCATIONS.with(|count| count.set(count.get() + 1));
            unsafe { System.realloc(pointer, layout, new_size) }
        }
    }

    #[global_allocator]
    static ALLOCATOR: CountingAllocator = CountingAllocator;

    fn allocations() -> u64 {
        ALLOCATIONS.with(Cell::get)
    }

    fn addr(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    #[test]
    fn routes_by_ssrc_and_pins_the_source() {
        let mut router = RtpRouter::new();
        assert!(router.is_empty());
        router.set_route(5, addr(9), vec![addr(2)]);
        router.set_route(6, addr(1), vec![addr(2), addr(3)]);
        assert_eq!(router.len(), 2);

        assert_eq!(router.recipients(5, addr(9)), Some([addr(2)].as_slice()));
        assert_eq!(
            router.recipients(6, addr(1)),
            Some([addr(2), addr(3)].as_slice())
        );
        assert!(router.recipients(6, addr(9)).is_none());
        assert!(router.recipients(7, addr(1)).is_none());
        assert_eq!(router.source_of(6), Some(addr(1)));

        router.set_route(6, addr(1), vec![addr(3)]);
        assert_eq!(router.recipients(6, addr(1)), Some([addr(3)].as_slice()));
        assert!(router.remove_ssrc(6));
        assert!(!router.remove_ssrc(6));
        assert!(router.recipients(6, addr(1)).is_none());
        assert_eq!(router.source_of(6), None);
        assert!(!router.is_empty());
    }

    #[test]
    fn routes_between_participant_slots_without_allocating() {
        let mut router: RtpRouter<u32> = RtpRouter::new();
        for source in 1..=10u32 {
            let recipients = (1..=10u32).filter(|other| *other != source).collect();
            router.set_route(source * 100, source, recipients);
        }
        router.set_route(100, 1, (2..=10u32).collect());
        let before = allocations();
        let mut delivered = 0usize;
        for round in 0..1_000u32 {
            let source = round % 10 + 1;
            if let Some(recipients) = router.recipients(source * 100, source) {
                delivered += recipients.len();
            }
            if router.recipients(source * 100, source % 10 + 1).is_some() {
                delivered += 1_000_000;
            }
        }
        assert_eq!(allocations() - before, 0);
        assert_eq!(delivered, 9_000);
    }

    #[test]
    fn video_layer_decisions_on_the_routing_path_do_not_allocate() {
        use crate::simulcast::{
            budget_ceiling, choose_layer, Layer, LayerPlan, LayerSelector, LayerSet, LinkSignals,
        };
        use rcord_proto::voice::StreamQuality;
        use std::time::{Duration, Instant};

        let mut router: RtpRouter<u32> = RtpRouter::new();
        router.set_route(7, 1, (2..=6u32).collect());
        let offered = LayerSet::EMPTY
            .with(Layer::Low)
            .with(Layer::Mid)
            .with(Layer::High);
        let qualities = [
            StreamQuality::Auto,
            StreamQuality::High,
            StreamQuality::Medium,
            StreamQuality::DataSaver,
        ];
        let plan = LayerPlan::DEFAULT;
        let start = Instant::now();
        let mut selectors = [LayerSelector::default(); 7];
        let before = allocations();
        let mut chosen = [0usize; 3];
        for round in 0..1_000u32 {
            let Some(recipients) = router.recipients(7, 1) else {
                continue;
            };
            let now = start + Duration::from_millis(u64::from(round) * 20);
            for recipient in recipients {
                let quality = qualities[((round + recipient) % 4) as usize];
                let selector = &mut selectors[*recipient as usize];
                let signals = LinkSignals {
                    estimate_kbps: round * 8,
                    loss_permille: (round % 7) * 30,
                    queue_ms: 0,
                };
                let ceiling = budget_ceiling(Some(round * 10), plan.kbps);
                let wanted = selector.wanted(quality, signals, &plan, ceiling, now);
                if let Some(layer) = choose_layer(wanted, offered) {
                    chosen[layer.index()] += 1;
                }
            }
        }
        assert_eq!(allocations() - before, 0);
        assert_eq!(chosen.iter().sum::<usize>(), 5_000);
        assert!(chosen.iter().all(|count| *count > 0));
        assert_eq!(router.source_of(7), Some(1));
    }
}
