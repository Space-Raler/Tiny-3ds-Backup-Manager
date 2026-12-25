// SPDX-License-Identifier: GPL-3.0-only

//! 3DS custom firmware setup, following <https://3ds.hacks.guide>.
//! The method selection mirrors the guide's `selecting.js` and `common.js`.

mod detect;
mod files;

pub use detect::{CfwStatus, SdReport, detect};
pub use files::{install_finalize_files, install_method_files};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub const GUIDE_URL: &str = "https://3ds.hacks.guide/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Model {
    /// Old 3DS, 3DS XL, 2DS
    Old,
    /// New 3DS, New 3DS XL, New 2DS XL
    New,
}

/// The guide's dropdowns: prefix, major, minor, build, nver, region
pub fn version_options(part: usize) -> Vec<String> {
    let numbers = |max: u8| (0..=max).map(|n| n.to_string()).collect();
    let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect();
    match part {
        0 => words(&["Ver.", "Sys.", "Emu.", "(Other)"]),
        1 => numbers(11),
        2 => numbers(17),
        3 => numbers(0),
        4 => numbers(50),
        _ => words(&["E", "U", "J", "K", "T", "C"]),
    }
}

/// Builds the version text from the dropdowns, empty while it is incomplete
pub fn version_text(parts: &[Option<String>; 6]) -> String {
    match parts {
        [Some(p), ..] if p != "Ver." => p.clone(),
        [Some(p), Some(a), Some(b), Some(c), Some(n), Some(r)] => {
            format!("{p} {a}.{b}.{c}-{n}{r}")
        }
        _ => String::new(),
    }
}

/// Fills the dropdowns from saved version text
pub fn version_parts(text: &str) -> [Option<String>; 6] {
    let mut parts: [Option<String>; 6] = Default::default();
    if let Ok(v) = SystemVersion::parse(text) {
        parts = [
            "Ver.".to_string(),
            v.major.to_string(),
            v.minor.to_string(),
            v.build.to_string(),
            v.nver.to_string(),
            v.region.to_string(),
        ]
        .map(Some);
    }
    parts
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemVersion {
    pub major: u8,
    pub minor: u8,
    pub build: u8,
    pub nver: u8,
    pub region: char,
}

impl SystemVersion {
    /// Parses the text shown in System Settings, e.g. "Ver. 11.17.0-50U"
    pub fn parse(input: &str) -> Result<Self> {
        let s = input.trim();
        let lower = s.to_ascii_lowercase();
        if lower.starts_with("(other)") {
            bail!("Your version doesn't start with Ver., Sys. or Emu. Check the guide before going on.");
        }
        if ["sys", "emu"].iter().any(|p| lower.starts_with(p)) {
            bail!(
                "\"Sys.\" or \"Emu.\" means custom firmware is probably installed already. Don't install it again: hold SELECT while powering on to check."
            );
        }
        let s = if lower.starts_with("ver") {
            s[3..].trim_start_matches('.').trim()
        } else {
            s
        };

        const FORMAT: &str = "Type the whole version, like 11.17.0-50U";
        let (version, tail) = s.split_once('-').context(FORMAT)?;
        let mut parts = version.split('.').map(|p| p.trim().parse::<u8>());
        let (Some(Ok(major)), Some(Ok(minor)), Some(Ok(build)), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            bail!(FORMAT);
        };
        let tail = tail.trim();
        let region = tail.chars().last().context(FORMAT)?.to_ascii_uppercase();
        if !"EUJKTC".contains(region) {
            bail!("The last letter is the region: E, U, J, K, T or C");
        }
        let nver = tail[..tail.len() - region.len_utf8()]
            .parse()
            .context(FORMAT)?;

        Ok(Self {
            major,
            minor,
            build,
            nver,
            region,
        })
    }

    fn validate(self, model: Model) -> Result<()> {
        let max_minor = [
            None,
            Some(1),
            Some(2),
            Some(1),
            Some(5),
            Some(1),
            Some(4),
            Some(2),
            Some(1),
            Some(9),
            Some(7),
            Some(17),
        ];
        let exists = max_minor
            .get(usize::from(self.major))
            .copied()
            .flatten()
            .is_some_and(|max| self.minor <= max)
            && self.build == 0
            && self.nver <= 50
            && !(model == Model::New && matches!(self.region, 'C' | 'T'))
            && !(self.major == 11 && self.minor == 17 && matches!(self.region, 'K' | 'C' | 'T'));
        if !exists {
            bail!(
                "That doesn't seem to be a real system version for this console. Check it again."
            );
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Soundhax,
    SslothBrowser,
    Safecerthax,
    SuperSkaterhax,
    Mset9,
}

fn ssloth_works(model: Model, v: SystemVersion) -> bool {
    if v.major != 11 {
        return false;
    }
    match v.region {
        'U' | 'E' => matches!(
            (v.minor, v.nver),
            (4, 37)
                | (5, 38)
                | (6, 39)
                | (7, 40)
                | (8, 41)
                | (9, 42)
                | (10, 43)
                | (11, 43)
                | (12, 44)
                | (13, 45)
        ),
        'K' => match (v.minor, v.nver) {
            (4, 33) | (5, 34) | (6..=8, 35) => model == Model::New,
            (9, 36) | (10, 37) | (12, 38) | (13, 39) => true,
            _ => false,
        },
        _ => false,
    }
}

/// Every method that works for this console, the guide's pick first
pub fn methods(model: Model, v: SystemVersion) -> Result<Vec<Method>> {
    v.validate(model)?;
    let mut found = Vec::new();
    if v.major <= 10 || (v.major == 11 && v.minor <= 3) {
        found.push(Method::Soundhax);
    }
    if ssloth_works(model, v) {
        found.push(Method::SslothBrowser);
    }
    if model == Model::Old && (v.major <= 10 || (v.major == 11 && v.minor <= 14)) {
        found.push(Method::Safecerthax);
    }
    if model == Model::New && v.major == 11 && v.minor >= 15 && matches!(v.region, 'U' | 'E' | 'K')
    {
        found.push(Method::SuperSkaterhax);
    }
    if v.major == 11 && v.minor >= 4 {
        found.push(Method::Mset9);
    }
    if found.is_empty() {
        bail!("No method is available for this version");
    }
    Ok(found)
}

impl Method {
    pub fn name(self) -> &'static str {
        match self {
            Self::Soundhax => "Soundhax",
            Self::SslothBrowser => "SSLoth-Browser",
            Self::Safecerthax => "safecerthax",
            Self::SuperSkaterhax => "super-skaterhax",
            Self::Mset9 => "MSET9",
        }
    }

    pub fn guide_url(self) -> &'static str {
        match self {
            Self::Soundhax => "https://3ds.hacks.guide/installing-boot9strap-(soundhax).html",
            Self::SslothBrowser => {
                "https://3ds.hacks.guide/installing-boot9strap-(ssloth-browser).html"
            }
            Self::Safecerthax => "https://3ds.hacks.guide/installing-boot9strap-(safecerthax).html",
            Self::SuperSkaterhax => {
                "https://3ds.hacks.guide/installing-boot9strap-(super-skaterhax).html"
            }
            Self::Mset9 => "https://3ds.hacks.guide/installing-boot9strap-(mset9-cli).html",
        }
    }

    /// What to do on the console once the files are on the SD card
    pub fn steps(self) -> &'static [&'static str] {
        match self {
            Self::Soundhax => &[
                "Eject the SD card safely, put it in the console and power on.",
                "Open Nintendo 3DS Sound. If it is the first time, go through the bird's tips, close it and reopen it.",
                "Go to /SDCARD and play \"<3 nedwill 2016\". It can take up to 10 tries. If it freezes, hold POWER and retry.",
                "In SafeB9SInstaller, enter the key combo shown on the top screen. When it finishes, press A to reboot.",
                "In the Luma3DS configuration menu leave the defaults and press START.",
            ],
            Self::SslothBrowser => &[
                "Eject the SD card safely, put it in the console and power on.",
                "System Settings > Internet Settings > Connection Settings > your connection > Change Settings > next page > Proxy Settings. Choose Yes, then Detailed Setup.",
                "Server: ssloth.nintendohomebrew.com  Port: 8080. Save and run the connection test.",
                "Press L+R on the HOME Menu to open the camera and scan the QR code on the guide page, or type https://zoogie.github.io/web/nbhax/ in the Internet Browser.",
                "STOP if you are told to update the console: redo the proxy steps. Otherwise tap PROCEED TO HAXX.",
                "In SafeB9SInstaller, enter the key combo shown, then press A to reboot. In the Luma3DS menu leave the defaults and press START.",
                "Set Proxy Settings back to No.",
            ],
            Self::Safecerthax => &[
                "First check your buttons: press L+R on the HOME Menu. If the camera does not open, use MSET9 instead.",
                "Eject the SD card safely, put it in the console and power on.",
                "Set the proxy (required, or you may really update): Internet Settings > your connection > Proxy Settings > Yes. Server ssloth.nintendohomebrew.com, port 8080. Save, test, power off.",
                "Hold L + R + D-Pad Up + A and power on to enter Safe Mode.",
                "Press OK to update and accept the terms. The update fails with 003-1099, which is expected. Press OK.",
                "In SafeB9SInstaller, enter the key combo shown, then press A to reboot. In the Luma3DS menu leave the defaults and press START.",
                "Set Proxy Settings back to No.",
            ],
            Self::SuperSkaterhax => &[
                "Eject the SD card safely, put it in the console and power on.",
                "System Settings > Other Settings > Profile > Region Settings. USA: United States, EUR: United Kingdom, JPN: Japan, KOR: Korea. Then choose Do Not Set. Also set the correct date and time.",
                "Internet Browser: menu > Settings > Reset Save Data > Clear All. Reopen it and tap Next > Google > OK > OK.",
                "Enter https://skater.686178.xyz/go/super (Korea: https://skater.686178.xyz/go/korea). Don't tap GO GO! yet.",
                "Menu > Add to Bookmarks. Menu > Settings > Delete Cookies. Press HOME, reopen the browser, wait, tap GO GO! and press A on the popup.",
                "In the Homebrew Launcher run nimdsphax. It fails at random: retry, and switch to MSET9 after ten tries.",
                "In SafeB9SInstaller, enter the key combo shown, then press A to reboot. In the Luma3DS menu leave the defaults and press START.",
            ],
            Self::Mset9 => &[
                "On this computer, copy MSET9-Linux.desktop from the SD card to your Desktop (Linux), then run MSET9. Or open a terminal on the SD card and run: python3 mset9.py",
                "In the script pick your console and version, then choose 1 (create the hacked ID1). Your apps seeming to vanish is expected.",
                "On the console, open Mii Maker (not Mii Plaza), wait for its welcome screen and exit.",
                "System Settings > Data Management > Nintendo 3DS > Software > Reset. This wipes nothing. Power off.",
                "SD card into the computer, run MSET9 again: it must say Ready. Choose 0 to close it.",
                "Power on with System Settings highlighted. Open it > Data Management > Nintendo 3DS > Extra Data. Now press nothing and don't touch the screen.",
                "With the console still ON, pull out the SD card. Run MSET9 and choose 3 (inject).",
                "Put the SD card back without pressing anything. SafeB9SInstaller starts: enter the key combo (all seven steps green), press A, then START in the Luma3DS menu.",
                "REQUIRED: power off, SD card into the computer, run MSET9, choose 4 and then 5 to remove it and get your data back.",
            ],
        }
    }
}

/// What to do after `install_finalize_files`
pub const FINALIZE_STEPS: &[&str] = &[
    "Eject the SD card safely, put it in the console and power on.",
    "Update the system from System Settings > Other Settings > System Update (safe once CFW is installed).",
    "Press L + D-Pad Down + SELECT for the Rosalina menu > Miscellaneous options: run \"Dump DSP firmware\" and \"Nullify user time offset\".",
    "Power off, then hold X while powering on. The helper boots into GodMode9.",
    "In GodMode9 press HOME > Scripts... > finalize, and follow the prompts until it says \"Setup complete!\".",
    "Copy /gm9/backups from the SD card somewhere safe: that is your console's backup.",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(model: Model, version: &str) -> Method {
        methods(model, SystemVersion::parse(version).unwrap()).unwrap()[0]
    }

    #[test]
    fn follows_the_guide() {
        assert_eq!(pick(Model::Old, "Ver. 11.3.0-36U"), Method::Soundhax);
        assert_eq!(pick(Model::New, "11.13.0-45E"), Method::SslothBrowser);
        assert_eq!(pick(Model::Old, "11.13.0-45J"), Method::Safecerthax);
        assert_eq!(pick(Model::New, "11.14.0-46U"), Method::Mset9);
        assert_eq!(pick(Model::New, "11.17.0-50U"), Method::SuperSkaterhax);
        assert_eq!(pick(Model::New, "11.17.0-50J"), Method::Mset9);
        assert_eq!(pick(Model::Old, "11.17.0-50U"), Method::Mset9);
        assert_eq!(pick(Model::New, "11.4.0-33K"), Method::SslothBrowser);
        assert_eq!(pick(Model::Old, "11.4.0-33K"), Method::Safecerthax);
    }

    #[test]
    fn rejects_bad_input() {
        for bad in [
            "",
            "11.17",
            "11.17.0-50",
            "11.17.0-50X",
            "Sys. 11.17.0-50U",
            "Emu. 11.1.0-34U",
        ] {
            assert!(SystemVersion::parse(bad).is_err(), "{bad}");
        }
        for (model, bad) in [
            (Model::New, "11.16.0-49C"),
            (Model::Old, "11.17.0-50K"),
            (Model::Old, "11.18.0-50U"),
            (Model::Old, "0.1.0-1U"),
        ] {
            assert!(
                methods(model, SystemVersion::parse(bad).unwrap()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn offers_mset9_as_fallback() {
        let v = SystemVersion::parse("11.17.0-50E").unwrap();
        assert_eq!(
            methods(Model::New, v).unwrap(),
            [Method::SuperSkaterhax, Method::Mset9]
        );
    }
}
