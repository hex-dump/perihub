//! Lighting on the live workers for the devices in the allowlist.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::allow::{self, KEYBOARD_INTERVAL, KEYBOARD_KEY, Sink};
use super::engine::{Device, Lights};
use super::scene::Scene;
use crate::error::{Error, Result};
use crate::keyboard::KeyboardTask;
use crate::manager::Manager;
use crate::peripheral::{BlindValue, task::PeripheralTask};
use crate::worker::Worker;

enum Taken {
    Keyboard(Worker<KeyboardTask>),
    Peripheral(Worker<PeripheralTask>, Sink),
}

pub struct ManagerLights {
    manager: Manager,
    taken: Mutex<HashMap<String, Taken>>,
}

impl ManagerLights {
    pub fn new(manager: Manager) -> Arc<Self> {
        Arc::new(Self { manager, taken: Mutex::default() })
    }

    fn sinks(&self) -> impl Iterator<Item = (crate::peripheral::PeripheralInfo, Sink)> {
        self.manager.status().peripherals.into_iter().filter_map(|info| {
            let sink = allow::sink_for(&info).filter(|_| info.editable)?;
            Some((info, sink))
        })
    }
}

impl Lights for ManagerLights {
    fn blocked(&self) -> bool {
        crate::conflicts::steelseries_gg_present()
    }

    fn devices(&self) -> Vec<Device> {
        let keyboard = self.manager.status().keyboard.map(|keyboard| Device {
            key: KEYBOARD_KEY.into(),
            label: keyboard.name.into(),
            min_interval: KEYBOARD_INTERVAL,
        });
        keyboard
            .into_iter()
            .chain(self.sinks().map(|(info, sink)| Device {
                key: info.key,
                label: format!("{} {}", info.brand, info.model),
                min_interval: sink.min_interval,
            }))
            .collect()
    }

    fn show(&self, key: &str, scene: &Scene) -> Result<()> {
        let mut taken = self.taken.lock().unwrap();
        if key == KEYBOARD_KEY {
            let worker = self.manager.keyboard()?;
            let colors = scene.zones;
            worker.call(move |k| k.set_game_colors(&colors))?;
            taken.insert(key.into(), Taken::Keyboard(worker));
            return Ok(());
        }
        let (_, sink) = self.sinks().find(|(info, _)| info.key == key).ok_or(Error::NotConnected)?;
        let worker = self.manager.peripheral(key)?;
        let color = scene.one;
        // The colour can take several reports. If one fails, the same worker still gets the restore.
        taken.insert(key.into(), Taken::Peripheral(worker.clone(), sink));
        let info = worker.call(move |p| p.set_blind(sink.id, &BlindValue::Color(color)))?;
        self.manager.peripheral_changed(&info);
        Ok(())
    }

    fn restore(&self, key: &str, restore: bool) -> Result<()> {
        let restore = restore && !self.blocked();
        match self.taken.lock().unwrap().remove(key) {
            Some(Taken::Keyboard(worker)) if worker.is_alive() => {
                worker.call(move |k| k.end_game_lighting(restore))?;
            }
            Some(Taken::Peripheral(worker, sink)) if restore && worker.is_alive() => {
                let (id, name) = sink.way_back;
                let info = worker.call(move |p| p.set_blind(id, &BlindValue::Choice(name.into())))?;
                if self.manager.peripheral(key).is_ok_and(|current| current.same(&worker)) {
                    self.manager.peripheral_changed(&info);
                }
            }
            _ => {}
        }
        Ok(())
    }
}
