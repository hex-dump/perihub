//! What the colour handlers of a GameSense game draw.
//!
//! A game binds a handler to an event: a colour (static, a gradient over the event's range, or one per range of
//! values), a mode (the whole zone, or a bar that fills in proportion) and an optional flash. PeriHub has no zones to
//! put them on (a device takes one colour, or eight zones left to right), so every event with a visible colour is a
//! **layer**: the layers share the zones in bands, in the order the game registered the events, and the device with
//! one colour shows the layer that changed last. `docs/game-lighting.md` explains the choice.

use std::time::{Duration, Instant};

use super::scene::Scene;
use crate::apex::ZONES;
use crate::color::Rgb;

/// Most layers shown at once: one per zone.
pub const MAX_LAYERS: usize = ZONES;

/// The shortest half of a flash. Devices take a new colour only a few times a second, and a flash that is faster
/// than that would show as whatever the device happened to be sent.
pub const MIN_HALF: Duration = Duration::from_millis(250);

/// The longest half of a flash. A game may send any frequency, a tiny one too: past this the flash is as good as
/// steady, and the durations stay far from the limits of [`Duration`].
pub const MAX_HALF: Duration = Duration::from_secs(60 * 60);

/// A flash: on for `half`, off for `half`, from `started`, `limit` times if the game says so (then it stays on).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flash {
    pub half: Duration,
    pub started: Instant,
    pub limit: Option<u32>,
}

impl Flash {
    /// A flash of `hz` times a second, if that is one.
    pub fn new(hz: f64, limit: Option<u32>, started: Instant) -> Option<Self> {
        (hz.is_finite() && hz > 0.0).then(|| Self {
            half: Duration::try_from_secs_f64(0.5 / hz).unwrap_or(MAX_HALF).clamp(MIN_HALF, MAX_HALF),
            started,
            limit: limit.filter(|n| *n > 0),
        })
    }

    fn finished(&self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.started);
        // A limit too far to reach is never reached.
        self.limit
            .is_some_and(|n| self.half.checked_mul(2).and_then(|d| d.checked_mul(n)).is_some_and(|end| elapsed >= end))
    }

    fn on(&self, now: Instant) -> bool {
        if self.finished(now) {
            return true;
        }
        let elapsed = now.saturating_duration_since(self.started).as_millis();
        (elapsed / self.half.as_millis().max(1)).is_multiple_of(2)
    }

    fn next_change(&self, now: Instant) -> Option<Duration> {
        if self.finished(now) {
            return None;
        }
        let half = self.half.as_millis().max(1);
        let elapsed = now.saturating_duration_since(self.started).as_millis();
        Some(Duration::from_millis((half - elapsed % half) as u64))
    }
}

/// One event's drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layer {
    pub color: Rgb,
    /// A bar: the share of its band that is lit (0 to 1). `None`: the whole band.
    pub fill: Option<f32>,
    pub flash: Option<Flash>,
}

/// The layers of a game, in the order the game registered them, and which one changed last.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Layers {
    items: [Option<Layer>; MAX_LAYERS],
    latest: usize,
    /// The game's handlers draw the lights, even if none of them shows a colour at the moment.
    used: bool,
}

impl Layers {
    pub const NONE: Layers = Layers { items: [None; MAX_LAYERS], latest: 0, used: false };

    /// The game has colour handlers PeriHub draws, so the lights follow them (and are dark when none shows).
    pub fn mark_used(&mut self) {
        self.used = true;
    }

    /// Adds a layer; `latest` marks the one that changed last. Layers beyond [`MAX_LAYERS`] and invisible ones are
    /// left out.
    pub fn push(&mut self, layer: Layer, latest: bool) {
        self.used = true;
        if layer.color == Rgb::BLACK {
            return;
        }
        if let Some(slot) = self.items.iter().position(Option::is_none) {
            self.items[slot] = Some(layer);
            if latest {
                self.latest = slot;
            }
        }
    }

    /// No handlers draw the lights: the game's health does, or nothing.
    pub fn is_empty(&self) -> bool {
        !self.used
    }

    pub fn in_use(&self) -> bool {
        self.used
    }

    fn shown(&self, layer: &Layer, now: Instant) -> Rgb {
        if layer.flash.is_none_or(|f| f.on(now)) { layer.color } else { Rgb::BLACK }
    }

    /// The colours now: the bands of the layers across the zones, and the latest layer for a device with one colour.
    pub fn scene(&self, now: Instant) -> Scene {
        let layers: Vec<&Layer> = self.items.iter().flatten().collect();
        let count = layers.len();
        if count == 0 {
            return Scene { zones: [Rgb::BLACK; ZONES], one: Rgb::BLACK };
        }
        let zones = std::array::from_fn(|zone| {
            let band = zone * count / ZONES;
            let layer = layers[band];
            let color = self.shown(layer, now);
            match layer.fill {
                None => color,
                Some(fill) => {
                    // The band's zones, and where this one is in it.
                    let first = (0..ZONES).find(|z| z * count / ZONES == band).unwrap_or(zone);
                    let len = (0..ZONES).filter(|z| z * count / ZONES == band).count();
                    let lit = (fill.clamp(0.0, 1.0) * len as f32).ceil() as usize;
                    if zone - first < lit { color } else { Rgb::BLACK }
                }
            }
        });
        let latest = self.items.get(self.latest).copied().flatten().or_else(|| layers.first().map(|l| **l));
        let one = latest.map_or(Rgb::BLACK, |l| self.shown(&l, now));
        Scene { zones, one }
    }

    /// When a flash changes next.
    pub fn next_change(&self, now: Instant) -> Option<Duration> {
        self.items.iter().flatten().filter_map(|l| l.flash?.next_change(now)).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = Rgb::new(255, 0, 0);
    const GREEN: Rgb = Rgb::new(0, 255, 0);

    fn whole(color: Rgb) -> Layer {
        Layer { color, fill: None, flash: None }
    }

    #[test]
    fn any_positive_frequency_gives_a_flash_with_a_half_between_the_limits() {
        let now = Instant::now();
        for hz in [1e-300, 1e-25, f64::MIN_POSITIVE, 1e-3, 2.0, 1e300, f64::MAX] {
            let flash = Flash::new(hz, Some(u32::MAX), now).unwrap();
            assert!((MIN_HALF..=MAX_HALF).contains(&flash.half), "{hz}");
            // A limit that would overflow a Duration is simply never reached.
            assert!(!flash.finished(now + Duration::from_secs(1)));
            let _ = (flash.on(now + MAX_HALF), flash.next_change(now));
        }
        assert_eq!(Flash::new(2.0, None, now).unwrap().half, MIN_HALF);
        for hz in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(Flash::new(hz, None, now).is_none(), "{hz}");
        }
    }

    #[test]
    fn one_layer_fills_every_zone_and_a_bar_fills_in_proportion() {
        let now = Instant::now();
        let mut layers = Layers::default();
        layers.push(whole(RED), true);
        let scene = layers.scene(now);
        assert!(scene.zones.iter().all(|c| *c == RED));
        assert_eq!(scene.one, RED);

        let mut bar = Layers::default();
        bar.push(Layer { color: GREEN, fill: Some(0.5), flash: None }, true);
        let scene = bar.scene(now);
        assert_eq!(scene.zones.iter().filter(|c| **c == GREEN).count(), 4);
        assert_eq!(scene.zones[3], GREEN);
        assert_eq!(scene.zones[4], Rgb::BLACK);
        assert_eq!(scene.one, GREEN);
    }

    #[test]
    fn layers_share_the_zones_in_bands_and_the_latest_gives_the_one_colour() {
        let now = Instant::now();
        let mut layers = Layers::default();
        layers.push(whole(RED), false);
        layers.push(whole(GREEN), true);
        let scene = layers.scene(now);
        assert_eq!(scene.zones[..4], [RED; 4]);
        assert_eq!(scene.zones[4..], [GREEN; 4]);
        assert_eq!(scene.one, GREEN);
    }

    #[test]
    fn a_black_layer_takes_no_band_and_there_is_room_for_eight() {
        let mut layers = Layers::default();
        layers.push(whole(Rgb::BLACK), true);
        assert!(layers.in_use());
        assert_eq!(layers.scene(Instant::now()).one, Rgb::BLACK);
        for i in 0..12u8 {
            layers.push(whole(Rgb::new(i + 1, 0, 0)), false);
        }
        let scene = layers.scene(Instant::now());
        assert_eq!(scene.zones[7], Rgb::new(8, 0, 0));
    }

    #[test]
    fn a_flash_alternates_and_stays_on_after_its_repeat_limit() {
        let start = Instant::now();
        let flash = Flash::new(1.0, Some(2), start).unwrap();
        assert_eq!(flash.half, Duration::from_millis(500));
        let mut layers = Layers::default();
        layers.push(Layer { color: RED, fill: None, flash: Some(flash) }, true);
        let at = |ms| layers.scene(start + Duration::from_millis(ms)).one;
        assert_eq!(at(0), RED);
        assert_eq!(at(600), Rgb::BLACK);
        assert_eq!(at(1100), RED);
        assert_eq!(at(1600), Rgb::BLACK);
        // Two flashes of one second each: on from then on.
        assert_eq!(at(2100), RED);
        assert_eq!(at(3600), RED);
        assert_eq!(layers.next_change(start + Duration::from_millis(100)), Some(Duration::from_millis(400)));
        assert_eq!(layers.next_change(start + Duration::from_millis(2500)), None);
    }

    #[test]
    fn a_fast_flash_is_slowed_to_what_the_devices_take() {
        let flash = Flash::new(10.0, None, Instant::now()).unwrap();
        assert_eq!(flash.half, MIN_HALF);
        assert!(Flash::new(0.0, None, Instant::now()).is_none());
        assert!(Flash::new(f64::NAN, None, Instant::now()).is_none());
    }
}
