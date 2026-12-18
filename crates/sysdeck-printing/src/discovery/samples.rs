//! What the tests of the panel and of the jobs share: found printers and a discovery with fixed
//! answers that counts how often it was asked. Dev-only (`cfg(test)`).

use std::{
    future::Future,
    pin::Pin,
    sync::atomic::{AtomicUsize, Ordering},
};

use sysdeck_ipp::SafeText;

use super::{Discovery, Found, NetworkPrinter, ServiceKind, UsbPrinter};

fn text(raw: &str) -> SafeText {
    SafeText::new(raw, 120)
}

pub fn usb() -> UsbPrinter {
    UsbPrinter {
        vendor_id: 0x03f0,
        product_id: 0x012a,
        manufacturer: Some(text("HP")),
        product: Some(text("LaserJet 1020")),
        serial: Some(text("ABC123")),
        device_id: Some(text("MFG:HP;MDL:LaserJet 1020;")),
        bus_path: Some("/dev/bus/usb/001/006".into()),
        sysfs: "1-4".into(),
    }
}

pub fn network() -> NetworkPrinter {
    NetworkPrinter {
        service: text("Office"),
        kind: ServiceKind::Ipps,
        host: Some("office.local".into()),
        address: Some("192.168.1.20".parse().unwrap()),
        port: 631,
        resource: Some("ipp/print".into()),
        model: text("Acme LaserJet 4000"),
        note: text("Second floor"),
        uuid: Some("0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0".into()),
        formats: text("application/pdf"),
        color: Some(true),
        duplex: Some(false),
        driverless: true,
    }
}

pub fn found() -> Found {
    Found {
        usb: vec![usb()],
        network: Some(vec![network()]),
    }
}

/// Answers with `found` every time and counts the looks.
pub struct Fixed {
    pub found: Found,
    pub looks: AtomicUsize,
}

impl Fixed {
    pub fn new(found: Found) -> Self {
        Self {
            found,
            looks: AtomicUsize::new(0),
        }
    }

    pub fn looks(&self) -> usize {
        self.looks.load(Ordering::SeqCst)
    }
}

impl Discovery for Fixed {
    fn usb(&self) -> Vec<UsbPrinter> {
        self.looks.fetch_add(1, Ordering::SeqCst);
        self.found.usb.clone()
    }

    fn network(&self) -> Pin<Box<dyn Future<Output = Option<Vec<NetworkPrinter>>> + Send + '_>> {
        Box::pin(async move { self.found.network.clone() })
    }
}
