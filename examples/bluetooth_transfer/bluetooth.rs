use std::time::Duration;

use btleplug::{
    api::{
        Central, CentralEvent, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType,
    },
    platform::{Adapter, Manager, Peripheral},
};
use futures::StreamExt;
use tokio::{
    sync::mpsc::UnboundedSender,
    time::{Instant, sleep, timeout},
};
use uuid::Uuid;

use crate::{
    error::{Code, Error, Result},
    transfer::{Event, Link},
};

const SERVICE: Uuid = Uuid::from_u128(0x632de001_604c_446b_a80f_7963e950f3fb);
const COMMANDS: Uuid = Uuid::from_u128(0x632de002_604c_446b_a80f_7963e950f3fb);
const REPLIES: Uuid = Uuid::from_u128(0x632de003_604c_446b_a80f_7963e950f3fb);
const SCAN_LIMIT: Duration = Duration::from_secs(20);
const SCAN_POLL: Duration = Duration::from_millis(500);
const CONNECT_LIMIT: Duration = Duration::from_secs(20);
/// Leaves time to confirm the pairing dialog, which the first write can bring up.
const WRITE_LIMIT: Duration = Duration::from_secs(60);

pub struct Connection {
    peripheral: Peripheral,
    commands: Characteristic,
}

impl Connection {
    pub async fn open(events: UnboundedSender<Event>) -> Result<Self> {
        let manager = Manager::new().await.map_err(failed)?;
        let adapter = manager
            .adapters()
            .await
            .map_err(failed)?
            .into_iter()
            .next()
            .ok_or_else(|| {
                Error::new(Code::DeviceUnavailable, "this Mac has no Bluetooth adapter")
            })?;
        let peripheral = find(&adapter).await?;
        let mut changes = adapter.events().await.map_err(failed)?;
        peripheral
            .connect_with_timeout(CONNECT_LIMIT)
            .await
            .map_err(failed)?;
        let connection = Self::prepare(peripheral.clone(), events.clone()).await;
        if connection.is_err() {
            let _ = peripheral.disconnect().await;
        }
        tokio::spawn(async move {
            let id = peripheral.id();
            while let Some(change) = changes.next().await {
                if matches!(change, CentralEvent::DeviceDisconnected(gone) if gone == id) {
                    let _ = events.send(Event::Disconnected);
                }
            }
        });
        connection
    }

    async fn prepare(peripheral: Peripheral, events: UnboundedSender<Event>) -> Result<Self> {
        peripheral
            .discover_services_with_timeout(CONNECT_LIMIT)
            .await
            .map_err(failed)?;
        let characteristic = |uuid| {
            peripheral
                .characteristics()
                .into_iter()
                .find(|found| found.uuid == uuid && found.service_uuid == SERVICE)
                .ok_or_else(|| {
                    Error::new(
                        Code::UnexpectedReply,
                        "the Pendant lacks the expected Bluetooth service",
                    )
                })
        };
        let commands = characteristic(COMMANDS)?;
        let replies = characteristic(REPLIES)?;
        let mut notifications = peripheral.notifications().await.map_err(failed)?;
        tokio::spawn(async move {
            while let Some(notification) = notifications.next().await {
                if notification.uuid == REPLIES
                    && events.send(Event::Bluetooth(notification.value)).is_err()
                {
                    return;
                }
            }
        });
        peripheral.subscribe(&replies).await.map_err(failed)?;
        Ok(Self {
            peripheral,
            commands,
        })
    }

    pub fn peripheral(&self) -> Peripheral {
        self.peripheral.clone()
    }
}

impl Link for Connection {
    async fn write(&mut self, value: &[u8]) -> Result<()> {
        let write = self
            .peripheral
            .write(&self.commands, value, WriteType::WithResponse);
        timeout(WRITE_LIMIT, write)
            .await
            .map_err(|_| Error::new(Code::DeviceSilent, "the Pendant did not take a command"))?
            .map_err(failed)
    }
}

async fn find(adapter: &Adapter) -> Result<Peripheral> {
    let filter = ScanFilter {
        services: vec![SERVICE],
    };
    adapter.start_scan(filter).await.map_err(failed)?;
    let started = Instant::now();
    let mut found = Vec::new();
    while found.is_empty() && started.elapsed() < SCAN_LIMIT {
        sleep(SCAN_POLL).await;
        for peripheral in adapter.peripherals().await.map_err(failed)? {
            let properties = peripheral.properties().await.map_err(failed)?;
            if properties.is_some_and(|known| known.services.contains(&SERVICE)) {
                found.push(peripheral);
            }
        }
    }
    adapter.stop_scan().await.map_err(failed)?;
    match (found.pop(), found.pop()) {
        (Some(peripheral), None) => Ok(peripheral),
        (Some(_), Some(_)) => Err(Error::new(
            Code::MultipleDevices,
            "more than one Pendant is near",
        )),
        (None, _) => Err(Error::new(
            Code::DeviceNotFound,
            "no Pendant is advertising: turn Bluetooth off on the phone it was paired with",
        )),
    }
}

fn failed(cause: btleplug::Error) -> Error {
    Error::new(
        Code::DeviceUnavailable,
        format!("Bluetooth failed: {cause}"),
    )
}
