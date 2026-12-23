//! Bluetooth du Mac, directement sur CoreBluetooth.

use std::collections::HashMap;
use std::sync::Mutex;

use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_core_bluetooth::*;
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSString};

use super::{CHAR_FLOW, CHAR_REPLY, CHAR_WRITE, Event, SERVICE, ours};

#[derive(Default)]
struct Link {
    peripheral: Option<Retained<CBPeripheral>>,
    write: Option<Retained<CBCharacteristic>>,
    subscribed: u8,
}

struct Ivars {
    emit: Box<dyn Fn(Event) + Send + Sync>,
    link: Mutex<Link>,
    around: Mutex<HashMap<String, Retained<CBPeripheral>>>,
}

fn uuid(short: u16) -> Retained<CBUUID> {
    unsafe { CBUUID::UUIDWithString(&NSString::from_str(&format!("{short:04X}"))) }
}

fn is(chr: &CBCharacteristic, short: u16) -> bool {
    unsafe { chr.UUID().UUIDString().to_string() == format!("{short:04X}") }
}

define_class!(
    // SAFETY: NSObject n'impose rien aux sous-classes et `Delegate` n'implémente pas Drop.
    #[unsafe(super(NSObject))]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl CBCentralManagerDelegate for Delegate {
        #[unsafe(method(centralManagerDidUpdateState:))]
        fn state_changed(&self, central: &CBCentralManager) {
            let state = unsafe { central.state() };
            if state == CBManagerState::PoweredOn {
                self.emit(Event::PoweredOn);
            } else {
                self.reset();
                self.ivars().around.lock().unwrap().clear();
                if state == CBManagerState::Unauthorized {
                    self.emit(Event::Unauthorized);
                } else if state == CBManagerState::PoweredOff || state == CBManagerState::Unsupported {
                    self.emit(Event::PoweredOff);
                }
            }
        }

        #[unsafe(method(centralManager:didDiscoverPeripheral:advertisementData:RSSI:))]
        fn discovered(&self, _central: &CBCentralManager, p: &CBPeripheral, ad: &NSDictionary<NSString, AnyObject>, _rssi: &NSNumber) {
            let name = unsafe { ad.objectForKey(CBAdvertisementDataLocalNameKey) }
                .and_then(|o| o.downcast::<NSString>().ok())
                .or_else(|| unsafe { p.name() })
                .map(|n| n.to_string())
                .unwrap_or_default();
            if !ours(&name) {
                return;
            }
            let id = unsafe { p.identifier() }.UUIDString().to_string();
            self.ivars().around.lock().unwrap().insert(id.clone(), p.retain_());
            self.emit(Event::Found(id, name));
        }

        #[unsafe(method(centralManager:didConnectPeripheral:))]
        fn connected(&self, _central: &CBCentralManager, p: &CBPeripheral) {
            unsafe { p.discoverServices(Some(&NSArray::from_retained_slice(&[uuid(SERVICE)]))) };
        }

        #[unsafe(method(centralManager:didFailToConnectPeripheral:error:))]
        fn failed(&self, _central: &CBCentralManager, p: &CBPeripheral, _e: Option<&NSError>) {
            self.lost(p);
        }

        #[unsafe(method(centralManager:didDisconnectPeripheral:error:))]
        fn disconnected(&self, _central: &CBCentralManager, p: &CBPeripheral, _e: Option<&NSError>) {
            self.lost(p);
        }
    }

    unsafe impl CBPeripheralDelegate for Delegate {
        #[unsafe(method(peripheral:didDiscoverServices:))]
        fn services(&self, p: &CBPeripheral, _e: Option<&NSError>) {
            for s in unsafe { p.services() }.iter().flatten() {
                unsafe { p.discoverCharacteristics_forService(None, &s) };
            }
        }

        #[unsafe(method(peripheral:didDiscoverCharacteristicsForService:error:))]
        fn characteristics(&self, p: &CBPeripheral, s: &CBService, _e: Option<&NSError>) {
            if !self.current(p) {
                return;
            }
            for c in unsafe { s.characteristics() }.iter().flatten() {
                if is(&c, CHAR_WRITE) {
                    self.ivars().link.lock().unwrap().write = Some(c);
                } else if is(&c, CHAR_REPLY) || is(&c, CHAR_FLOW) {
                    unsafe { p.setNotifyValue_forCharacteristic(true, &c) };
                }
            }
        }

        #[unsafe(method(peripheral:didUpdateNotificationStateForCharacteristic:error:))]
        fn subscribed(&self, p: &CBPeripheral, _c: &CBCharacteristic, e: Option<&NSError>) {
            if e.is_some() || !self.current(p) {
                return;
            }
            let ready = {
                let mut link = self.ivars().link.lock().unwrap();
                link.subscribed += 1;
                link.subscribed == 2 && link.write.is_some()
            };
            if ready {
                let max = unsafe { p.maximumWriteValueLengthForType(CBCharacteristicWriteType::WithoutResponse) };
                self.emit(Event::Ready(max));
            }
        }

        #[unsafe(method(peripheral:didUpdateValueForCharacteristic:error:))]
        fn value(&self, p: &CBPeripheral, c: &CBCharacteristic, _e: Option<&NSError>) {
            if !self.current(p) {
                return;
            }
            let Some(data) = (unsafe { c.value() }) else { return };
            let bytes = data.to_vec();
            self.emit(if is(c, CHAR_FLOW) { Event::Flow(bytes) } else { Event::Reply(bytes) });
        }

        #[unsafe(method(peripheralIsReadyToSendWriteWithoutResponse:))]
        fn can_write(&self, _p: &CBPeripheral) {
            self.emit(Event::CanWrite);
        }
    }
);

trait RetainExt {
    fn retain_(&self) -> Retained<Self>;
}
impl RetainExt for CBPeripheral {
    fn retain_(&self) -> Retained<Self> {
        use objc2::Message;
        self.retain()
    }
}

impl Delegate {
    fn new(emit: Box<dyn Fn(Event) + Send + Sync>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars { emit, link: Mutex::default(), around: Mutex::default() });
        unsafe { msg_send![super(this), init] }
    }

    fn emit(&self, e: Event) {
        (self.ivars().emit)(e);
    }

    fn reset(&self) -> Option<Retained<CBPeripheral>> {
        std::mem::take(&mut *self.ivars().link.lock().unwrap()).peripheral
    }

    /// Après un changement d'imprimante, l'ancienne peut encore parler : on ne l'écoute plus.
    fn current(&self, p: &CBPeripheral) -> bool {
        self.ivars().link.lock().unwrap().peripheral.as_deref().is_some_and(|c| std::ptr::eq(c, p))
    }

    fn lost(&self, p: &CBPeripheral) {
        if self.current(p) {
            self.reset();
            self.emit(Event::Lost);
        }
    }
}

/// Poignée utilisée par le pilote. Tous les appels passent par la file série de CoreBluetooth.
pub struct Ble {
    queue: DispatchRetained<DispatchQueue>,
    shared: Shared,
}

struct Shared {
    central: Retained<CBCentralManager>,
    delegate: Retained<Delegate>,
}
// SAFETY: ces objets ne sont touchés que depuis `queue`, une file série.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}
unsafe impl Send for Ble {}

impl Ble {
    pub fn start(emit: impl Fn(Event) + Send + Sync + 'static) -> Self {
        let queue = DispatchQueue::new("fichero.ble", DispatchQueueAttr::SERIAL);
        let delegate = Delegate::new(Box::new(emit));
        let central = unsafe {
            CBCentralManager::initWithDelegate_queue(
                CBCentralManager::alloc(),
                Some(ProtocolObject::from_ref(&*delegate)),
                Some(&queue),
            )
        };
        Self { queue, shared: Shared { central, delegate } }
    }

    /// Envoie un paquet. Renvoie `false` si le tampon de macOS est plein (attendre `CanWrite`)
    /// et `None` si la liaison est coupée.
    pub fn write(&self, bytes: &[u8]) -> Option<bool> {
        let mut out = None;
        let shared = &self.shared;
        self.queue.exec_sync(|| {
            let link = shared.delegate.ivars().link.lock().unwrap();
            if let (Some(p), Some(c)) = (&link.peripheral, &link.write) {
                out = Some(unsafe {
                    let ok = p.canSendWriteWithoutResponse();
                    if ok {
                        p.writeValue_forCharacteristic_type(&NSData::with_bytes(bytes), c, CBCharacteristicWriteType::WithoutResponse);
                    }
                    ok
                });
            }
        });
        out
    }

    /// Cherche les imprimantes à portée. Relancer la recherche fait réannoncer celles qui sont toujours là.
    pub fn scan(&self, on: bool) {
        let shared = &self.shared;
        self.queue.exec_sync(|| unsafe {
            let central = &shared.central;
            if central.state() == CBManagerState::PoweredOn {
                central.stopScan();
                if on {
                    central.scanForPeripheralsWithServices_options(None, None);
                }
            }
        });
    }

    /// Se relie à une imprimante annoncée, en quittant la précédente. `false` si elle est inconnue.
    pub fn connect(&self, id: &str) -> bool {
        let shared = &self.shared;
        let mut found = false;
        self.queue.exec_sync(|| {
            let (central, delegate) = (&shared.central, &shared.delegate);
            let Some(p) = delegate.ivars().around.lock().unwrap().get(id).cloned() else { return };
            found = true;
            let old = delegate.reset();
            delegate.ivars().link.lock().unwrap().peripheral = Some(p.clone());
            unsafe {
                if let Some(old) = old {
                    central.cancelPeripheralConnection(&old);
                }
                p.setDelegate(Some(ProtocolObject::from_ref(&**delegate)));
                central.connectPeripheral_options(&p, None);
            }
        });
        found
    }

    /// Coupe la liaison, ou abandonne une connexion en cours.
    pub fn disconnect(&self) {
        let shared = &self.shared;
        self.queue.exec_sync(|| {
            if let Some(p) = shared.delegate.reset() {
                unsafe { shared.central.cancelPeripheralConnection(&p) };
            }
        });
    }
}
