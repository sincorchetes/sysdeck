//! The form to add a printer (`docs/design/printing.md`, "Connection selector"). It holds what
//! the user typed and chose, and turns it into a [`NewPrinter`] only through the validators of
//! [`crate::connection`]: nothing typed reaches the helper as it is.

use sysdeck_ipp::{Ppd, PrinterName};

use crate::{
    connection::{DeviceUri, Kind, Refused},
    discovery::{NetworkPrinter, ServiceKind, UsbPrinter},
    helper::{Driver, NewPrinter},
};

const MOST_HOST: usize = 253;
const MOST_PORT: usize = 5;
const MOST_PATH: usize = 127;
const MOST_NAME: usize = 127;

/// The rows of the form, in the order the keys move through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Connection,
    Host,
    Port,
    Resource,
    /// A make to look for among the installed PPDs.
    Search,
    Driver,
    Name,
}

const MANUAL: [Field; 7] = [
    Field::Connection,
    Field::Host,
    Field::Port,
    Field::Resource,
    Field::Search,
    Field::Driver,
    Field::Name,
];
/// A device that was found is chosen by identity: its address is not retyped.
const FOUND: [Field; 3] = [Field::Search, Field::Driver, Field::Name];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub kind: Kind,
    pub host: String,
    pub port: String,
    pub resource: String,
    pub search: String,
    pub name: String,
    /// What the driver row cycles through; the first is always driverless.
    pub drivers: Vec<Driver>,
    pub driver: usize,
    pub focus: Field,
    /// The URI of a printer that was found, already built from validated parts.
    pub fixed: Option<DeviceUri>,
    /// The IEEE 1284 id of a USB printer, to look for the PPD that matches it.
    pub device_id: Option<String>,
    /// What was built when the user asked to add, waiting for the answer.
    pub staged: Option<NewPrinter>,
    pub refused: Option<Refused>,
}

/// A queue name from free text: every character that a name cannot have becomes `_`.
pub fn suggest_name(text: &str) -> String {
    let name: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .take(MOST_NAME)
        .collect();
    name.trim_matches('_').to_owned()
}

impl Form {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            host: String::new(),
            port: String::new(),
            resource: String::new(),
            search: String::new(),
            name: String::new(),
            drivers: vec![Driver::Driverless],
            driver: 0,
            focus: Field::Connection,
            fixed: None,
            device_id: None,
            staged: None,
            refused: None,
        }
    }

    /// The form for a printer that is not on the list: the user fills the fields.
    pub fn manual() -> Self {
        Self::new(Kind::Ipps)
    }

    /// A printer announced on the network: its parts are checked again here.
    pub fn from_network(found: &NetworkPrinter) -> Option<Self> {
        let kind = match found.kind {
            ServiceKind::Ipps => Kind::Ipps,
            ServiceKind::Ipp => Kind::Ipp,
            ServiceKind::Lpd => return None,
        };
        let host = found
            .host
            .clone()
            .or_else(|| found.address.map(|address| address.to_string()))?;
        let resource = found.resource.clone().unwrap_or_default();
        let uri = DeviceUri::build(kind, &host, &found.port.to_string(), &resource).ok()?;
        let mut form = Self::new(kind);
        form.fixed = Some(uri);
        form.name = suggest_name(found.service.as_str());
        form.focus = Field::Driver;
        Some(form)
    }

    /// A printer on a USB port, named as the device says it.
    pub fn from_usb(found: &UsbPrinter) -> Option<Self> {
        let (make, model) = found.make_and_model();
        let serial = found.serial.as_ref().map(|serial| serial.as_str());
        let uri = DeviceUri::usb(make?.as_str(), model.as_ref()?.as_str(), serial).ok()?;
        let mut form = Self::new(Kind::Ipps);
        form.fixed = Some(uri);
        form.device_id = found.device_id.as_ref().map(|id| id.as_str().to_owned());
        form.name = model
            .map(|model| suggest_name(model.as_str()))
            .unwrap_or_default();
        form.focus = Field::Driver;
        Some(form)
    }

    /// The rows that are shown and can take the keys.
    pub fn fields(&self) -> &'static [Field] {
        if self.fixed.is_some() {
            &FOUND
        } else {
            &MANUAL
        }
    }

    fn step(&mut self, delta: isize) {
        let fields = self.fields();
        let at = fields.iter().position(|f| *f == self.focus).unwrap_or(0);
        let next = at.saturating_add_signed(delta).min(fields.len() - 1);
        self.focus = fields[next];
        self.staged = None;
    }

    pub fn next(&mut self) {
        self.step(1);
    }

    pub fn previous(&mut self) {
        self.step(-1);
    }

    /// Left and right on a row that is a choice: the kind of connection, or the driver.
    pub fn choose(&mut self, delta: isize) {
        self.staged = None;
        match self.focus {
            Field::Connection => {
                let at = Kind::ALL.iter().position(|k| *k == self.kind).unwrap_or(0);
                let next = (at + Kind::ALL.len()).saturating_add_signed(delta) % Kind::ALL.len();
                self.kind = Kind::ALL[next];
            }
            Field::Driver => {
                let len = self.drivers.len();
                self.driver = (self.driver + len).saturating_add_signed(delta) % len;
            }
            _ => {}
        }
    }

    fn text_mut(&mut self) -> Option<(&mut String, usize)> {
        match self.focus {
            Field::Host => Some((&mut self.host, MOST_HOST)),
            Field::Port => Some((&mut self.port, MOST_PORT)),
            Field::Resource => Some((&mut self.resource, MOST_PATH)),
            Field::Search => Some((&mut self.search, MOST_NAME)),
            Field::Name => Some((&mut self.name, MOST_NAME)),
            Field::Connection | Field::Driver => None,
        }
    }

    pub fn type_char(&mut self, c: char) {
        self.staged = None;
        if let Some((text, most)) = self.text_mut()
            && !c.is_control()
            && text.chars().count() < most
        {
            text.push(c);
        }
    }

    pub fn backspace(&mut self) {
        self.staged = None;
        if let Some((text, _)) = self.text_mut() {
            text.pop();
        }
    }

    /// The installed PPDs that cupsd listed: driverless stays first, and the first PPD is the
    /// one chosen, because the user looked for one.
    pub fn set_drivers(&mut self, found: &[Ppd]) {
        self.drivers = std::iter::once(Driver::Driverless)
            .chain(found.iter().map(|ppd| Driver::Installed(ppd.name.clone())))
            .collect();
        self.driver = usize::from(self.drivers.len() > 1);
        self.staged = None;
    }

    /// The URI as it will be sent, or why the fields do not make one.
    pub fn uri(&self) -> Result<DeviceUri, Refused> {
        match &self.fixed {
            Some(uri) => Ok(uri.clone()),
            None => DeviceUri::build(self.kind, &self.host, &self.port, &self.resource),
        }
    }

    /// Validates everything and keeps what would be added, to ask once more.
    pub fn stage(&mut self) -> Result<(), Refused> {
        self.staged = None;
        self.refused = None;
        let built = self.uri().and_then(|uri| {
            let name = PrinterName::new(&self.name).map_err(|_| Refused::Name)?;
            let driver = self
                .drivers
                .get(self.driver)
                .cloned()
                .ok_or(Refused::Name)?;
            Ok(NewPrinter { name, uri, driver })
        });
        match built {
            Ok(printer) => {
                self.staged = Some(printer);
                Ok(())
            }
            Err(refused) => {
                self.refused = Some(refused);
                Err(refused)
            }
        }
    }
}

#[cfg(test)]
mod tests;
