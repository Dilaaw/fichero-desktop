//! Bluetooth de Windows, avec WinRT.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Devices::Bluetooth::Advertisement::*;
use windows::Devices::Bluetooth::GenericAttributeProfile::*;
use windows::Devices::Bluetooth::*;
use windows::Devices::Radios::{Radio, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter, IBuffer};
use windows::Win32::Foundation::E_FAIL;
use windows::core::{GUID, Result};

use super::{CHAR_FLOW, CHAR_REPLY, CHAR_WRITE, Event, SERVICE, ours};

/// Windows signale chaque annonce reçue ; une par seconde suffit au pilote.
const QUIET: Duration = Duration::from_secs(1);

struct Seen {
    address: u64,
    kind: BluetoothAddressType,
    name: String,
    told: Instant,
}

struct Link {
    device: BluetoothLEDevice,
    session: GattSession,
    service: GattDeviceService,
    write: GattCharacteristic,
    notify: Vec<(GattCharacteristic, i64)>,
    status: i64,
}

/// Windows garde la liaison tant qu'un de ces objets reste ouvert.
impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.device.RemoveConnectionStatusChanged(self.status);
        for (c, token) in &self.notify {
            let _ = c.RemoveValueChanged(*token);
        }
        let _ = self.service.Close();
        let _ = self.session.Close();
        let _ = self.device.Close();
    }
}

#[derive(Default)]
struct Current {
    /// Change à chaque demande : une connexion lente ne remplace pas la suivante.
    turn: u32,
    link: Option<Link>,
}

impl Current {
    /// Oublie la liaison en cours. Fermer attend Windows : on le fait à part.
    fn reset(&mut self) -> u32 {
        self.turn += 1;
        if let Some(link) = self.link.take() {
            std::thread::spawn(move || drop(link));
        }
        self.turn
    }
}

struct Shared {
    emit: Box<dyn Fn(Event) + Send + Sync>,
    around: Mutex<HashMap<String, Seen>>,
    current: Mutex<Current>,
}

fn uuid(short: u16) -> GUID {
    GUID::from_u128(((short as u128) << 96) | 0x0000_0000_0000_1000_8000_0080_5F9B_34FB)
}

fn ensure(status: GattCommunicationStatus) -> Result<()> {
    if status == GattCommunicationStatus::Success { Ok(()) } else { Err(E_FAIL.into()) }
}

fn bytes(buffer: &IBuffer) -> Result<Vec<u8>> {
    let mut out = vec![0; buffer.Length()? as usize];
    DataReader::FromBuffer(buffer)?.ReadBytes(&mut out)?;
    Ok(out)
}

impl Shared {
    fn emit(&self, e: Event) {
        (self.emit)(e);
    }

    fn is_current(&self, turn: u32) -> bool {
        self.current.lock().unwrap().turn == turn
    }

    fn reset(&self) -> u32 {
        self.current.lock().unwrap().reset()
    }

    fn lost(&self, turn: u32) {
        let mut current = self.current.lock().unwrap();
        if current.turn == turn && current.link.is_some() {
            current.reset();
            self.emit(Event::Lost);
        }
    }

    fn radio(&self, radio: &Radio) {
        if radio.State() == Ok(RadioState::On) {
            self.emit(Event::PoweredOn);
        } else {
            self.reset();
            self.around.lock().unwrap().clear();
            self.emit(Event::PoweredOff);
        }
    }

    fn heard(&self, ad: &BluetoothLEAdvertisementReceivedEventArgs) -> Result<()> {
        let address = ad.BluetoothAddress()?;
        let id = format!("{address:012X}");
        let name = ad.Advertisement()?.LocalName()?.to_string();
        let mut around = self.around.lock().unwrap();
        // Le nom n'est pas dans toutes les annonces : une imprimante déjà vue se reconnaît à son adresse.
        if let Some(seen) = around.get_mut(&id) {
            if seen.told.elapsed() < QUIET {
                return Ok(());
            }
            seen.told = Instant::now();
        } else if ours(&name) {
            let kind = ad.BluetoothAddressType().unwrap_or(BluetoothAddressType::Unspecified);
            around.insert(id.clone(), Seen { address, kind, name, told: Instant::now() });
        } else {
            return Ok(());
        }
        let name = around[&id].name.clone();
        drop(around);
        self.emit(Event::Found(id, name));
        Ok(())
    }
}

/// Se relie, s'abonne aux réponses et renvoie la taille maximale d'une écriture.
fn open(shared: &Arc<Shared>, turn: u32, address: u64, kind: BluetoothAddressType) -> Result<(Link, usize)> {
    let device = if kind == BluetoothAddressType::Unspecified {
        BluetoothLEDevice::FromBluetoothAddressAsync(address)?
    } else {
        BluetoothLEDevice::FromBluetoothAddressWithBluetoothAddressTypeAsync(address, kind)?
    }
    .join()?;
    let session = GattSession::FromDeviceIdAsync(&device.BluetoothDeviceId()?)?.join()?;
    session.SetMaintainConnection(true)?;
    let found = device.GetGattServicesForUuidWithCacheModeAsync(uuid(SERVICE), BluetoothCacheMode::Uncached)?.join()?;
    ensure(found.Status()?)?;
    let service = found.Services()?.GetAt(0)?;
    let characteristic = |short| {
        let found = service.GetCharacteristicsForUuidWithCacheModeAsync(uuid(short), BluetoothCacheMode::Uncached)?.join()?;
        ensure(found.Status()?)?;
        found.Characteristics()?.GetAt(0)
    };
    let write = characteristic(CHAR_WRITE)?;
    let watcher = Arc::downgrade(shared);
    let status = device.ConnectionStatusChanged(&TypedEventHandler::new(move |device: windows::core::Ref<BluetoothLEDevice>, _| {
        if let (Some(shared), Some(device)) = (watcher.upgrade(), device.as_ref())
            && device.ConnectionStatus()? == BluetoothConnectionStatus::Disconnected
        {
            shared.lost(turn);
        }
        Ok(())
    }))?;
    let mut link = Link { device, session, service: service.clone(), write, notify: vec![], status };
    for short in [CHAR_REPLY, CHAR_FLOW] {
        let c = characteristic(short)?;
        let listener = Arc::downgrade(shared);
        let token = c.ValueChanged(&TypedEventHandler::new(move |_, args: windows::core::Ref<GattValueChangedEventArgs>| {
            if let (Some(shared), Some(args)) = (listener.upgrade(), args.as_ref())
                && shared.is_current(turn)
            {
                let value = bytes(&args.CharacteristicValue()?)?;
                shared.emit(if short == CHAR_FLOW { Event::Flow(value) } else { Event::Reply(value) });
            }
            Ok(())
        }))?;
        link.notify.push((c.clone(), token));
        let mode = if c.CharacteristicProperties()?.contains(GattCharacteristicProperties::Notify) {
            GattClientCharacteristicConfigurationDescriptorValue::Notify
        } else {
            GattClientCharacteristicConfigurationDescriptorValue::Indicate
        };
        ensure(c.WriteClientCharacteristicConfigurationDescriptorAsync(mode)?.join()?)?;
    }
    // Trois octets de chaque échange reviennent au protocole Bluetooth.
    let max = link.session.MaxPduSize()?.saturating_sub(3).max(20) as usize;
    Ok((link, max))
}

/// Poignée utilisée par le pilote.
pub struct Ble {
    shared: Arc<Shared>,
    watcher: Mutex<Option<BluetoothLEAdvertisementWatcher>>,
}

impl Ble {
    pub fn start(emit: impl Fn(Event) + Send + Sync + 'static) -> Self {
        let shared = Arc::new(Shared { emit: Box::new(emit), around: Mutex::default(), current: Mutex::default() });
        let state = shared.clone();
        std::thread::spawn(move || {
            let find = || -> Result<Radio> { BluetoothAdapter::GetDefaultAsync()?.join()?.GetRadioAsync()?.join() };
            let mut told = false;
            // Une clé Bluetooth peut être branchée après l'ouverture.
            let radio = loop {
                match find() {
                    Ok(radio) => break radio,
                    Err(_) if !told => state.emit(Event::PoweredOff),
                    Err(_) => {}
                }
                told = true;
                std::thread::sleep(Duration::from_secs(5));
            };
            state.radio(&radio);
            let changed = state.clone();
            let _ = radio.StateChanged(&TypedEventHandler::new(move |radio: windows::core::Ref<Radio>, _| {
                if let Some(radio) = radio.as_ref() {
                    changed.radio(radio);
                }
                Ok(())
            }));
            // La radio doit rester en vie pour signaler ses changements.
            loop {
                std::thread::park();
            }
        });
        Self { shared, watcher: Mutex::default() }
    }

    /// Envoie un paquet et attend que Windows l'ait pris. `None` si la liaison est coupée.
    pub fn write(&self, bytes: &[u8]) -> Option<bool> {
        let write = self.shared.current.lock().unwrap().link.as_ref()?.write.clone();
        let send = || -> Result<()> {
            let writer = DataWriter::new()?;
            writer.WriteBytes(bytes)?;
            ensure(write.WriteValueWithOptionAsync(&writer.DetachBuffer()?, GattWriteOption::WriteWithoutResponse)?.join()?)
        };
        send().ok().map(|()| true)
    }

    /// Cherche les imprimantes à portée.
    pub fn scan(&self, on: bool) {
        let mut watcher = self.watcher.lock().unwrap();
        if on && watcher.as_ref().is_some_and(|w| w.Status() == Ok(BluetoothLEAdvertisementWatcherStatus::Started)) {
            return;
        }
        if let Some(old) = watcher.take() {
            let _ = old.Stop();
        }
        if on {
            let shared = self.shared.clone();
            let start = || -> Result<BluetoothLEAdvertisementWatcher> {
                let w = BluetoothLEAdvertisementWatcher::new()?;
                w.SetScanningMode(BluetoothLEScanningMode::Active)?;
                w.Received(&TypedEventHandler::new(
                    move |_, ad: windows::core::Ref<BluetoothLEAdvertisementReceivedEventArgs>| ad.as_ref().map_or(Ok(()), |ad| shared.heard(ad)),
                ))?;
                w.Start()?;
                Ok(w)
            };
            *watcher = start().ok();
        }
    }

    /// Se relie à une imprimante annoncée, en quittant la précédente. `false` si elle est inconnue.
    pub fn connect(&self, id: &str) -> bool {
        let Some((address, kind)) = self.shared.around.lock().unwrap().get(id).map(|s| (s.address, s.kind)) else { return false };
        let turn = self.shared.reset();
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let Ok((link, max)) = open(&shared, turn, address, kind) else {
                if shared.is_current(turn) {
                    shared.emit(Event::Lost);
                }
                return;
            };
            let device = link.device.clone();
            {
                let mut current = shared.current.lock().unwrap();
                if current.turn != turn {
                    return;
                }
                current.link = Some(link);
            }
            // La coupure a pu arriver pendant l'abonnement.
            if device.ConnectionStatus() == Ok(BluetoothConnectionStatus::Connected) {
                shared.emit(Event::Ready(max));
            } else {
                shared.lost(turn);
            }
        });
        true
    }

    /// Coupe la liaison, ou abandonne une connexion en cours.
    pub fn disconnect(&self) {
        self.shared.reset();
    }
}
