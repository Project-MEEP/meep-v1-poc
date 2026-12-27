//! A Secret Service that keeps its items in memory, on a message bus of its own, for
//! `linux_secret_service.rs`. It speaks the freedesktop.org Secret Service protocol (version 0.2)
//! as far as `OsKeyStore` uses it, on a real `dbus-daemon`, so the whole path from the keychain
//! code to the bus is tested on a runner that has no password store.
//!
//! The bus is private: its address is a socket in a temporary folder, and it starts no service of
//! the computer it runs on, so a test never reaches a person's own password store.
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use hkdf::Hkdf;
use sha2::Sha256;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use tempfile::TempDir;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::{OwnedObjectPath, OwnedVariant, Variant, fdo, interface};

const SERVICE_PATH: &str = "/org/freedesktop/secrets";
/// The collection behind the alias `default`. An item's path is one below it.
pub const DEFAULT_COLLECTION: &str = "/org/freedesktop/secrets/collection/login";
const SESSION_PATH: &str = "/org/freedesktop/secrets/session/s1";
const PROMPT_PATH: &str = "/org/freedesktop/secrets/prompt/p1";
/// The protocol's "no object": no prompt is needed, or there is no such collection.
const NONE_PATH: &str = "/";
const ALGORITHM: &str = "dh-ietf1024-sha256-aes128-cbc-pkcs7";

/// A message bus that only this test uses. It is stopped when dropped.
pub struct Bus {
    daemon: Child,
    pub address: String,
    _dir: TempDir,
}

impl Bus {
    pub fn start() -> Bus {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("bus.conf");
        // The policy of the standard session bus, without its service folders.
        let text = format!(
            r#"<busconfig>
  <type>session</type>
  <listen>unix:path={}</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#,
            dir.path().join("bus").display()
        );
        std::fs::write(&config, text).unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address=1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .expect("these tests need `dbus-daemon` (Debian and Ubuntu: the package `dbus`)");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_string();
        assert!(!address.is_empty(), "the message bus did not start");
        Bus {
            daemon,
            address,
            _dir: dir,
        }
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

/// One item as the password store keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    pub attributes: BTreeMap<String, String>,
    pub content_type: String,
    pub secret: Vec<u8>,
}

/// What the person does when the locked store asks them to unlock it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Person {
    Unlocks,
    Dismisses,
}

#[derive(Debug)]
struct State {
    items: BTreeMap<String, Item>,
    made: u32,
    locked: bool,
    person: Person,
    prompts: u32,
    session_key: [u8; 16],
}

type Shared = Arc<Mutex<State>>;

/// The password store, on its own bus.
pub struct FakeSecretService {
    state: Shared,
    _connection: zbus::Connection,
    pub bus: Bus,
}

impl FakeSecretService {
    /// An unlocked store with no items.
    pub fn unlocked() -> FakeSecretService {
        FakeSecretService::start(false, Person::Dismisses)
    }

    /// A locked store with no items, and what the person does when asked to unlock it.
    pub fn locked(person: Person) -> FakeSecretService {
        FakeSecretService::start(true, person)
    }

    fn start(locked: bool, person: Person) -> FakeSecretService {
        let bus = Bus::start();
        let state = Arc::new(Mutex::new(State {
            items: BTreeMap::new(),
            made: 0,
            locked,
            person,
            prompts: 0,
            session_key: [0; 16],
        }));
        let connection = zbus::block_on(
            zbus::connection::Builder::address(bus.address.as_str())
                .serve_at(SERVICE_PATH, ServiceObject(state.clone()))
                .serve_at(DEFAULT_COLLECTION, CollectionObject(state.clone()))
                .serve_at_fallback(DEFAULT_COLLECTION, ItemObject(state.clone()))
                .serve_at(PROMPT_PATH, PromptObject(state.clone()))
                .name("org.freedesktop.secrets")
                .build(),
        )
        .expect("serve the password store");
        FakeSecretService {
            state,
            _connection: connection,
            bus,
        }
    }

    /// Put `item` in the store, as an earlier version of Meep left it there.
    pub fn seed(&self, item: Item) {
        lock(&self.state).add(item);
    }

    /// Every item, oldest first.
    pub fn items(&self) -> Vec<Item> {
        lock(&self.state).items.values().cloned().collect()
    }

    /// The items' paths, oldest first: a replaced secret keeps its item's path.
    pub fn paths(&self) -> Vec<String> {
        lock(&self.state).items.keys().cloned().collect()
    }

    /// How often the person was asked to unlock the store.
    pub fn prompts(&self) -> u32 {
        lock(&self.state).prompts
    }
}

fn lock(state: &Shared) -> MutexGuard<'_, State> {
    state.lock().unwrap()
}

fn path(text: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(text).unwrap()
}

impl State {
    fn add(&mut self, item: Item) -> String {
        self.made += 1;
        let path = format!("{DEFAULT_COLLECTION}/{:04}", self.made);
        self.items.insert(path.clone(), item);
        path
    }

    fn unlocked(&self) -> fdo::Result<()> {
        if self.locked {
            return Err(fdo::Error::AccessDenied("the store is locked".into()));
        }
        Ok(())
    }

    fn item(&mut self, header: Option<&Header<'_>>) -> fdo::Result<&mut Item> {
        header
            .and_then(|header| header.path())
            .and_then(|path| self.items.get_mut(path.as_str()))
            .ok_or_else(|| fdo::Error::UnknownObject("no such item".into()))
    }

    fn encrypt(&self, item: &Item) -> Secret {
        let iv = [0x24; 16];
        let value = cbc::Encryptor::<aes::Aes128>::new_from_slices(&self.session_key, &iv)
            .unwrap()
            .encrypt_padded_vec::<Pkcs7>(&item.secret);
        (
            path(SESSION_PATH),
            iv.to_vec(),
            value,
            item.content_type.clone(),
        )
    }

    fn decrypt(&self, (_, iv, value, _): &Secret) -> Vec<u8> {
        cbc::Decryptor::<aes::Aes128>::new_from_slices(&self.session_key, iv)
            .unwrap()
            .decrypt_padded_vec::<Pkcs7>(value)
            .unwrap()
    }
}

/// The protocol's `Secret` structure: session, parameters (the AES initialization vector), value
/// and content type.
type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

struct ServiceObject(Shared);

#[interface(name = "org.freedesktop.Secret.Service")]
impl ServiceObject {
    /// The Diffie-Hellman exchange with 1 as this side's private key: its public key is then the
    /// generator, 2, and the shared secret is the client's public key. That hides nothing, and
    /// nothing here is secret; the client runs its real exchange either way.
    fn open_session(
        &self,
        algorithm: String,
        input: OwnedVariant,
    ) -> fdo::Result<(OwnedVariant, OwnedObjectPath)> {
        if algorithm != ALGORITHM {
            return Err(fdo::Error::NotSupported(algorithm));
        }
        let client_key = Vec::<u8>::try_from(input).unwrap();
        let mut shared = vec![0; 128 - client_key.len()];
        shared.extend_from_slice(&client_key);
        let mut key = [0; 16];
        Hkdf::<Sha256>::new(None, &shared)
            .expand(&[], &mut key)
            .unwrap();
        lock(&self.0).session_key = key;
        let public_key = OwnedVariant::try_from(Variant::from(vec![2_u8])).unwrap();
        Ok((public_key, path(SESSION_PATH)))
    }

    /// The unlocked and the locked items that hold every given attribute.
    fn search_items(
        &self,
        attributes: HashMap<String, String>,
    ) -> (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) {
        let state = lock(&self.0);
        let found = state
            .items
            .iter()
            .filter(|(_, item)| {
                attributes
                    .iter()
                    .all(|(name, value)| item.attributes.get(name) == Some(value))
            })
            .map(|(found, _)| path(found))
            .collect();
        if state.locked {
            (Vec::new(), found)
        } else {
            (found, Vec::new())
        }
    }

    fn unlock(&self, objects: Vec<OwnedObjectPath>) -> (Vec<OwnedObjectPath>, OwnedObjectPath) {
        if lock(&self.0).locked {
            (Vec::new(), path(PROMPT_PATH))
        } else {
            (objects, path(NONE_PATH))
        }
    }

    fn read_alias(&self, name: String) -> OwnedObjectPath {
        path(if name == "default" {
            DEFAULT_COLLECTION
        } else {
            NONE_PATH
        })
    }
}

struct CollectionObject(Shared);

#[interface(name = "org.freedesktop.Secret.Collection")]
impl CollectionObject {
    fn create_item(
        &self,
        properties: HashMap<String, OwnedVariant>,
        secret: Secret,
        replace: bool,
    ) -> fdo::Result<(OwnedObjectPath, OwnedObjectPath)> {
        let mut state = lock(&self.0);
        state.unlocked()?;
        let mut properties = properties;
        let mut property = |name: &str| {
            properties
                .remove(&format!("org.freedesktop.Secret.Item.{name}"))
                .unwrap()
        };
        let item = Item {
            label: String::try_from(property("Label")).unwrap(),
            attributes: BTreeMap::try_from(property("Attributes")).unwrap(),
            content_type: secret.3.clone(),
            secret: state.decrypt(&secret),
        };
        let same = state
            .items
            .iter()
            .find(|(_, held)| replace && held.attributes == item.attributes)
            .map(|(found, _)| found.clone());
        let made = match same {
            Some(found) => {
                state.items.insert(found.clone(), item);
                found
            }
            None => state.add(item),
        };
        Ok((path(&made), path(NONE_PATH)))
    }

    #[zbus(property)]
    fn locked(&self) -> bool {
        lock(&self.0).locked
    }
}

struct ItemObject(Shared);

#[interface(name = "org.freedesktop.Secret.Item")]
impl ItemObject {
    fn get_secret(
        &self,
        _session: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<(Secret,)> {
        let mut state = lock(&self.0);
        state.unlocked()?;
        let item = state.item(Some(&header))?.clone();
        Ok((state.encrypt(&item),))
    }

    fn set_secret(&self, secret: Secret, #[zbus(header)] header: Header<'_>) -> fdo::Result<()> {
        let mut state = lock(&self.0);
        state.unlocked()?;
        let value = state.decrypt(&secret);
        let item = state.item(Some(&header))?;
        item.secret = value;
        item.content_type = secret.3;
        Ok(())
    }

    fn delete(&self, #[zbus(header)] header: Header<'_>) -> fdo::Result<OwnedObjectPath> {
        let mut state = lock(&self.0);
        state.unlocked()?;
        state.item(Some(&header))?;
        if let Some(gone) = header.path() {
            state.items.remove(gone.as_str());
        }
        Ok(path(NONE_PATH))
    }

    #[zbus(property)]
    fn locked(&self) -> bool {
        lock(&self.0).locked
    }

    #[zbus(property)]
    fn attributes(
        &self,
        #[zbus(header)] header: Option<Header<'_>>,
    ) -> fdo::Result<HashMap<String, String>> {
        let mut state = lock(&self.0);
        let item = state.item(header.as_ref())?;
        Ok(item.attributes.clone().into_iter().collect())
    }
}

struct PromptObject(Shared);

#[interface(name = "org.freedesktop.Secret.Prompt")]
impl PromptObject {
    async fn prompt(
        &self,
        _window_id: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let dismissed = {
            let mut state = lock(&self.0);
            state.prompts += 1;
            let dismissed = state.person == Person::Dismisses;
            state.locked = dismissed;
            dismissed
        };
        Self::completed(&emitter, dismissed, Variant::from("")).await?;
        Ok(())
    }

    #[zbus(signal)]
    async fn completed(
        emitter: &SignalEmitter<'_>,
        dismissed: bool,
        result: Variant<'_>,
    ) -> zbus::Result<()>;
}
