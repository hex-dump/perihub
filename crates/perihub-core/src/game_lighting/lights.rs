//! Lighting on the live workers for the devices in the allowlist.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use super::allow::{self, Back, GgState, KEYBOARD_INTERVAL, KEYBOARD_KEY, STEELSERIES, Sink};
use super::engine::{Device, Lights};
use super::scene::Scene;
use crate::color::Rgb;
use crate::corsair::device::CorsairTask;
use crate::error::{Error, Result};
use crate::keyboard::KeyboardTask;
use crate::manager::Manager;
use crate::peripheral::{BlindValue, PeripheralInfo, task::PeripheralTask};
use crate::sync::LockExt;
use crate::worker::Worker;

/// How long giving a device back waits for a request in doubt on it to end (see [`Worker::settle`]): such a request
/// refuses the next ones, and the game's lighting would stay on the device, also after PeriHub quits.
const GIVE_BACK_SETTLE: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether SteelSeries GG or Engine is on this computer now, by what the detection finds.
pub fn gg_now() -> GgState {
    GgState::of(crate::conflicts::steelseries_gg_installed(), crate::conflicts::steelseries_gg_running())
}

enum Taken {
    Keyboard(Worker<KeyboardTask>),
    /// A device of another brand or an Apex: how to give it back was read before the first frame.
    Peripheral(Worker<PeripheralTask>, Back),
    /// A Corsair device: the colour of PeriHub's own experimental lighting that was on before, if any.
    Corsair(Worker<CorsairTask>, u16, Option<Rgb>),
}

pub struct ManagerLights {
    manager: Manager,
    taken: Mutex<HashMap<String, Taken>>,
    /// Devices a game could not give back (it went away, or GG took over): what PeriHub sent to them since they
    /// were connected is the game's now, and is not what they go back to.
    spoiled: Mutex<HashSet<String>>,
}

impl ManagerLights {
    pub fn new(manager: Manager) -> Arc<Self> {
        Arc::new(Self { manager, taken: Mutex::default(), spoiled: Mutex::default() })
    }

    fn sinks_with(&self, taken: &HashMap<String, Taken>, spoiled: &HashSet<String>) -> Vec<(PeripheralInfo, Sink)> {
        self.manager
            .status()
            .peripherals
            .into_iter()
            .filter_map(|info| {
                // A device a game holds was offered when it was taken: what PeriHub sent to it since is the game's.
                let session = !spoiled.contains(&info.key);
                let sink = if taken.contains_key(&info.key) {
                    allow::sink_for(&info, true).or_else(|| allow::sink_for(&info, false))
                } else {
                    allow::sink_for(&info, session)
                }
                .filter(|_| info.editable)?;
                Some((info, sink))
            })
            .collect()
    }

    fn sinks(&self) -> Vec<(PeripheralInfo, Sink)> {
        let taken = self.taken.lock_recover();
        let spoiled = self.spoiled.lock_recover();
        self.sinks_with(&taken, &spoiled)
    }
}

impl Lights for ManagerLights {
    fn gg(&self) -> GgState {
        gg_now()
    }

    fn sync_discovery(&self, port: Option<u16>) -> super::discovery::Report {
        super::discovery::sync(port)
    }

    fn devices(&self) -> Vec<Device> {
        let status = self.manager.status();
        let keyboard = status.keyboard.map(|keyboard| Device {
            key: KEYBOARD_KEY.into(),
            label: keyboard.name.into(),
            brand: STEELSERIES.into(),
            experimental: false,
            min_interval: KEYBOARD_INTERVAL,
        });
        let corsair = status.corsair.iter().filter(|info| allow::corsair_may_take_part(info)).map(|info| Device {
            key: allow::corsair_key(info.product_id),
            label: format!("Corsair {}", info.model),
            brand: "Corsair".into(),
            experimental: true,
            min_interval: allow::CORSAIR_INTERVAL,
        });
        keyboard
            .into_iter()
            .chain(self.sinks().into_iter().map(|(info, sink)| Device {
                key: info.key,
                label: format!("{} {}", info.brand, info.model),
                brand: info.brand,
                experimental: sink.experimental,
                min_interval: sink.min_interval,
            }))
            .chain(corsair)
            .collect()
    }

    fn show(&self, key: &str, scene: &Scene) -> Result<()> {
        let mut taken = self.taken.lock_recover();
        if key == KEYBOARD_KEY {
            let worker = self.manager.keyboard()?;
            let colors = scene.zones;
            worker.call(move |k| k.set_game_colors(&colors))?;
            taken.insert(key.into(), Taken::Keyboard(worker));
            return Ok(());
        }
        if let Some(corsair) =
            self.manager.status().corsair.iter().find(|info| allow::corsair_key(info.product_id) == key)
        {
            if !allow::corsair_may_take_part(corsair) {
                return Err(Error::NotConnected);
            }
            let product_id = corsair.product_id;
            let worker = self.manager.corsair(product_id)?;
            let color = scene.one;
            let first = !matches!(taken.get(key), Some(Taken::Corsair(..)));
            if first {
                // Released to what it was, even if the first frame fails half-way.
                taken.insert(key.into(), Taken::Corsair(worker.clone(), product_id, corsair.lighting));
            }
            let confirm = first && corsair.lighting.is_none();
            let info = worker.call(move |t| {
                let info = t.set_lighting(color)?;
                // A model a tester confirmed keeps working in software mode: the confirmation PeriHub's page asks
                // for within seconds is not needed, and nobody could give it in the middle of a game.
                if confirm {
                    t.keep_lighting();
                }
                Ok(info)
            })?;
            self.manager.corsair_changed(&info);
            return Ok(());
        }
        let (info, sink, session) = {
            let spoiled = self.spoiled.lock_recover();
            let (info, sink) = self
                .sinks_with(&taken, &spoiled)
                .into_iter()
                .find(|(info, _)| info.key == key)
                .ok_or(Error::NotConnected)?;
            (info, sink, !spoiled.contains(key))
        };
        let worker = self.manager.peripheral(key)?;
        let color = scene.one;
        if !matches!(taken.get(key), Some(Taken::Peripheral(..))) {
            // Read before the first frame: the frames change what PeriHub last sent.
            let back = allow::way_back(&info, &sink, session).ok_or_else(|| {
                Error::Invalid("PeriHub has not sent anything to this device that it could send again".into())
            })?;
            // The colour can take several reports. If one fails, the same worker still gets the restore.
            taken.insert(key.into(), Taken::Peripheral(worker.clone(), back));
        }
        let info = worker.call(move |p| p.set_blind(sink.id, &BlindValue::Color(color)))?;
        self.manager.peripheral_changed(&info);
        Ok(())
    }

    fn restore(&self, key: &str, restore: bool) -> Result<()> {
        let Some(taken) = self.taken.lock_recover().remove(key) else { return Ok(()) };
        match taken {
            Taken::Keyboard(worker) if worker.is_alive() => {
                worker.settle(GIVE_BACK_SETTLE);
                worker.call(move |k| k.end_game_lighting(restore))?;
            }
            Taken::Peripheral(worker, back) => {
                if !(restore && worker.is_alive()) {
                    self.spoiled.lock_recover().insert(key.into());
                    return Ok(());
                }
                worker.settle(GIVE_BACK_SETTLE);
                let info = worker.call(move |p| match back {
                    Back::Choice(id, name) => p.set_blind(id, &BlindValue::Choice(name.into())),
                    Back::Resend(id, value) => p.set_blind(id, &value),
                })?;
                self.spoiled.lock_recover().remove(key);
                if self.manager.peripheral(key).is_ok_and(|current| current.same(&worker)) {
                    self.manager.peripheral_changed(&info);
                }
            }
            Taken::Corsair(worker, product_id, previous) if restore && worker.is_alive() => {
                worker.settle(GIVE_BACK_SETTLE);
                let info = worker.call(move |t| match previous {
                    Some(color) => t.set_lighting(color),
                    None => t.turn_off_lighting(),
                })?;
                if self.manager.corsair(product_id).is_ok_and(|current| current.same(&worker)) {
                    self.manager.corsair_changed(&info);
                }
            }
            _ => {}
        }
        Ok(())
    }
}
