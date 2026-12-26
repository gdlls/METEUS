//! What a client shows in its server list: the two lines of text, for clients from 1.21.9 on the
//! picture made of 33×2 player heads (`content/motd/motd-textures.json`), and the icon.
//!
//! The textures are the pieces of `264x16.png`, uploaded once; the client loads them itself. A
//! picture that cannot be read leaves the text in its place.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use mc_proto::ProtocolVersion;
use mc_text::layout::{center, join_lines};
use mc_text::{Component, Named};
use platform_ui::lang::Messages;
use std::path::Path;

/// The first clients that draw a player head inside a text.
const BANNER_SINCE: ProtocolVersion = ProtocolVersion::V773;
const COLUMNS: usize = 33;
const ROWS: usize = 2;
/// Pixels the client leaves for a line before it wraps.
const LINE_WIDTH: u32 = 271;
/// The longest status answer a client reads.
const MAX_STATUS: usize = 32767;

/// The parts of the answer that never change while the server runs.
#[derive(Debug)]
pub struct ServerList {
    text: Component,
    /// The JSON of the picture, the same for every client that can show it.
    banner: Option<String>,
    /// A `data:` address.
    icon: Option<String>,
}

impl ServerList {
    /// One text for every client.
    pub fn plain(text: Component) -> Self {
        Self {
            text,
            banner: None,
            icon: None,
        }
    }

    /// The texts of `content/lang/theme.toml` with the picture and the icon of `content/motd`.
    pub fn load(messages: &Messages, content: &Path) -> Self {
        let dir = content.join("motd");
        let line = |key: &str| center(messages.get(key, &[]), LINE_WIDTH);
        let banner = match messages.raw("motd.banner") {
            Some("on") => read_banner(&dir.join("motd-textures.json"))
                .inspect_err(|e| tracing::warn!("server list picture: {e}; everyone sees the text"))
                .ok()
                .map(|picture| picture.to_json(BANNER_SINCE.number())),
            _ => None,
        };
        let icon = std::fs::read(dir.join("server-icon.png"))
            .inspect_err(|e| tracing::warn!("server icon: {e}"))
            .ok()
            .map(|png| format!("data:image/png;base64,{}", STANDARD.encode(png)));
        Self {
            text: join_lines([line("motd.line1"), line("motd.line2")]),
            banner,
            icon,
        }
    }

    /// The answer to a client of this protocol number, supported or not.
    pub fn status_json(&self, protocol: i32, online: usize, max: i32) -> String {
        let known = ProtocolVersion::from_number(protocol);
        // Another number than its own makes the client show the versions in red.
        let shown = known.unwrap_or(ProtocolVersion::LATEST);
        let text;
        let description = match &self.banner {
            Some(picture) if known.is_some_and(|v| v >= BANNER_SINCE) => picture,
            _ => {
                text = self.text.to_json(shown.number());
                &text
            }
        };
        let icon = match &self.icon {
            Some(icon) => format!(r#","favicon":"{icon}""#),
            None => String::new(),
        };
        let json = format!(
            r#"{{"version":{{"name":"METEUS 1.20.4 ~ 26.4.1","protocol":{}}},"players":{{"max":{max},"online":{online}}},"description":{description}{icon},"enforcesSecureChat":false}}"#,
            shown.number(),
        );
        if json.len() > MAX_STATUS && self.icon.is_some() {
            return json.replacen(&icon, "", 1);
        }
        json
    }
}

/// `ImageMotdService.buildHeadMotd`: white heads whose shadow is white too, so nothing darkens the
/// row below.
fn read_banner(path: &Path) -> Result<Component, String> {
    #[derive(serde::Deserialize)]
    struct Pieces {
        textures: Vec<String>,
    }
    let json = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let pieces: Pieces = serde_json::from_str(&json).map_err(|e| format!("{}: {e}", path.display()))?;
    if pieces.textures.len() < COLUMNS * ROWS {
        return Err(format!(
            "{} has {} of {} pieces",
            path.display(),
            pieces.textures.len(),
            COLUMNS * ROWS
        ));
    }
    let mut picture = Component::empty().color(Named::White).shadow(0xFFFF_FFFF);
    for (i, url) in pieces.textures.iter().take(COLUMNS * ROWS).enumerate() {
        if i > 0 && i % COLUMNS == 0 {
            picture = picture.append(Component::text("\n"));
        }
        let skin = serde_json::json!({ "textures": { "SKIN": { "url": url } } });
        picture = picture.append(Component::textured_head(STANDARD.encode(skin.to_string())));
    }
    Ok(picture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc_text::layout::{split_lines, width};
    use serde_json::Value;

    fn list(banner: &str) -> ServerList {
        let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let lang = std::env::temp_dir().join(format!("meteus-motd-{}-{banner}", std::process::id()));
        std::fs::create_dir_all(&lang).unwrap();
        // What the directory lacks is built in.
        std::fs::write(
            lang.join("theme.toml"),
            format!("\"motd.banner\" = \"{banner}\"\n"),
        )
        .unwrap();
        let messages = Messages::load_dir(&lang).unwrap();
        std::fs::remove_dir_all(&lang).unwrap();
        ServerList::load(&messages, &content)
    }

    fn answer(list: &ServerList, protocol: i32) -> Value {
        let json = list.status_json(protocol, 12, 2760);
        assert!(json.len() <= MAX_STATUS, "{} bytes", json.len());
        serde_json::from_str(&json).unwrap()
    }

    /// The text of a component as JSON.
    fn plain(c: &Value) -> String {
        let extra = c["extra"].as_array().into_iter().flatten().map(plain);
        c["text"].as_str().unwrap_or_default().to_owned() + &extra.collect::<String>()
    }

    #[test]
    fn every_version_gets_a_whole_answer_and_new_ones_the_picture() {
        let list = list("on");
        for v in ProtocolVersion::ALL {
            let a = answer(&list, v.number());
            assert_eq!(a["version"]["protocol"], v.number());
            assert_eq!(a["players"], serde_json::json!({"max": 2760, "online": 12}));
            assert!(
                a["favicon"]
                    .as_str()
                    .unwrap()
                    .starts_with("data:image/png;base64,iVBOR"),
                "{v:?}"
            );
            let description = &a["description"];
            let heads: Vec<&Value> = description["extra"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|c| c.get("object").is_some())
                .collect();
            if v < BANNER_SINCE {
                assert!(heads.is_empty(), "{v:?}");
                assert!(plain(description).contains("METEUS | GAME NETWORK [1.20.4+]"));
                assert!(!description.to_string().contains("shadow_color"));
                continue;
            }
            assert_eq!(heads.len(), 66, "{v:?}");
            assert_eq!(description["color"], "white");
            assert_eq!(description["shadow_color"], -1);
            assert_eq!(plain(description), "\n");
            assert_eq!(description["extra"][33]["text"], "\n");
            for head in heads {
                assert_eq!(head["object"], "player");
                assert_eq!(head["hat"], true);
                let property = &head["player"]["properties"][0];
                assert_eq!(property["name"], "textures");
                let value = STANDARD.decode(property["value"].as_str().unwrap()).unwrap();
                let value: Value = serde_json::from_slice(&value).unwrap();
                let url = value["textures"]["SKIN"]["url"].as_str().unwrap();
                assert!(
                    url.starts_with("https://textures.minecraft.net/texture/"),
                    "{url}"
                );
            }
        }
        // An unknown client cannot be trusted with the picture; it is told a number that differs.
        for unknown in [-1, 47, 764, 780] {
            let a = answer(&list, unknown);
            assert_eq!(a["version"]["protocol"], ProtocolVersion::LATEST.number());
            assert_eq!(a["version"]["name"], "METEUS 1.20.4 ~ 26.4.1");
            assert!(plain(&a["description"]).contains("METEUS"));
        }
    }

    #[test]
    fn switched_off_everyone_sees_the_text() {
        let list = list("off");
        for v in ProtocolVersion::ALL {
            assert!(plain(&answer(&list, v.number())["description"]).contains("METEUS | GAME NETWORK"));
        }
    }

    #[test]
    fn the_lines_name_every_game_and_do_not_wrap() {
        let lines = split_lines(&list("off").text);
        let text: Vec<String> = lines.iter().map(|l| l.plain().trim().to_owned()).collect();
        assert_eq!(
            text,
            [
                "METEUS | GAME NETWORK [1.20.4+]",
                "배드워즈 | 스카이워즈 | 더 브릿지 | 빌드 배틀 | TNT 런 | PvP",
            ]
        );
        for line in lines {
            assert!(width(&line) <= LINE_WIDTH, "{} px", width(&line));
        }
    }
}
