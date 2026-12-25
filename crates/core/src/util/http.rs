// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use anyhow::{Result, bail};

const USER_AGENT: &str = concat!("twbm-core/", env!("CARGO_PKG_VERSION"));

// in seconds
pub mod timeout {
    pub const GENERIC_DOWNLOAD: u64 = 300;
    pub const GENERIC_API: u64 = 30;
}

pub fn get_bytes(uri: &str, timeout: u64) -> Result<Vec<u8>> {
    let request = minreq::get(uri).with_timeout(timeout);
    // GameBrew's download server answers 403 unless the request looks like this
    let request = if uri.starts_with("https://dlhb.gamebrew.org/") {
        request
            .with_header("User-Agent", "Mozilla/5.0")
            .with_header("Referer", "https://www.gamebrew.org/")
    } else {
        request.with_header("User-Agent", USER_AGENT)
    };
    let resp = request.send()?;

    if resp.status_code >= 400 {
        bail!("error downloading {}: {}", uri, resp.status_code);
    }

    let bytes = resp.into_bytes();
    Ok(bytes)
}

pub fn get_string(uri: &str, timeout: u64) -> Result<String> {
    let bytes = get_bytes(uri, timeout)?;
    let s = String::from_utf8(bytes)?;

    Ok(s)
}
