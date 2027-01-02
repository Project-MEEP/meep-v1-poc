//! The owner's browser at the start of Meep: it reads the launch file and signs in with what that file carries.

use super::{Ask, Meep, exchange_raw, launch, parse};
use meep_web::launch::testing::Carried;
use std::collections::HashSet;
use std::fs;
use std::net::{SocketAddr, SocketAddrV4};
use std::path::Path;

/// What the browser finds in the launch file, and where Meep is.
pub struct Opened {
    pub address: SocketAddrV4,
    pub file: Carried,
}

/// What a browser reads from the launch file, which is therefore written before it is shown.
pub fn read_launch_file(path: &Path) -> Opened {
    let page = fs::read_to_string(path).unwrap();
    let value_of = |attribute: &str| {
        let after = page.split(&format!("{attribute}=\"")).nth(1).unwrap();
        after.split('"').next().unwrap().to_string()
    };
    Opened {
        address: value_of("data-host").parse().unwrap(),
        file: Carried {
            path: value_of("data-path"),
            token: value_of("data-token"),
            proof_key: value_of("data-proof-key"),
        },
    }
}

/// The sign-in that the page of the launch file sends, and the request that follows it. It gives the
/// request for the start page, as the browser that signed in sends it.
pub async fn sign_in(opened: &Opened) -> Option<Ask> {
    let ask = sign_in_form(opened).await;
    let received = exchange_raw(SocketAddr::V4(opened.address), ask.raw()).await;
    let reply = parse(&received.ok()?);
    if reply.status != 200 {
        return None;
    }
    let cookie = reply.header("set-cookie")?.split(';').next()?.to_string();
    let start = reply
        .body_text()
        .split("url=")
        .nth(1)?
        .split('"')
        .next()?
        .to_string();
    Some(Ask {
        method: "GET".into(),
        target: start,
        cookies: vec![cookie.into_bytes()],
        lines: Vec::new(),
        body: String::new(),
        ..ask
    })
}

pub async fn sign_in_form(opened: &Opened) -> Ask {
    // Only what a sign-in needs is this launch's: its address and what its file carries.
    let dummy = launch(&mut HashSet::new()).await;
    Meep {
        address: opened.address,
        file: opened.file.clone(),
        ..dummy
    }
    .sign_in()
}
