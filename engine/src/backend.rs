//! The only door between the engine and the operating system.

use std::collections::{HashMap, HashSet};

use crate::catalog::Catalog;
use crate::model::{Edition, NetInterface, Protection, RestorePoint, StartupItem, Target, Usage, Value, BALANCED_PLAN};
use crate::Error;

pub trait SystemBackend {
    fn read(&self, target: &Target) -> Result<Value, Error>;
    fn write(&mut self, target: &Target, value: &Value) -> Result<(), Error>;
    /// The Windows build number, such as 26200.
    fn windows_build(&self) -> u32;
    /// Whether this system can hold `value` in `target` at all. Most targets
    /// take anything; a power plan must be one the computer offers.
    fn offers(&self, _target: &Target, _value: &Value) -> bool {
        true
    }
    /// Home, Pro and so on: some policies work only on some editions.
    fn edition(&self) -> Edition {
        Edition::Pro
    }
    /// Whether Windows can make restore points here.
    fn protection(&self) -> Protection {
        Protection::Unknown
    }
    /// Asks Windows for a restore point. Called once, before the first write of a run.
    fn restore_point(&mut self) -> RestorePoint;
    /// What the computer is using right now, when it can be measured.
    fn usage(&self) -> Option<Usage> {
        None
    }
    /// The programs Windows starts at sign-in. Whether each may run is read
    /// with [`SystemBackend::read`] on its target.
    fn startup_items(&self) -> Vec<StartupItem> {
        Vec::new()
    }
    /// The connected network adapters.
    fn interfaces(&self) -> Vec<NetInterface> {
        Vec::new()
    }
}

/// The value a target has when nothing was ever written to it.
pub fn absent(target: &Target) -> Value {
    match target {
        Target::Registry { .. } => Value::Reg(None),
        Target::RegistryKey { .. } => Value::Key(false),
        Target::Service { .. } => Value::Service(None),
        Target::Appx { .. } => Value::Appx(false),
        Target::Task { .. } => Value::Task(None),
        Target::PowerPlan => Value::PowerPlan(BALANCED_PLAN.to_string()),
        Target::Program { .. } => Value::Program(false),
        Target::Startup { .. } => Value::Startup(true),
        Target::Dns { .. } => Value::Dns(None),
        Target::Doh { .. } => Value::Doh(None),
    }
}

/// An in-memory system for tests and dry runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FakeBackend {
    pub state: HashMap<Target, Value>,
    pub build: u32,
    /// Writes to these targets fail, to test what happens mid-apply.
    pub fail_on: HashSet<Target>,
    /// Values this system does not offer, such as a power plan it lacks.
    pub not_offered: HashSet<Value>,
    pub edition: Edition,
    pub protection: Protection,
    /// How many restore points were asked for.
    pub restore_points: u32,
    /// What the fake computer says it is using.
    pub usage: Option<Usage>,
    pub startup: Vec<StartupItem>,
    pub interfaces: Vec<NetInterface>,
}

impl FakeBackend {
    /// A system where every target of the catalog holds its Windows default.
    pub fn with_defaults(catalog: &Catalog) -> Self {
        let mut backend = FakeBackend { build: 26200, ..Default::default() };
        for action in catalog.tweaks.iter().flat_map(|tweak| &tweak.actions) {
            backend.set(action.target(), action.off_value());
        }
        backend
    }

    pub fn set(&mut self, target: Target, value: Value) {
        if value == absent(&target) {
            self.state.remove(&target);
        } else {
            self.state.insert(target, value);
        }
    }
}

impl SystemBackend for FakeBackend {
    fn read(&self, target: &Target) -> Result<Value, Error> {
        Ok(self.state.get(target).cloned().unwrap_or_else(|| absent(target)))
    }

    fn write(&mut self, target: &Target, value: &Value) -> Result<(), Error> {
        if self.fail_on.contains(target) {
            return Err(Error::Backend(format!("cannot write {target}")));
        }
        if value.is_missing() {
            return Err(Error::Backend(format!("cannot delete {target}")));
        }
        self.set(target.clone(), value.clone());
        Ok(())
    }

    fn windows_build(&self) -> u32 {
        self.build
    }

    fn offers(&self, _target: &Target, value: &Value) -> bool {
        !self.not_offered.contains(value)
    }

    fn edition(&self) -> Edition {
        self.edition
    }

    fn protection(&self) -> Protection {
        self.protection
    }

    fn restore_point(&mut self) -> RestorePoint {
        self.restore_points += 1;
        match self.protection {
            Protection::Off => RestorePoint::Failed("System Protection is turned off".to_string()),
            _ => RestorePoint::Created,
        }
    }

    fn usage(&self) -> Option<Usage> {
        self.usage
    }

    fn startup_items(&self) -> Vec<StartupItem> {
        self.startup.clone()
    }

    fn interfaces(&self) -> Vec<NetInterface> {
        self.interfaces.clone()
    }
}

/// Trial mode: reads come from the real system, writes stay in memory.
///
/// Everything above the backend behaves as if the writes were made, so the
/// whole flow can be tried with the system left untouched.
#[derive(Debug, Clone, Default)]
pub struct Overlay<B> {
    pub base: B,
    writes: HashMap<Target, Value>,
}

impl<B> Overlay<B> {
    pub fn new(base: B) -> Self {
        Overlay { base, writes: HashMap::new() }
    }
}

impl<B: SystemBackend> SystemBackend for Overlay<B> {
    fn read(&self, target: &Target) -> Result<Value, Error> {
        match self.writes.get(target) {
            Some(value) => Ok(value.clone()),
            None => self.base.read(target),
        }
    }

    fn write(&mut self, target: &Target, value: &Value) -> Result<(), Error> {
        if value.is_missing() {
            return Err(Error::Backend(format!("cannot delete {target}")));
        }
        self.writes.insert(target.clone(), value.clone());
        Ok(())
    }

    fn windows_build(&self) -> u32 {
        self.base.windows_build()
    }

    fn offers(&self, target: &Target, value: &Value) -> bool {
        self.base.offers(target, value)
    }

    fn edition(&self) -> Edition {
        self.base.edition()
    }

    fn protection(&self) -> Protection {
        self.base.protection()
    }

    fn restore_point(&mut self) -> RestorePoint {
        RestorePoint::Trial
    }

    fn usage(&self) -> Option<Usage> {
        self.base.usage()
    }

    fn startup_items(&self) -> Vec<StartupItem> {
        self.base.startup_items()
    }

    fn interfaces(&self) -> Vec<NetInterface> {
        self.base.interfaces()
    }
}

/// What the window runs on: the real system, or the same system under an
/// [`Overlay`] when the program has no right to change it.
#[derive(Debug, Clone)]
pub enum Mode<B> {
    Real(B),
    Trial(Overlay<B>),
}

impl<B: SystemBackend> SystemBackend for Mode<B> {
    fn read(&self, target: &Target) -> Result<Value, Error> {
        match self {
            Mode::Real(backend) => backend.read(target),
            Mode::Trial(backend) => backend.read(target),
        }
    }

    fn write(&mut self, target: &Target, value: &Value) -> Result<(), Error> {
        match self {
            Mode::Real(backend) => backend.write(target, value),
            Mode::Trial(backend) => backend.write(target, value),
        }
    }

    fn windows_build(&self) -> u32 {
        match self {
            Mode::Real(backend) => backend.windows_build(),
            Mode::Trial(backend) => backend.windows_build(),
        }
    }

    fn offers(&self, target: &Target, value: &Value) -> bool {
        match self {
            Mode::Real(backend) => backend.offers(target, value),
            Mode::Trial(backend) => backend.offers(target, value),
        }
    }

    fn edition(&self) -> Edition {
        match self {
            Mode::Real(backend) => backend.edition(),
            Mode::Trial(backend) => backend.edition(),
        }
    }

    fn protection(&self) -> Protection {
        match self {
            Mode::Real(backend) => backend.protection(),
            Mode::Trial(backend) => backend.protection(),
        }
    }

    fn restore_point(&mut self) -> RestorePoint {
        match self {
            Mode::Real(backend) => backend.restore_point(),
            Mode::Trial(backend) => backend.restore_point(),
        }
    }

    fn usage(&self) -> Option<Usage> {
        match self {
            Mode::Real(backend) => backend.usage(),
            Mode::Trial(backend) => backend.usage(),
        }
    }

    fn startup_items(&self) -> Vec<StartupItem> {
        match self {
            Mode::Real(backend) => backend.startup_items(),
            Mode::Trial(backend) => backend.startup_items(),
        }
    }

    fn interfaces(&self) -> Vec<NetInterface> {
        match self {
            Mode::Real(backend) => backend.interfaces(),
            Mode::Trial(backend) => backend.interfaces(),
        }
    }
}
