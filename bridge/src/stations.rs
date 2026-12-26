//! The radio's stations: The People's Radio (the default), and HCN's five, carried with HCN's
//! permission (hcnradio.com). Picked by their logo on a panel or in the app, or by asking: "play TPR",
//! "play HCN 1". A station of your own (an address set in Options) joins the list.

/// A station StarScreen knows, with its logo (192 pixels square).
pub struct Station {
    pub key: &'static str,
    /// Under its logo.
    pub short: &'static str,
    pub name: &'static str,
    /// Its frequency in the 'verse.
    pub freq: &'static str,
    pub url: &'static str,
    pub logo: &'static [u8],
    /// How it's asked for, the first one the plainest (small letters, as said after "play").
    pub said: &'static [&'static str],
}

pub const STATIONS: &[Station] = &[
    Station {
        key: "tpr", short: "TPR", name: "The People's Radio", freq: "1337.0",
        url: crate::radio::DEFAULT_URL,
        logo: include_bytes!("../assets/stations/tpr.jpg"),
        said: &["tpr", "the people's radio", "t p r"],
    },
    Station {
        key: "hcn1", short: "HCN 1", name: "HCN Radio One", freq: "305.5",
        url: "https://hcnradio.ddns.me/stream/1/",
        logo: include_bytes!("../assets/stations/hcn1.jpg"),
        said: &["hcn 1", "hcn one", "hcn radio one", "h c n one", "radio one"],
    },
    Station {
        key: "hcn2", short: "HCN 2", name: "HCN Radio Two", freq: "315.0",
        url: "https://hcnradio.ddns.me/stream/2/",
        logo: include_bytes!("../assets/stations/hcn2.jpg"),
        said: &["hcn 2", "hcn two", "hcn radio two", "h c n two", "radio two"],
    },
    Station {
        key: "investigative", short: "Investigative", name: "HCN Investigative", freq: "319.7",
        url: "https://hcnradio.ddns.me/stream/3/",
        logo: include_bytes!("../assets/stations/investigative.jpg"),
        said: &["hcn investigative", "h c n investigative", "investigative"],
    },
    Station {
        key: "beats", short: "Beats", name: "HCN Beats", freq: "320.0",
        url: "https://hcnradio.ddns.me/stream/4/",
        logo: include_bytes!("../assets/stations/beats.jpg"),
        said: &["hcn beats", "h c n beats", "beats"],
    },
    Station {
        key: "classical", short: "Classical", name: "HCN Classical", freq: "317.9",
        url: "https://hcnradio.ddns.me/stream/5/",
        logo: include_bytes!("../assets/stations/classical.jpg"),
        said: &["hcn classical", "h c n classical", "classical", "classical music"],
    },
];

/// The key of the station whose address you set yourself.
pub const OWN: &str = "own";

pub fn by_key(key: &str) -> Option<&'static Station> {
    STATIONS.iter().find(|s| s.key == key)
}

/// A station's place in the list the panels show; your own comes last.
pub fn place(key: &str) -> u8 {
    STATIONS.iter().position(|s| s.key == key).unwrap_or(STATIONS.len()) as u8
}

/// The key of the station at a place in that list.
pub fn at(place: usize) -> &'static str {
    STATIONS.get(place).map_or(OWN, |s| s.key)
}

/// The short names, as the panels get them: "TPR|HCN 1|...".
pub fn names(own: bool) -> String {
    let mut v: Vec<&str> = STATIONS.iter().map(|s| s.short).collect();
    if own {
        v.push("Your own");
    }
    v.join("|")
}

/// How big each logo is on the panels' sheet of them.
const TILE: usize = 96;

/// Every logo, one under the other in the list's order: picture kind 15, sent to a panel once.
pub static SHEET: std::sync::LazyLock<std::sync::Arc<crate::planet::PlanetTex>> = std::sync::LazyLock::new(|| {
    let mut px = Vec::with_capacity(TILE * TILE * STATIONS.len());
    for s in STATIONS {
        match crate::placepics::to_rgb565(s.logo) {
            Ok((w, h, p)) => px.extend(crate::radio::square(&p, w as usize, h as usize, TILE)),
            Err(_) => px.resize(px.len() + TILE * TILE, 0),
        }
    }
    // Numbered by what's in it, so a panel that kept an older StarScreen's sheet takes the new one.
    let rev = px.iter().fold(0x811C_9DC5u32, |a, p| (a ^ u32::from(*p)).wrapping_mul(16_777_619)) & 0x7FFF_FFFF;
    std::sync::Arc::new(crate::planet::PlanetTex { kind: 15, rev: rev.max(1) as i32, w: TILE as u16, h: (TILE * STATIONS.len()) as u16, lat0: 0.0, lon0: 0.0, dlat: 0.0, dlon: 0.0, px: std::sync::Arc::new(px) })
});

/// What can come before a station's name.
const VERBS: [&str; 4] = ["play", "put on", "tune to", "switch to"];
const MORE_VERBS: [&str; 12] = ["tune in to", "tune into", "tune the radio to", "switch the radio to", "change to", "change the station to", "change the radio to", "listen to", "turn on", "start", "go to", "i want to hear"];

/// "play tpr", "put on hcn 1"...: every station with every verb, for the offline recognisers' word
/// lists and the companion's list of commands.
pub static PHRASES: std::sync::LazyLock<Vec<(String, u8)>> = std::sync::LazyLock::new(|| {
    let mut v = Vec::new();
    for verb in VERBS {
        for (i, s) in STATIONS.iter().enumerate() {
            v.extend(s.said.iter().map(|n| (format!("{verb} {n}"), i as u8)));
        }
    }
    v
});

/// A station's name as it was heard, evened out: letters said one by one, numbers in words,
/// what recognisers make of "HCN".
fn even(t: &str) -> String {
    let mut w: Vec<&str> = t.split_whitespace().filter(|x| !matches!(*x, "station" | "channel" | "the" | "number" | "point")).collect();
    for x in &mut w {
        *x = match *x {
            "one" | "won" => "1",
            "two" | "to" | "too" => "2",
            "hcm" | "hcan" | "hdn" | "acn" | "hsn" => "hcn",
            "beat" | "beets" => "beats",
            "classic" | "classics" => "classical",
            "investigates" | "investigation" | "investigations" => "investigative",
            "peoples" => "people's",
            o => o,
        };
    }
    let mut s = format!(" {} ", w.join(" "));
    for (a, b) in [(" h c n ", " hcn "), (" h c and ", " hcn "), (" hc and ", " hcn "), (" hc n ", " hcn "), (" t p r ", " tpr "), (" tp r ", " tpr "), (" hcn1 ", " hcn 1 "), (" hcn2 ", " hcn 2 "), (" hcn radio ", " hcn "), (" tpr radio ", " tpr ")] {
        s = s.replace(a, b);
    }
    s.trim().to_owned()
}

/// The station a sentence asks for ("play hcn 1", "tune in to the people's radio", "switch to 319.7"),
/// folded already (small letters, no punctuation).
pub fn asked(t: &str) -> Option<u8> {
    let rest = VERBS.iter().chain(MORE_VERBS.iter()).filter_map(|v| t.strip_prefix(v).filter(|r| r.starts_with(' '))).min_by_key(|r| r.len())?;
    let rest = rest.trim();
    let rest = [" on the radio", " on radio"].iter().find_map(|e| rest.strip_suffix(e)).unwrap_or(rest);
    let n = even(rest);
    if n == "hcn" {
        return Some(1);
    }
    STATIONS.iter().position(|s| s.said.iter().any(|x| even(x) == n) || s.freq.replace('.', " ") == n || s.freq.strip_suffix(".0") == Some(n.as_str())).map(|i| i as u8)
}

/// What's said before a station comes on.
pub static ANNOUNCE: std::sync::LazyLock<Vec<Vec<&'static str>>> = std::sync::LazyLock::new(|| {
    STATIONS
        .iter()
        .map(|s| {
            ["Now playing {}.", "Tuning in {}.", "{}, coming up."].iter().map(|l| &*Box::leak(l.replace("{}", s.name).into_boxed_str())).collect()
        })
        .collect()
});

/// HCN sends "Artist - Title - Album", now and then with the artist twice or "(Official Music
/// Video)": without those and the album, as a song is looked up.
pub fn tidy_title(key: &str, title: &str) -> String {
    if key == "tpr" || key == OWN {
        return title.to_owned();
    }
    let mut t = title.to_owned();
    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut from = 0;
        while let Some(i) = t[from..].find(open).map(|i| i + from) {
            let Some(j) = t[i..].find(close).map(|j| i + j + 1) else { break };
            let what = t[i..j].to_lowercase();
            if what.contains("video") || what.contains("audio") || what.contains("lyric") || what.contains("visuali") {
                t.replace_range(i..j, "");
            } else {
                from = j;
            }
        }
    }
    let t = t.replace("  ", " ");
    let mut p: Vec<&str> = t.split(" - ").map(str::trim).filter(|x| !x.is_empty()).collect();
    if p.len() > 2 {
        let plain = |x: &str| x.to_lowercase().trim_start_matches("the ").to_owned();
        let artist = plain(p[0]);
        let mut first = true;
        p.retain(|x| std::mem::take(&mut first) || plain(x) != artist);
    }
    if p.len() > 2 {
        p.pop();
    }
    p.join(" - ").trim_end_matches([' ', '-']).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hears_stations() {
        for (t, k) in [
            ("play tpr", "tpr"), ("play t p r", "tpr"), ("play the people's radio", "tpr"), ("play the peoples radio", "tpr"), ("tune in to the people's radio", "tpr"),
            ("play hcn 1", "hcn1"), ("play hcn one", "hcn1"), ("play h c n 1", "hcn1"), ("play hcn radio one", "hcn1"), ("play hcn1", "hcn1"), ("play hcn won", "hcn1"), ("play radio one", "hcn1"), ("play hcn", "hcn1"), ("play hc and one", "hcn1"),
            ("switch to hcn two", "hcn2"), ("play hcn radio 2", "hcn2"), ("play hcn too", "hcn2"),
            ("play hcn investigative", "investigative"), ("play hcn beats", "beats"), ("put on beats", "beats"), ("play hcn classical", "classical"), ("play classical on the radio", "classical"),
            ("tune to 305 5", "hcn1"), ("tune to 320", "beats"), ("tune the radio to 317 point 9", "classical"), ("tune to 1337", "tpr"),
        ] {
            assert_eq!(asked(t).map(|i| STATIONS[i as usize].key), Some(k), "{t}");
        }
        for t in ["play the radio", "play daft punk on the radio", "play one", "hcn 1", "playing tpr", "switch to one", "play beats by dre on the radio", "tell me about hcn"] {
            assert_eq!(asked(t), None, "{t}");
        }
    }

    #[test]
    fn tidies_hcn_titles() {
        assert_eq!(tidy_title("hcn2", "22Gz - Spin The Block - Single"), "22Gz - Spin The Block");
        assert_eq!(tidy_title("beats", "The Prodigy - Warrior’s Dance - Invaders Must Die"), "The Prodigy - Warrior’s Dance");
        assert_eq!(tidy_title("classical", "Charlie Parker - Charlie Parker - 'My Little Suede Shoes' (C.P. Sextet - 1951) - Single"), "Charlie Parker - 'My Little Suede Shoes' (C.P. Sextet - 1951)");
        assert_eq!(tidy_title("hcn1", "Nelly Furtado - Turn Off The Light (Official Music Video) - Single"), "Nelly Furtado - Turn Off The Light");
        assert_eq!(tidy_title("investigative", "Ambush - AMBUSH - Come Angel Of Night (Lyric Video) - Napalm Records"), "Ambush - Come Angel Of Night");
        assert_eq!(tidy_title("classical", "Miles Davis Quintet - If I Were A Bell - The Miles Davis Quintet - Relaxin'"), "Miles Davis Quintet - If I Were A Bell");
        assert_eq!(tidy_title("hcn1", "HCN News"), "HCN News");
        assert_eq!(tidy_title("tpr", "The People's Radio News - The Deep Dive - One"), "The People's Radio News - The Deep Dive - One");
    }

    #[test]
    fn the_panels_sheet() {
        assert_eq!((SHEET.w, SHEET.h as usize, SHEET.px.len()), (96, 96 * STATIONS.len(), 96 * 96 * STATIONS.len()));
        assert_eq!(names(false).split('|').count(), STATIONS.len());
        assert_eq!((at(place("beats") as usize), at(place(OWN) as usize)), ("beats", OWN));
        if let Ok(f) = std::env::var("STARSCREEN_SHEET") {
            std::fs::write(f, crate::planet::payloads(&SHEET).iter().flat_map(|p| p[10..].to_vec()).collect::<Vec<u8>>()).unwrap();
        }
    }

    #[test]
    fn logos_open() {
        for s in STATIONS {
            assert!(crate::radio::decode_art(s.logo).is_some(), "{}", s.key);
        }
    }
}
